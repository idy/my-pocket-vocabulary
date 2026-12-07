//! Buttons from `gizlet-device-input`: the keyboard, gamepads and, on Gizlet
//! OS, the handheld's own evdev devices, through the player's mapping
//! (`GIZLET_INPUT_CONFIG`), the defaults and Gizlet OS's A/B setting
//! (`GIZLET_SWAP_AB`). Besides the Gizlet buttons, the volume keys and the
//! power key are read, and any newly pressed non-volume button is reported to
//! wake the locked screen.
//!
//! Adapted from Emulation Center (https://github.com/gizlet/emulation-center),
//! Copyright (c) 2026 gizlet, under the MIT License; see NOTICE.md.
#![allow(dead_code)]

use gizlet_device_input::{self as device, Button as DeviceButton, Frame, InputConfig};
use raylib_sys::{self as ffi, KeyboardKey as K};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L,
    R,
    VolUp,
    VolDown,
    Power,
    Start,
}

const ALL: [Button; 14] = [
    Button::Up,
    Button::Down,
    Button::Left,
    Button::Right,
    Button::A,
    Button::B,
    Button::X,
    Button::Y,
    Button::L,
    Button::R,
    Button::VolUp,
    Button::VolDown,
    Button::Power,
    Button::Start,
];

/// The left stick also steers menus past this deflection, and never inside the
/// configured dead zone.
const STICK: f32 = 0.55;

impl Button {
    fn device(self) -> Option<DeviceButton> {
        match self {
            Button::Up => Some(DeviceButton::Up),
            Button::Down => Some(DeviceButton::Down),
            Button::Left => Some(DeviceButton::Left),
            Button::Right => Some(DeviceButton::Right),
            Button::A => Some(DeviceButton::A),
            Button::B => Some(DeviceButton::B),
            Button::X => Some(DeviceButton::X),
            Button::Y => Some(DeviceButton::Y),
            Button::L => Some(DeviceButton::L1),
            Button::R => Some(DeviceButton::R1),
            Button::Start => Some(DeviceButton::Start),
            Button::VolUp | Button::VolDown | Button::Power => None,
        }
    }

    fn extra(self) -> Option<usize> {
        match self {
            Button::VolUp => Some(device::VOLUME_UP),
            Button::VolDown => Some(device::VOLUME_DOWN),
            Button::Power => Some(device::POWER),
            _ => None,
        }
    }
}

/// Bitmask of Control, Alt and Meta in `gizlet_device_input::KEYS`; keys pressed
/// with those modifiers are left to the system.
fn system_modifiers() -> u128 {
    static MASK: OnceLock<u128> = OnceLock::new();
    *MASK.get_or_init(|| {
        ["ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"]
            .iter()
            .filter_map(|name| device::key_index(name))
            .fold(0, |bits, k| bits | 1 << k)
    })
}

pub struct Controls {
    input: device::Input,
    held: [f32; 14],
    pressed: [bool; 14],
    /// Previous frame's Gizlet buttons, to detect fresh presses of buttons
    /// My Pocket Vocabulary does not use (Select, L2, R2, L3, R3).
    prev_gizlet: [bool; device::BUTTONS],
    prev_guide: bool,
    /// Some button outside `ALL` (or a system-handled volume key) is down.
    other_down: bool,
    /// Some button other than volume was pressed this frame, including ones
    /// My Pocket Vocabulary does not use.
    any: bool,
    script: Script,
    /// A script is replayed: the real keyboard, gamepads and handheld
    /// buttons are ignored, so a stray key cannot change a screenshot.
    scripted: bool,
}

/// Presses read from `WORDBOOK_SCRIPT`, for screenshots and checks without a
/// person: button names (`A`, `Up`, `VolUp`…) separated by spaces, each
/// pressed for 0.1 s or for `*SECONDS`, then 0.5 s apart; `wait:SECONDS`
/// pauses. The script starts one second after launch. Every step is pressed
/// once, in order, even when a slow frame (a font atlas being rebuilt, a PDF
/// being made) passes over its time.
#[derive(Default)]
pub struct Script {
    steps: Vec<(f64, f64, Button)>,
    end: f64,
    /// The steps already pressed.
    next: usize,
}

impl Script {
    pub fn parse(text: &str) -> Script {
        let mut at = 1.0;
        let mut steps = Vec::new();
        for token in text.split_whitespace() {
            if let Some(wait) = token.strip_prefix("wait:") {
                at += wait.parse::<f64>().unwrap_or(0.0);
                continue;
            }
            let (name, hold) = token.split_once('*').map_or((token, 0.1), |(n, h)| (n, h.parse().unwrap_or(0.1)));
            let Some(&b) = ALL.iter().find(|b| format!("{b:?}").eq_ignore_ascii_case(name)) else { continue };
            steps.push((at, at + hold, b));
            at += hold + 0.5;
        }
        Script { steps, end: at, next: 0 }
    }

    fn down(&self, b: Button, time: f64) -> bool {
        self.steps.iter().any(|&(from, to, s)| s == b && time >= from && time < to)
    }

    /// The next step not yet pressed, once its time has come: one a frame.
    fn take(&mut self, time: f64) -> Option<Button> {
        let &(_, _, b) = self.steps.get(self.next).filter(|(from, ..)| time >= *from)?;
        self.next += 1;
        Some(b)
    }
}

fn index(b: Button) -> usize {
    ALL.iter().position(|&x| x == b).unwrap()
}

impl Default for Controls {
    fn default() -> Controls {
        Controls::new()
    }
}

impl Controls {
    pub fn new() -> Controls {
        let scripted = std::env::var_os("WORDBOOK_SCRIPT").is_some();
        let script = Script::parse(&std::env::var("WORDBOOK_SCRIPT").unwrap_or_default());
        Controls::with_config(InputConfig::load(), script, scripted)
    }

    fn with_config(config: InputConfig, script: Script, scripted: bool) -> Controls {
        Controls {
            input: device::Input::new(config),
            held: [0.0; 14],
            pressed: [false; 14],
            prev_gizlet: [false; device::BUTTONS],
            prev_guide: false,
            other_down: false,
            any: false,
            script,
            scripted,
        }
    }

    /// When the scripted presses are over; none without a script.
    pub fn script_end(&self) -> Option<f64> {
        (!self.script.steps.is_empty() || self.scripted).then_some(self.script.end)
    }

    fn key_bound(&self, name: &str) -> bool {
        device::key_index(name).is_some_and(|k| self.input.config.keyboard.iter().any(|keys| keys.contains(&k)))
    }

    /// Desktop volume keys (`-` / `=` and keypad `-` / `+`), when not bound to
    /// any Gizlet target in `GIZLET_INPUT_CONFIG`.
    fn desktop_volume(&self, b: Button) -> bool {
        let down = |k: K| unsafe { ffi::IsKeyDown(k as i32) };
        match b {
            Button::VolUp => (!self.key_bound("Equal") && down(K::KEY_EQUAL)) || down(K::KEY_KP_ADD),
            Button::VolDown => (!self.key_bound("Minus") && down(K::KEY_MINUS)) || down(K::KEY_KP_SUBTRACT),
            _ => false,
        }
    }

    /// Reads the controls once per frame.
    pub fn poll(&mut self, dt: f32, time: f64) {
        let mut unmapped_key = false;
        loop {
            let key = unsafe { ffi::GetKeyPressed() };
            if key == 0 {
                break;
            }
            if self.scripted {
                continue;
            }
            let volume = (!self.key_bound("Equal") && key == K::KEY_EQUAL as i32)
                || (!self.key_bound("Minus") && key == K::KEY_MINUS as i32)
                || key == K::KEY_KP_ADD as i32
                || key == K::KEY_KP_SUBTRACT as i32;
            unmapped_key |= !volume;
        }
        if self.scripted {
            self.apply(&Frame::default(), dt, time, [false, false], false);
            return;
        }
        let mut modified = false;
        let frame = self.input.read_filtered(time, false, |keys| {
            if *keys & system_modifiers() != 0 {
                modified = true;
                *keys = 0;
            }
        });
        let desktop_volume = if modified {
            [false, false]
        } else {
            [self.desktop_volume(Button::VolUp), self.desktop_volume(Button::VolDown)]
        };
        self.apply(&frame, dt, time, desktop_volume, !modified && unmapped_key);
    }

    fn apply(&mut self, frame: &Frame, dt: f32, time: f64, desktop_volume: [bool; 2], unmapped_key: bool) {
        let dt = dt.max(1e-4);
        let stick = STICK.max(self.input.config.deadzone[0]);
        let (lx, ly) = frame.mapped.raw[0];
        let mut any = false;

        if self.scripted {
            self.prev_gizlet = [false; device::BUTTONS];
            self.prev_guide = false;
            self.other_down = false;
        } else {
            any |= unmapped_key;
            for b in 0..device::BUTTONS {
                let down = frame.mapped.buttons[b];
                if (down && !self.prev_gizlet[b]) || frame.presses[b] {
                    any = true;
                }
                self.prev_gizlet[b] = down;
            }
            if frame.guide && !self.prev_guide {
                any = true;
            }
            self.prev_guide = frame.guide;
            self.other_down = frame.guide
                || frame.extras.system.iter().any(|&d| d)
                || [DeviceButton::L2, DeviceButton::R2, DeviceButton::Select, DeviceButton::L3, DeviceButton::R3]
                    .iter()
                    .any(|&b| frame.mapped.down(b));
        }

        let scripted_tap = self.script.take(time);
        for (i, &b) in ALL.iter().enumerate() {
            let mut down = self.script.down(b, time);
            let mut tap = scripted_tap == Some(b);
            if !self.scripted {
                if let Some(db) = b.device() {
                    down |= frame.mapped.down(db);
                    tap |= frame.presses[db as usize];
                }
                if let Some(extra) = b.extra() {
                    down |= frame.extras.held[extra];
                    tap |= frame.extras.presses[extra];
                }
                down |= match b {
                    Button::Up => ly < -stick,
                    Button::Down => ly > stick,
                    Button::Left => lx < -stick,
                    Button::Right => lx > stick,
                    Button::VolUp => desktop_volume[0],
                    Button::VolDown => desktop_volume[1],
                    _ => false,
                };
            }
            let was = self.held[i];
            let fresh = if tap {
                self.held[i] = if down { dt } else { 0.0 };
                self.pressed[i] = true;
                true
            } else if down {
                self.held[i] = was + dt;
                let first = was == 0.0;
                let repeat = matches!(
                    b,
                    Button::Up
                        | Button::Down
                        | Button::Left
                        | Button::Right
                        | Button::L
                        | Button::R
                        | Button::VolUp
                        | Button::VolDown
                ) && was > 0.35
                    && ((was - 0.35) / 0.125).floor() != ((self.held[i] - 0.35) / 0.125).floor();
                self.pressed[i] = first || repeat;
                first
            } else {
                self.held[i] = 0.0;
                self.pressed[i] = false;
                false
            };
            if fresh && !matches!(b, Button::VolUp | Button::VolDown) {
                any = true;
            }
        }
        self.any = any;
    }

    pub fn pressed(&self, b: Button) -> bool {
        self.pressed[index(b)]
    }

    /// How long `b` has been held, in seconds; 0 when it is up.
    pub fn held(&self, b: Button) -> f32 {
        self.held[index(b)]
    }

    /// Whether any button but volume was newly pressed this frame.
    pub fn any(&self) -> bool {
        self.any
    }

    /// Whether any button is down at all.
    pub fn any_down(&self) -> bool {
        self.held.iter().any(|&h| h > 0.0) || self.other_down
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gizlet_device_input::{Pad, Raw};

    fn frame(config: &InputConfig, keys: &[&str], pads: &[Pad]) -> Frame {
        let mut raw = Raw::default();
        for key in keys {
            raw.set_key(key);
        }
        raw.pads.extend_from_slice(pads);
        Frame { mapped: config.resolve(&raw), ..Frame::default() }
    }

    #[test]
    fn default_keys_follow_device_input_and_ignore_reserved_keys() {
        let config = InputConfig::default();
        let mut c = Controls::with_config(config.clone(), Script::default(), false);
        c.apply(&frame(&config, &["Escape", "Tab", "F1", "ShiftLeft"], &[]), 0.016, 0.0, [false, false], false);
        assert!(!c.pressed(Button::B) && !c.pressed(Button::X) && !c.pressed(Button::Start));

        c.apply(&frame(&config, &["Backspace", "KeyI", "KeyP"], &[]), 0.016, 0.016, [false, false], false);
        assert!(c.pressed(Button::B) && c.pressed(Button::X) && c.pressed(Button::Start));
        assert!(c.any() && c.any_down());
    }

    #[test]
    fn scripted_presses_survive_slow_frames_in_order() {
        let script = Script::parse("A wait:1 Right Right");
        let mut c = Controls::with_config(InputConfig::default(), script, true);
        let at = |c: &mut Controls, time: f64| {
            c.apply(&Frame::default(), 0.016, time, [false, false], false);
            ALL.iter().copied().filter(|b| c.pressed(*b)).collect::<Vec<_>>()
        };
        assert_eq!(at(&mut c, 0.5), vec![]);
        // One frame passes over A's whole 0.1 s: A is still pressed, once.
        assert_eq!(at(&mut c, 1.4), vec![Button::A]);
        assert_eq!(at(&mut c, 1.42), vec![]);
        // A frame passing over both Rights presses them on two frames.
        assert_eq!(at(&mut c, 4.0), vec![Button::Right]);
        assert_eq!(at(&mut c, 4.02), vec![Button::Right]);
        assert_eq!(at(&mut c, 4.04), vec![]);
        // On time, a press held over several frames counts once.
        let mut c = Controls::with_config(InputConfig::default(), Script::parse("B"), true);
        let at = |c: &mut Controls, time: f64| {
            c.apply(&Frame::default(), 0.016, time, [false, false], false);
            c.pressed(Button::B)
        };
        assert!(at(&mut c, 1.0));
        assert!(!at(&mut c, 1.03));
        assert!(!at(&mut c, 1.06));
    }

    #[test]
    fn custom_config_rebinds_keys_and_drops_reserved_keys() {
        let config =
            InputConfig::parse(r#"{"version":1,"keyboard":{"a":["KeyZ","Escape"],"b":["KeyK"],"x":["Tab"]}}"#).unwrap();
        let mut c = Controls::with_config(config.clone(), Script::default(), false);
        c.apply(&frame(&config, &["KeyZ", "KeyK"], &[]), 0.016, 0.0, [false, false], false);
        assert!(c.pressed(Button::A) && c.pressed(Button::B));

        // X listed only a reserved key (Tab), so it keeps its default (KeyI).
        c.apply(&frame(&config, &["Tab"], &[]), 0.016, 0.016, [false, false], false);
        assert!(!c.pressed(Button::X));
        c.apply(&frame(&config, &["KeyI"], &[]), 0.016, 0.032, [false, false], false);
        assert!(c.pressed(Button::X));
    }

    #[test]
    fn swap_ab_swaps_controller_a_and_b_unless_from_file() {
        let mut east = Pad::default();
        east.buttons[device::position_index("east").unwrap()] = true;

        let mut swapped = InputConfig::default();
        swapped.swap_ab(true);
        let mut c = Controls::with_config(swapped.clone(), Script::default(), false);
        c.apply(&frame(&swapped, &[], &[east]), 0.016, 0.0, [false, false], false);
        assert!(c.pressed(Button::B) && !c.pressed(Button::A));

        let mut from_file = InputConfig::parse(r#"{"version":1}"#).unwrap();
        from_file.swap_ab(true);
        let mut c = Controls::with_config(from_file.clone(), Script::default(), false);
        c.apply(&frame(&from_file, &[], &[east]), 0.016, 0.0, [false, false], false);
        assert!(c.pressed(Button::A) && !c.pressed(Button::B));
    }

    #[test]
    fn quick_taps_and_hold_durations_work_for_unlock_and_navigation() {
        let config = InputConfig::default();
        let mut c = Controls::with_config(config.clone(), Script::default(), false);

        // Quick tap between frames: pressed once, not held, wakes locked screen.
        let mut tap_frame = Frame::default();
        tap_frame.presses[DeviceButton::A as usize] = true;
        c.apply(&tap_frame, 0.016, 0.0, [false, false], false);
        assert!(c.pressed(Button::A) && c.held(Button::A) == 0.0 && c.any() && !c.any_down());

        // Held press starting with an evdev tap accumulates hold duration cleanly.
        let mut pad = Pad::default();
        pad.buttons[device::position_index("east").unwrap()] = true;
        let mut start_hold = frame(&config, &[], &[pad]);
        start_hold.presses[DeviceButton::A as usize] = true;
        c.apply(&start_hold, 0.5, 0.5, [false, false], false);
        assert!(c.pressed(Button::A) && (c.held(Button::A) - 0.5).abs() < 1e-4 && c.any());

        let cont_hold = frame(&config, &[], &[pad]);
        c.apply(&cont_hold, 0.5, 1.0, [false, false], false);
        assert!(!c.pressed(Button::A) && (c.held(Button::A) - 1.0).abs() < 1e-4 && !c.any() && c.any_down());
    }

    #[test]
    fn volume_keys_never_wake_locked_screen_and_system_volume_does_not_double_act() {
        let config = InputConfig::default();
        let mut c = Controls::with_config(config, Script::default(), false);

        // App-handled evdev volume key presses VolUp without setting `any()`.
        let mut f = Frame::default();
        f.extras.held[device::VOLUME_UP] = true;
        f.extras.presses[device::VOLUME_UP] = true;
        c.apply(&f, 0.016, 0.0, [false, false], false);
        assert!(c.pressed(Button::VolUp) && !c.any() && c.any_down());

        // System-handled Gizlet OS volume key does not trigger VolUp or `any()`.
        let mut sys = Frame::default();
        sys.extras.system[device::VOLUME_UP] = true;
        c.apply(&sys, 0.016, 0.016, [false, false], false);
        assert!(!c.pressed(Button::VolUp) && !c.any() && c.any_down());

        // Evdev power key wakes the locked screen and triggers Button::Power.
        let mut pwr = Frame::default();
        pwr.extras.presses[device::POWER] = true;
        c.apply(&pwr, 0.016, 0.032, [false, false], false);
        assert!(c.pressed(Button::Power) && c.any());
    }

    #[test]
    fn left_stick_respects_deadzone_and_unused_buttons_set_any() {
        let config = InputConfig::parse(r#"{"version":1,"sticks":{"left":{"deadzone":0.75}}}"#).unwrap();
        let mut c = Controls::with_config(config.clone(), Script::default(), false);

        let mut pad = Pad::default();
        pad.axes[0] = 0.65;
        c.apply(&frame(&config, &[], &[pad]), 0.016, 0.0, [false, false], false);
        assert!(!c.pressed(Button::Right));

        pad.axes[0] = 0.85;
        c.apply(&frame(&config, &[], &[pad]), 0.016, 0.016, [false, false], false);
        assert!(c.pressed(Button::Right) && c.any());

        // Select (not bound to a wordbook Button) still wakes the locked screen.
        c.apply(&frame(&config, &["KeyO"], &[]), 0.016, 0.032, [false, false], false);
        assert!(c.any() && c.any_down());
    }

    #[test]
    fn scripted_mode_ignores_hardware_frames() {
        let config = InputConfig::default();
        let script = Script::parse("A");
        let mut c = Controls::with_config(config.clone(), script, true);

        c.apply(&frame(&config, &["KeyJ"], &[]), 0.016, 0.5, [true, false], true);
        assert!(!c.pressed(Button::B) && !c.pressed(Button::VolUp) && !c.any());

        c.apply(&frame(&config, &["KeyJ"], &[]), 0.016, 1.05, [false, false], false);
        assert!(c.pressed(Button::A) && !c.pressed(Button::B) && c.any());
    }

    #[test]
    fn desktop_volume_yields_when_rebound_and_modifier_mask_covers_system_modifiers() {
        let default = Controls::with_config(InputConfig::default(), Script::default(), false);
        assert!(!default.key_bound("Equal") && !default.key_bound("Minus"));

        let rebound = InputConfig::parse(r#"{"version":1,"keyboard":{"a":["Equal"],"b":["Minus"]}}"#).unwrap();
        let c = Controls::with_config(rebound, Script::default(), false);
        assert!(c.key_bound("Equal") && c.key_bound("Minus"));

        assert_eq!(system_modifiers().count_ones(), 6);
    }
}
