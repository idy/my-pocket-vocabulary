//! My Pocket Vocabulary's text in English and Simplified Chinese, chosen from `GIZLET_LANG`.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

static LANG: OnceLock<Lang> = OnceLock::new();

pub fn lang_from(value: Option<&str>) -> Lang {
    match value {
        Some(v) if v.to_ascii_lowercase().starts_with("zh") => Lang::Zh,
        Some(v) if !v.is_empty() => Lang::En,
        _ => {
            let system = std::env::var("LANG").unwrap_or_default();
            if system.to_ascii_lowercase().starts_with("zh") {
                Lang::Zh
            } else {
                Lang::En
            }
        }
    }
}

pub fn lang() -> Lang {
    *LANG.get_or_init(|| lang_from(std::env::var("GIZLET_LANG").ok().as_deref()))
}

/// Key, English, Chinese.
pub const TEXTS: &[(&str, &str, &str)] = &[
    ("app", "My Pocket Vocabulary", "我的口袋单词本"),
    ("enter", "Open", "进入"),
    ("open", "Open", "打开"),
    ("choose", "Choose", "选择"),
    ("back", "Back", "返回"),
    ("quit", "Quit", "退出"),
    ("ok", "OK", "确定"),
    ("page", "Page", "翻页"),
    ("continue", "Continue", "继续"),
    ("learned_total", "{} learned", "学会 {} 个"),
    ("learned_of", "Learned {} / {}", "学会 {} / {}"),
    ("n_textbooks", "{} textbooks", "{} 套教材"),
    ("n_books", "{} books", "{} 册"),
    ("n_units", "{} units", "{} 个单元"),
    ("n_lessons", "{} lessons", "{} 课"),
    ("n_words", "{} words", "{} 个词"),
    ("n_chars", "{} characters", "{} 个字"),
    ("syncing", "Getting the textbooks…", "正在获取教材目录…"),
    ("not_synced", "Connect to the internet to get the textbooks", "连上网络，获取教材目录"),
    ("try_again", "Try again", "再试一次"),
    ("no_textbooks", "No textbooks yet", "还没有教材"),
    ("download_book", "Download the whole book", "下载整册"),
    ("downloading", "Downloading…", "正在下载…"),
    ("waiting", "Waiting", "等待中"),
    ("download", "Download", "下载"),
    ("learn_unit", "Learn this unit", "学这个单元"),
    ("now", "Now", "在学"),
    ("downloaded_mark", "Downloaded", "已下载"),
    ("updating", "Updating", "更新中"),
    ("start_mode", "Start", "开始"),
    ("listen", "Listen", "熏听"),
    ("learn", "Learn", "学习"),
    ("practice", "Practice", "练习"),
    ("seen_of", "Seen {} / {}", "看过 {} / {}"),
    ("not_seen", "Not seen yet", "还没看过"),
    ("not_practised", "Not practised yet", "还没练过"),
    ("prev_unit", "Previous", "上一单元"),
    ("next_unit", "Next", "下一单元"),
    ("pick_textbook", "Textbooks", "选教材"),
    ("unit_missing", "This unit is not downloaded yet", "这个单元还没下载"),
    ("pause", "Pause", "暂停"),
    ("play", "Play", "播放"),
    ("other_word", "Word", "换词"),
    ("hear_again", "Hear again", "再听"),
    ("settings", "Settings", "设置"),
    ("listen_settings", "Listen settings", "熏听设置"),
    ("reps", "Read each word", "每个词读"),
    ("reps_n", "{} times", "{} 遍"),
    ("read_example", "Read the example", "读例句"),
    ("yes_read", "Read", "读"),
    ("no_read", "Skip", "不读"),
    ("timer", "Stop after", "定时关闭"),
    ("timer_off", "Off", "关"),
    ("timer_n", "{} min", "{} 分钟"),
    ("adjust", "Change", "调整"),
    ("unlock_hint", "Hold A to unlock", "按住 A 解锁"),
    ("locked", "The screen is off and the words go on", "屏幕已关，声音继续播放"),
    ("timer_done", "Time is up", "定时到了"),
    ("no_power", "The screen cannot be turned off here", "这台掌机关不了屏幕，屏幕会一直亮着"),
    ("read_word", "Word", "读单词"),
    ("read_sentence", "Example", "读例句"),
    ("learn_done", "All seen!", "学完了！"),
    ("all_seen", "You have seen all {} words", "{} 个词都看过了"),
    ("go_practice", "Practice", "去练习"),
    ("see_again", "See again", "再看一遍"),
    ("press", "Press", "按下"),
    ("move", "Move", "移动"),
    ("hint", "Hint", "提示"),
    ("result_3", "Brilliant!", "太棒了！"),
    ("result_2", "Well done!", "不错哦！"),
    ("result_1", "Keep practising!", "再练练！"),
    ("first_right", "Right the first time: {} / {}", "一次拼对 {} / {}"),
    ("to_practise", "Practise these again", "要多练的"),
    ("practise_again", "Again", "再练一次"),
    ("nothing_to_practise", "This unit has nothing to spell", "这个单元没有可以拼的词"),
    ("offline", "No connection", "连不上网络"),
    ("no_space", "The card needs {} MB more", "存储卡空间不够，还差 {} MB"),
    ("broken", "A download went wrong; try again", "下载出错了，请再试一次"),
    ("volume", "Volume", "音量"),
    ("no_player", "Recordings need GStreamer", "播放发音需要 GStreamer"),
];

/// The text for `key` in the current language; the key itself when unknown.
pub fn t(key: &'static str) -> &'static str {
    text(lang(), key)
}

pub fn text(lang: Lang, key: &'static str) -> &'static str {
    match TEXTS.iter().find(|(k, ..)| *k == key) {
        Some((_, en, zh)) => match lang {
            Lang::En => en,
            Lang::Zh => zh,
        },
        None => key,
    }
}

/// Every fixed text in both languages, so the fonts hold their characters
/// from the start.
pub fn all() -> String {
    TEXTS.iter().map(|(_, en, zh)| format!("{en}{zh}")).collect()
}

/// The text for `key` with its `{}` filled from `args` in turn, or `{0}`,
/// `{1}` by place.
pub fn fill(key: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    fill_in(t(key), args)
}

pub fn fill_in(pattern: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|c| open + c) else { break };
        out.push_str(&rest[..open]);
        let inner = &rest[open + 1..close];
        let at = if inner.is_empty() {
            next += 1;
            next - 1
        } else {
            inner.parse().unwrap_or(usize::MAX)
        };
        match args.get(at) {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str(&rest[open..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// A size in bytes as `840 KB` or `2.2 MB`.
pub fn size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", (bytes / 1000).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_text() {
        assert_eq!(lang_from(Some("zh-CN")), Lang::Zh);
        assert_eq!(lang_from(Some("en")), Lang::En);
        assert_eq!(text(Lang::Zh, "listen"), "熏听");
        assert_eq!(text(Lang::En, "nope"), "nope");
        let mut keys: Vec<&str> = TEXTS.iter().map(|(k, ..)| *k).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn fills_and_sizes() {
        assert_eq!(fill_in("{1} 的 {0} 个词", &[&12, &"Unit 4"]), "Unit 4 的 12 个词");
        assert_eq!(fill_in("{} / {}", &[&6, &10]), "6 / 10");
        assert_eq!(fill_in("{x} {}", &[]), "{x} {}");
        assert_eq!(size(2_191_667), "2.2 MB");
        assert_eq!(size(242_096), "242 KB");
        assert_eq!(size(12), "1 KB");
    }
}
