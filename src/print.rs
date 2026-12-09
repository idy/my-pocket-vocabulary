//! Asynchronous wrapper around Gizlet OS's `gizlet print` CLI.
//!
//! All subprocess invocations (`printers`, `submit`, `status`, `cancel`) run
//! strictly on background threads with timeouts so the handheld 60 FPS UI
//! never blocks — including `gizlet print printers` (up to 8 s) and
//! `gizlet print cancel` (up to 15 s).
//!
//! Also supports `GIZLET_CLI` (override command path for testing) and
//! `WORDBOOK_PRINT_OUT` (export the generated PDF directly to a file path on
//! desktop without contacting a printer).

use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::Deserialize;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const PRINTERS_TIMEOUT: Duration = Duration::from_secs(9);
const SUBMIT_TIMEOUT: Duration = Duration::from_secs(15);
const STATUS_TIMEOUT: Duration = Duration::from_secs(8);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

/// Printer or job status reported by `gizlet print --json`.
/// Handles both kebab-case string variants (`"ready"`, `"out-of-paper"`, ...)
/// and the object form `{"stopped": "<reason>"}` produced by `gizlet/os`
/// `Status::Stopped(String)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrinterStatus {
    Ready,
    Printing,
    Offline,
    OutOfPaper,
    Jam,
    DoorOpen,
    OutOfInk,
    Stopped(String),
    Unknown(String),
}

impl<'de> Deserialize<'de> for PrinterStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StatusVisitor;
        impl<'de> Visitor<'de> for StatusVisitor {
            type Value = PrinterStatus;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a kebab-case status string or {\"stopped\": \"reason\"}")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(match v {
                    "ready" => PrinterStatus::Ready,
                    "printing" => PrinterStatus::Printing,
                    "offline" => PrinterStatus::Offline,
                    "out-of-paper" => PrinterStatus::OutOfPaper,
                    "jam" => PrinterStatus::Jam,
                    "door-open" => PrinterStatus::DoorOpen,
                    "out-of-ink" => PrinterStatus::OutOfInk,
                    "stopped" => PrinterStatus::Stopped(String::new()),
                    other => PrinterStatus::Unknown(other.to_string()),
                })
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut reason = None;
                let mut other_key = None;
                while let Some(key) = map.next_key::<String>()? {
                    let val: serde_json::Value = map.next_value()?;
                    if key == "stopped" {
                        reason = Some(val.as_str().map(str::to_string).unwrap_or_else(|| val.to_string()));
                    } else if other_key.is_none() {
                        other_key = Some(format!("{key}: {}", val.as_str().unwrap_or("")));
                    }
                }
                if let Some(r) = reason {
                    Ok(PrinterStatus::Stopped(r))
                } else {
                    Ok(PrinterStatus::Unknown(other_key.unwrap_or_default()))
                }
            }
        }
        deserializer.deserialize_any(StatusVisitor)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PrinterInfo {
    pub name: String,
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub default: bool,
    pub status: PrinterStatus,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Pending,
    Processing,
    Completed,
    Canceled,
    Aborted,
}

impl JobState {
    pub fn finished(self) -> bool {
        matches!(self, JobState::Completed | JobState::Canceled | JobState::Aborted)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JobReport {
    pub id: u32,
    #[serde(default)]
    pub printer: String,
    #[serde(default)]
    pub title: String,
    pub state: JobState,
    #[serde(default)]
    pub pages: (u32, u32),
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub status: Option<PrinterStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintError {
    /// `gizlet` CLI is not installed on this platform (e.g. desktop macOS/Linux).
    Unavailable,
    Timeout,
    Command(String),
}

impl fmt::Display for PrintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrintError::Unavailable => f.write_str("gizlet print is unavailable"),
            PrintError::Timeout => f.write_str("printer query timed out"),
            PrintError::Command(msg) => f.write_str(msg),
        }
    }
}

/// Resolves the `gizlet` CLI path (`GIZLET_CLI`, else `gizlet` on `PATH`).
pub fn cli_program() -> OsString {
    std::env::var_os("GIZLET_CLI").filter(|s| !s.is_empty()).unwrap_or_else(|| OsString::from("gizlet"))
}

/// Optional desktop/test override path (`WORDBOOK_PRINT_OUT`) to export the PDF directly.
pub fn direct_out_path() -> Option<PathBuf> {
    std::env::var_os("WORDBOOK_PRINT_OUT").filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Saves a generated worksheet PDF under `<save_dir>/worksheets/<slug>.pdf`.
pub fn save_worksheet(save_dir: &Path, filename: &str, pdf: &[u8]) -> std::io::Result<PathBuf> {
    let dir = save_dir.join("worksheets");
    std::fs::create_dir_all(&dir)?;
    let safe: String =
        filename.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let stem = safe.trim_matches('-');
    let name = if stem.is_empty() { "worksheet" } else { stem };
    let path = dir.join(format!("{name}.pdf"));
    std::fs::write(&path, pdf)?;
    Ok(path)
}

fn run_cli(args: &[&str], timeout: Duration) -> Result<Output, PrintError> {
    let program = cli_program();
    let mut child = Command::new(&program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                PrintError::Unavailable
            } else {
                PrintError::Command(e.to_string())
            }
        })?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().map_err(|e| PrintError::Command(e.to_string())),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PrintError::Timeout);
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(PrintError::Command(e.to_string())),
        }
    }
}

fn parse_output<T: for<'de> Deserialize<'de>>(out: Output) -> Result<T, PrintError> {
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let fallback = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(PrintError::Command(if !err.is_empty() { err } else { fallback }));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| PrintError::Command(format!("invalid json: {e}")))
}

/// Queries configured printers via `gizlet print printers --json`.
pub fn query_printers() -> Result<Vec<PrinterInfo>, PrintError> {
    let out = run_cli(&["print", "printers", "--json"], PRINTERS_TIMEOUT)?;
    parse_output(out)
}

/// Submits a Portrait A4 PDF via `gizlet print submit ... --media A4 --json`.
pub fn submit_job(pdf_path: &Path, title: &str, printer: Option<&str>) -> Result<JobReport, PrintError> {
    let path_str = pdf_path.to_string_lossy().into_owned();
    let mut args = vec!["print", "submit", &path_str, "--title", title, "--media", "A4", "--json"];
    if let Some(p) = printer {
        args.push("--printer");
        args.push(p);
    }
    let out = run_cli(&args, SUBMIT_TIMEOUT)?;
    parse_output(out)
}

/// Fetches a job's status via `gizlet print status <id> --json`.
pub fn job_status(job_id: u32) -> Result<JobReport, PrintError> {
    let id = job_id.to_string();
    let out = run_cli(&["print", "status", &id, "--json"], STATUS_TIMEOUT)?;
    parse_output(out)
}

/// Cancels a job via `gizlet print cancel <id>`.
pub fn cancel_job(job_id: u32) -> Result<(), PrintError> {
    let id = job_id.to_string();
    let out = run_cli(&["print", "cancel", &id], CANCEL_TIMEOUT)?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(PrintError::Command(err))
    }
}

/// Picks the default printer from `printers`, falling back to the first entry.
pub fn default_printer(printers: &[PrinterInfo]) -> Option<&PrinterInfo> {
    printers.iter().find(|p| p.default).or_else(|| printers.first())
}

/// Non-blocking events delivered from background `gizlet print` threads to the UI.
#[derive(Clone, Debug)]
pub enum PrintEvent {
    Printers(Result<Vec<PrinterInfo>, PrintError>),
    DirectSaved(Result<PathBuf, String>),
    Submitted(Result<JobReport, PrintError>),
    Status(JobReport),
    Canceled(Result<(), PrintError>),
}

/// Background worker managing non-blocking `gizlet print` subprocesses.
pub struct PrintWorker {
    tx: mpsc::Sender<PrintEvent>,
    rx: mpsc::Receiver<PrintEvent>,
    stop_poll: Arc<AtomicBool>,
}

impl Default for PrintWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl PrintWorker {
    pub fn new() -> PrintWorker {
        let (tx, rx) = mpsc::channel();
        PrintWorker { tx, rx, stop_poll: Arc::new(AtomicBool::new(false)) }
    }

    /// Queries available printers on a background thread.
    pub fn start_query_printers(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(PrintEvent::Printers(query_printers()));
        });
    }

    /// Submits `pdf_path` (or exports to `WORDBOOK_PRINT_OUT` if set) on a
    /// background thread and polls status every 1.5 s until finished.
    pub fn start_submit(&mut self, pdf_path: PathBuf, title: String, printer: Option<String>) {
        self.stop_poll.store(true, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        self.stop_poll = stop.clone();
        let tx = self.tx.clone();

        std::thread::spawn(move || {
            if let Some(out_path) = direct_out_path() {
                let res = (|| -> Result<PathBuf, String> {
                    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    std::fs::copy(&pdf_path, &out_path).map_err(|e| e.to_string())?;
                    Ok(out_path)
                })();
                let _ = tx.send(PrintEvent::DirectSaved(res));
                return;
            }

            let submitted = submit_job(&pdf_path, &title, printer.as_deref());
            let Ok(job) = submitted else {
                let _ = tx.send(PrintEvent::Submitted(submitted));
                return;
            };
            let job_id = job.id;
            let finished = job.state.finished();
            let _ = tx.send(PrintEvent::Submitted(Ok(job)));
            if finished {
                return;
            }

            loop {
                let started = Instant::now();
                while started.elapsed() < POLL_INTERVAL {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Ok(report) = job_status(job_id) {
                    let done = report.state.finished();
                    if tx.send(PrintEvent::Status(report)).is_err() || done {
                        return;
                    }
                }
            }
        });
    }

    /// Cancels `job_id` on a background thread (never blocks the UI even when
    /// `gizlet print cancel` waits up to 15 s for printer confirmation).
    pub fn start_cancel(&self, job_id: u32) {
        let tx = self.tx.clone();
        let stop = self.stop_poll.clone();
        std::thread::spawn(move || {
            let res = cancel_job(job_id);
            if res.is_ok() {
                stop.store(true, Ordering::Relaxed);
            }
            let _ = tx.send(PrintEvent::Canceled(res));
        });
    }

    /// Drains all events ready since the last frame without blocking.
    pub fn poll(&self) -> Vec<PrintEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }
}

impl Drop for PrintWorker {
    fn drop(&mut self) {
        self.stop_poll.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::sync::Mutex;

    #[cfg(unix)]
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn deserializes_string_and_stopped_object_statuses() {
        let list: Vec<PrinterInfo> = serde_json::from_str(
            r#"[
              {"name":"Canon TS3480","uri":"ipp://canon.local/ipp/print","default":true,"status":"ready","message":""},
              {"name":"DeskJet","uri":"ipp://hp.local/ipp/print","default":false,"status":{"stopped":"paused"},"message":"lid paused"},
              {"name":"Laser","uri":"ipp://laser.local/ipp/print","default":false,"status":"out-of-paper","message":""}
            ]"#,
        )
        .unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].status, PrinterStatus::Ready);
        assert_eq!(list[1].status, PrinterStatus::Stopped("paused".into()));
        assert_eq!(list[2].status, PrinterStatus::OutOfPaper);
        assert_eq!(default_printer(&list).unwrap().name, "Canon TS3480");

        let job: JobReport = serde_json::from_str(
            r#"{"id":7,"printer":"DeskJet","title":"Unit 1","state":"processing","pages":[1,2],"message":"","status":{"stopped":"cover-open"}}"#,
        )
        .unwrap();
        assert_eq!(job.id, 7);
        assert_eq!(job.state, JobState::Processing);
        assert_eq!(job.pages, (1, 2));
        assert_eq!(job.status, Some(PrinterStatus::Stopped("cover-open".into())));
    }

    #[cfg(unix)]
    #[test]
    fn async_worker_runs_mock_gizlet_cli_and_direct_export() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("wordbook-print-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mock = dir.join("mock-gizlet");
        let state_file = dir.join("state.txt");
        let script = format!(
            "#!/bin/sh\n\
             case \"$1 $2\" in\n\
               'print printers')\n\
                 printf '%s' '[{{\"name\":\"MockPrinter\",\"uri\":\"ipp://mock\",\"default\":true,\"status\":\"ready\",\"message\":\"\"}}]'\n\
                 ;;\n\
               'print submit')\n\
                 printf '0' > \"{}\"\n\
                 printf '%s' '{{\"id\":42,\"printer\":\"MockPrinter\",\"title\":\"Worksheet\",\"state\":\"processing\",\"pages\":[0,1],\"message\":\"\",\"status\":{{\"stopped\":\"warming\"}}}}'\n\
                 ;;\n\
               'print status')\n\
                 printf '%s' '{{\"id\":42,\"printer\":\"MockPrinter\",\"title\":\"Worksheet\",\"state\":\"completed\",\"pages\":[1,1],\"message\":\"\",\"status\":null}}'\n\
                 ;;\n\
               'print cancel')\n\
                 echo 'canceled print job 42'\n\
                 ;;\n\
               *) exit 2 ;;\n\
             esac\n",
            state_file.display()
        );
        std::fs::write(&mock, script).unwrap();
        let mut perms = std::fs::metadata(&mock).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&mock, perms).unwrap();

        let prev_cli = std::env::var_os("GIZLET_CLI");
        let prev_out = std::env::var_os("WORDBOOK_PRINT_OUT");
        std::env::set_var("GIZLET_CLI", &mock);
        std::env::remove_var("WORDBOOK_PRINT_OUT");

        let printers = query_printers().unwrap();
        assert_eq!(printers.len(), 1);
        assert_eq!(printers[0].name, "MockPrinter");

        let pdf = save_worksheet(&dir, "unit-1", b"%PDF-1.4\n%%EOF\n").unwrap();
        let submitted = submit_job(&pdf, "Unit 1", Some("MockPrinter")).unwrap();
        assert_eq!(submitted.id, 42);
        assert_eq!(submitted.status, Some(PrinterStatus::Stopped("warming".into())));

        let st = job_status(42).unwrap();
        assert_eq!(st.state, JobState::Completed);
        assert!(cancel_job(42).is_ok());

        // Test WORDBOOK_PRINT_OUT direct export via PrintWorker.
        let direct = dir.join("out/exported.pdf");
        std::env::set_var("WORDBOOK_PRINT_OUT", &direct);
        let mut worker = PrintWorker::new();
        worker.start_submit(pdf.clone(), "Unit 1".into(), None);
        let start = Instant::now();
        let mut saved = None;
        while start.elapsed() < Duration::from_secs(3) {
            for ev in worker.poll() {
                if let PrintEvent::DirectSaved(Ok(p)) = ev {
                    saved = Some(p);
                }
            }
            if saved.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(saved.as_deref(), Some(direct.as_path()));
        assert_eq!(std::fs::read(&direct).unwrap(), b"%PDF-1.4\n%%EOF\n");

        match prev_cli {
            Some(v) => std::env::set_var("GIZLET_CLI", v),
            None => std::env::remove_var("GIZLET_CLI"),
        }
        match prev_out {
            Some(v) => std::env::set_var("WORDBOOK_PRINT_OUT", v),
            None => std::env::remove_var("WORDBOOK_PRINT_OUT"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
