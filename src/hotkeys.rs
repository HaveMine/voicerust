use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::config::{CustomPreset, HotkeyConfig, PRESET_SLOT_COUNT};
use crate::state::{Preset, SharedParams};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyKey {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

impl HotkeyKey {
    pub fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_uppercase().as_str() {
            "A" => Some(Self::A),
            "B" => Some(Self::B),
            "C" => Some(Self::C),
            "D" => Some(Self::D),
            "E" => Some(Self::E),
            "F" => Some(Self::F),
            "G" => Some(Self::G),
            "H" => Some(Self::H),
            "I" => Some(Self::I),
            "J" => Some(Self::J),
            "K" => Some(Self::K),
            "L" => Some(Self::L),
            "M" => Some(Self::M),
            "N" => Some(Self::N),
            "O" => Some(Self::O),
            "P" => Some(Self::P),
            "Q" => Some(Self::Q),
            "R" => Some(Self::R),
            "S" => Some(Self::S),
            "T" => Some(Self::T),
            "U" => Some(Self::U),
            "V" => Some(Self::V),
            "W" => Some(Self::W),
            "X" => Some(Self::X),
            "Y" => Some(Self::Y),
            "Z" => Some(Self::Z),
            "0" => Some(Self::Num0),
            "1" => Some(Self::Num1),
            "2" => Some(Self::Num2),
            "3" => Some(Self::Num3),
            "4" => Some(Self::Num4),
            "5" => Some(Self::Num5),
            "6" => Some(Self::Num6),
            "7" => Some(Self::Num7),
            "8" => Some(Self::Num8),
            "9" => Some(Self::Num9),
            "F1" => Some(Self::F1),
            "F2" => Some(Self::F2),
            "F3" => Some(Self::F3),
            "F4" => Some(Self::F4),
            "F5" => Some(Self::F5),
            "F6" => Some(Self::F6),
            "F7" => Some(Self::F7),
            "F8" => Some(Self::F8),
            "F9" => Some(Self::F9),
            "F10" => Some(Self::F10),
            "F11" => Some(Self::F11),
            "F12" => Some(Self::F12),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
            Self::I => "I",
            Self::J => "J",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::U => "U",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Num0 => "0",
            Self::Num1 => "1",
            Self::Num2 => "2",
            Self::Num3 => "3",
            Self::Num4 => "4",
            Self::Num5 => "5",
            Self::Num6 => "6",
            Self::Num7 => "7",
            Self::Num8 => "8",
            Self::Num9 => "9",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
        }
    }

    pub const fn to_egui_key(self) -> egui::Key {
        match self {
            Self::A => egui::Key::A,
            Self::B => egui::Key::B,
            Self::C => egui::Key::C,
            Self::D => egui::Key::D,
            Self::E => egui::Key::E,
            Self::F => egui::Key::F,
            Self::G => egui::Key::G,
            Self::H => egui::Key::H,
            Self::I => egui::Key::I,
            Self::J => egui::Key::J,
            Self::K => egui::Key::K,
            Self::L => egui::Key::L,
            Self::M => egui::Key::M,
            Self::N => egui::Key::N,
            Self::O => egui::Key::O,
            Self::P => egui::Key::P,
            Self::Q => egui::Key::Q,
            Self::R => egui::Key::R,
            Self::S => egui::Key::S,
            Self::T => egui::Key::T,
            Self::U => egui::Key::U,
            Self::V => egui::Key::V,
            Self::W => egui::Key::W,
            Self::X => egui::Key::X,
            Self::Y => egui::Key::Y,
            Self::Z => egui::Key::Z,
            Self::Num0 => egui::Key::Num0,
            Self::Num1 => egui::Key::Num1,
            Self::Num2 => egui::Key::Num2,
            Self::Num3 => egui::Key::Num3,
            Self::Num4 => egui::Key::Num4,
            Self::Num5 => egui::Key::Num5,
            Self::Num6 => egui::Key::Num6,
            Self::Num7 => egui::Key::Num7,
            Self::Num8 => egui::Key::Num8,
            Self::Num9 => egui::Key::Num9,
            Self::F1 => egui::Key::F1,
            Self::F2 => egui::Key::F2,
            Self::F3 => egui::Key::F3,
            Self::F4 => egui::Key::F4,
            Self::F5 => egui::Key::F5,
            Self::F6 => egui::Key::F6,
            Self::F7 => egui::Key::F7,
            Self::F8 => egui::Key::F8,
            Self::F9 => egui::Key::F9,
            Self::F10 => egui::Key::F10,
            Self::F11 => egui::Key::F11,
            Self::F12 => egui::Key::F12,
        }
    }

    pub fn from_egui_key(key: egui::Key) -> Option<Self> {
        match key {
            egui::Key::A => Some(Self::A),
            egui::Key::B => Some(Self::B),
            egui::Key::C => Some(Self::C),
            egui::Key::D => Some(Self::D),
            egui::Key::E => Some(Self::E),
            egui::Key::F => Some(Self::F),
            egui::Key::G => Some(Self::G),
            egui::Key::H => Some(Self::H),
            egui::Key::I => Some(Self::I),
            egui::Key::J => Some(Self::J),
            egui::Key::K => Some(Self::K),
            egui::Key::L => Some(Self::L),
            egui::Key::M => Some(Self::M),
            egui::Key::N => Some(Self::N),
            egui::Key::O => Some(Self::O),
            egui::Key::P => Some(Self::P),
            egui::Key::Q => Some(Self::Q),
            egui::Key::R => Some(Self::R),
            egui::Key::S => Some(Self::S),
            egui::Key::T => Some(Self::T),
            egui::Key::U => Some(Self::U),
            egui::Key::V => Some(Self::V),
            egui::Key::W => Some(Self::W),
            egui::Key::X => Some(Self::X),
            egui::Key::Y => Some(Self::Y),
            egui::Key::Z => Some(Self::Z),
            egui::Key::Num0 => Some(Self::Num0),
            egui::Key::Num1 => Some(Self::Num1),
            egui::Key::Num2 => Some(Self::Num2),
            egui::Key::Num3 => Some(Self::Num3),
            egui::Key::Num4 => Some(Self::Num4),
            egui::Key::Num5 => Some(Self::Num5),
            egui::Key::Num6 => Some(Self::Num6),
            egui::Key::Num7 => Some(Self::Num7),
            egui::Key::Num8 => Some(Self::Num8),
            egui::Key::Num9 => Some(Self::Num9),
            egui::Key::F1 => Some(Self::F1),
            egui::Key::F2 => Some(Self::F2),
            egui::Key::F3 => Some(Self::F3),
            egui::Key::F4 => Some(Self::F4),
            egui::Key::F5 => Some(Self::F5),
            egui::Key::F6 => Some(Self::F6),
            egui::Key::F7 => Some(Self::F7),
            egui::Key::F8 => Some(Self::F8),
            egui::Key::F9 => Some(Self::F9),
            egui::Key::F10 => Some(Self::F10),
            egui::Key::F11 => Some(Self::F11),
            egui::Key::F12 => Some(Self::F12),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    const fn xdg_trigger_key(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
            Self::C => "c",
            Self::D => "d",
            Self::E => "e",
            Self::F => "f",
            Self::G => "g",
            Self::H => "h",
            Self::I => "i",
            Self::J => "j",
            Self::K => "k",
            Self::L => "l",
            Self::M => "m",
            Self::N => "n",
            Self::O => "o",
            Self::P => "p",
            Self::Q => "q",
            Self::R => "r",
            Self::S => "s",
            Self::T => "t",
            Self::U => "u",
            Self::V => "v",
            Self::W => "w",
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
            Self::Num0 => "0",
            Self::Num1 => "1",
            Self::Num2 => "2",
            Self::Num3 => "3",
            Self::Num4 => "4",
            Self::Num5 => "5",
            Self::Num6 => "6",
            Self::Num7 => "7",
            Self::Num8 => "8",
            Self::Num9 => "9",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
        }
    }

    #[cfg(target_os = "linux")]
    const fn x11_keysym(self) -> u32 {
        match self {
            Self::A => 0x0061,
            Self::B => 0x0062,
            Self::C => 0x0063,
            Self::D => 0x0064,
            Self::E => 0x0065,
            Self::F => 0x0066,
            Self::G => 0x0067,
            Self::H => 0x0068,
            Self::I => 0x0069,
            Self::J => 0x006a,
            Self::K => 0x006b,
            Self::L => 0x006c,
            Self::M => 0x006d,
            Self::N => 0x006e,
            Self::O => 0x006f,
            Self::P => 0x0070,
            Self::Q => 0x0071,
            Self::R => 0x0072,
            Self::S => 0x0073,
            Self::T => 0x0074,
            Self::U => 0x0075,
            Self::V => 0x0076,
            Self::W => 0x0077,
            Self::X => 0x0078,
            Self::Y => 0x0079,
            Self::Z => 0x007a,
            Self::Num0 => 0x0030,
            Self::Num1 => 0x0031,
            Self::Num2 => 0x0032,
            Self::Num3 => 0x0033,
            Self::Num4 => 0x0034,
            Self::Num5 => 0x0035,
            Self::Num6 => 0x0036,
            Self::Num7 => 0x0037,
            Self::Num8 => 0x0038,
            Self::Num9 => 0x0039,
            Self::F1 => 0xffbe,
            Self::F2 => 0xffbf,
            Self::F3 => 0xffc0,
            Self::F4 => 0xffc1,
            Self::F5 => 0xffc2,
            Self::F6 => 0xffc3,
            Self::F7 => 0xffc4,
            Self::F8 => 0xffc5,
            Self::F9 => 0xffc6,
            Self::F10 => 0xffc7,
            Self::F11 => 0xffc8,
            Self::F12 => 0xffc9,
        }
    }

    #[cfg(target_os = "windows")]
    const fn win32_vk(self) -> u32 {
        match self {
            Self::A => 0x41,
            Self::B => 0x42,
            Self::C => 0x43,
            Self::D => 0x44,
            Self::E => 0x45,
            Self::F => 0x46,
            Self::G => 0x47,
            Self::H => 0x48,
            Self::I => 0x49,
            Self::J => 0x4A,
            Self::K => 0x4B,
            Self::L => 0x4C,
            Self::M => 0x4D,
            Self::N => 0x4E,
            Self::O => 0x4F,
            Self::P => 0x50,
            Self::Q => 0x51,
            Self::R => 0x52,
            Self::S => 0x53,
            Self::T => 0x54,
            Self::U => 0x55,
            Self::V => 0x56,
            Self::W => 0x57,
            Self::X => 0x58,
            Self::Y => 0x59,
            Self::Z => 0x5A,
            Self::Num0 => 0x30,
            Self::Num1 => 0x31,
            Self::Num2 => 0x32,
            Self::Num3 => 0x33,
            Self::Num4 => 0x34,
            Self::Num5 => 0x35,
            Self::Num6 => 0x36,
            Self::Num7 => 0x37,
            Self::Num8 => 0x38,
            Self::Num9 => 0x39,
            Self::F1 => 0x70,
            Self::F2 => 0x71,
            Self::F3 => 0x72,
            Self::F4 => 0x73,
            Self::F5 => 0x74,
            Self::F6 => 0x75,
            Self::F7 => 0x76,
            Self::F8 => 0x77,
            Self::F9 => 0x78,
            Self::F10 => 0x79,
            Self::F11 => 0x7A,
            Self::F12 => 0x7B,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: HotkeyKey,
}

impl HotkeyBinding {
    pub fn parse(spec: &str) -> Option<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut super_key = false;
        let mut key: Option<HotkeyKey> = None;

        for part in trimmed.split('+') {
            let tok = part.trim();
            if tok.is_empty() {
                continue;
            }
            match tok.to_ascii_uppercase().as_str() {
                "CTRL" | "CONTROL" => ctrl = true,
                "ALT" | "OPTION" => alt = true,
                "SHIFT" => shift = true,
                "SUPER" | "WIN" | "META" | "LOGO" | "CMD" => super_key = true,
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = HotkeyKey::parse(tok);
                    key?;
                }
            }
        }

        Some(Self {
            ctrl,
            alt,
            shift,
            super_key,
            key: key?,
        })
    }

    pub fn format_label(self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.super_key {
            parts.push("Super");
        }
        parts.push(self.key.label());
        parts.join("+")
    }

    #[cfg(target_os = "linux")]
    pub fn to_xdg_trigger(self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("CTRL");
        }
        if self.alt {
            parts.push("ALT");
        }
        if self.shift {
            parts.push("SHIFT");
        }
        if self.super_key {
            parts.push("LOGO");
        }
        parts.push(self.key.xdg_trigger_key());
        parts.join("+")
    }

    pub fn matches_egui(self, input: &egui::InputState) -> bool {
        let mods = input.modifiers;
        let ctrl_ok = mods.ctrl == self.ctrl;
        let alt_ok = mods.alt == self.alt;
        let shift_ok = mods.shift == self.shift;
        let super_ok = mods.mac_cmd == self.super_key;
        ctrl_ok && alt_ok && shift_ok && super_ok && input.key_pressed(self.key.to_egui_key())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleBypass,
    ToggleListen,
    NextPreset,
    PresetSlot(usize),
}

impl HotkeyAction {
    #[cfg(target_os = "linux")]
    pub const fn portal_id(self) -> &'static str {
        match self {
            Self::ToggleBypass => "toggle_bypass",
            Self::ToggleListen => "toggle_listen",
            Self::NextPreset => "next_preset",
            Self::PresetSlot(0) => "preset_1",
            Self::PresetSlot(1) => "preset_2",
            Self::PresetSlot(2) => "preset_3",
            Self::PresetSlot(_) => "preset_4",
        }
    }

    #[cfg(target_os = "linux")]
    pub fn from_portal_id(id: &str) -> Option<Self> {
        match id {
            "toggle_bypass" => Some(Self::ToggleBypass),
            "toggle_listen" => Some(Self::ToggleListen),
            "next_preset" => Some(Self::NextPreset),
            "preset_1" => Some(Self::PresetSlot(0)),
            "preset_2" => Some(Self::PresetSlot(1)),
            "preset_3" => Some(Self::PresetSlot(2)),
            "preset_4" => Some(Self::PresetSlot(3)),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub const fn description(self) -> &'static str {
        match self {
            Self::ToggleBypass => "VoiceRust: Toggle Master Bypass",
            Self::ToggleListen => "VoiceRust: Toggle Listen Myself",
            Self::NextPreset => "VoiceRust: Next Voice Preset",
            Self::PresetSlot(0) => "VoiceRust: Preset Slot 1",
            Self::PresetSlot(1) => "VoiceRust: Preset Slot 2",
            Self::PresetSlot(2) => "VoiceRust: Preset Slot 3",
            Self::PresetSlot(_) => "VoiceRust: Preset Slot 4",
        }
    }

    #[cfg(target_os = "windows")]
    pub const fn win_id(self) -> i32 {
        match self {
            Self::ToggleBypass => 101,
            Self::ToggleListen => 102,
            Self::NextPreset => 103,
            Self::PresetSlot(idx) => 110 + idx as i32,
        }
    }

    #[cfg(target_os = "windows")]
    pub fn from_win_id(id: i32) -> Option<Self> {
        match id {
            101 => Some(Self::ToggleBypass),
            102 => Some(Self::ToggleListen),
            103 => Some(Self::NextPreset),
            110..=113 => Some(Self::PresetSlot((id - 110) as usize)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum HotkeyStatus {
    Disabled,
    Starting,
    WaylandPortal,
    X11Global,
    WindowsGlobal,
    InAppOnly(String),
}

impl HotkeyStatus {
    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Starting => "Connecting...",
            Self::WaylandPortal => "Global (Wayland Portal)",
            Self::X11Global => "Global (X11)",
            Self::WindowsGlobal => "Global (Windows)",
            Self::InAppOnly(_) => "In-App Only",
        }
    }

    pub fn is_global(&self) -> bool {
        matches!(
            self,
            Self::WaylandPortal | Self::X11Global | Self::WindowsGlobal
        )
    }
}

#[derive(Debug, Clone)]
pub struct HotkeyEvent {
    pub active_preset_name: Option<String>,
    pub summary: String,
    pub preset_changed: bool,
}

#[derive(Debug, Clone)]
pub struct HotkeyRuntimeData {
    pub custom_presets: Vec<CustomPreset>,
    pub slot_targets: [String; PRESET_SLOT_COUNT],
    pub active_preset_name: Option<String>,
    pub can_toggle_listen: bool,
}

fn collect_bindings(cfg: &HotkeyConfig) -> Vec<(HotkeyAction, HotkeyBinding)> {
    let mut out = Vec::new();
    let pairs = [
        (HotkeyAction::ToggleBypass, cfg.toggle_bypass.as_str()),
        (HotkeyAction::ToggleListen, cfg.toggle_listen.as_str()),
        (HotkeyAction::NextPreset, cfg.next_preset.as_str()),
        (HotkeyAction::PresetSlot(0), cfg.preset_slots[0].as_str()),
        (HotkeyAction::PresetSlot(1), cfg.preset_slots[1].as_str()),
        (HotkeyAction::PresetSlot(2), cfg.preset_slots[2].as_str()),
        (HotkeyAction::PresetSlot(3), cfg.preset_slots[3].as_str()),
    ];
    for (action, spec) in pairs {
        if let Some(binding) = HotkeyBinding::parse(spec) {
            out.push((action, binding));
        }
    }
    out
}

pub fn execute_action(
    action: HotkeyAction,
    params: &SharedParams,
    runtime: &Mutex<HotkeyRuntimeData>,
) -> Option<HotkeyEvent> {
    match action {
        HotkeyAction::ToggleBypass => {
            let prev = params.bypass.fetch_xor(true, Ordering::Relaxed);
            let now = !prev;
            Some(HotkeyEvent {
                active_preset_name: None,
                summary: if now {
                    "Master Bypass: ON".to_string()
                } else {
                    "Master Bypass: OFF".to_string()
                },
                preset_changed: false,
            })
        }
        HotkeyAction::ToggleListen => {
            let allowed = runtime
                .lock()
                .map(|r| r.can_toggle_listen)
                .unwrap_or(false);
            if !allowed {
                return None;
            }
            let prev = params.monitor_enabled.fetch_xor(true, Ordering::Relaxed);
            let now = !prev;
            Some(HotkeyEvent {
                active_preset_name: None,
                summary: if now {
                    "Listen Myself: ON".to_string()
                } else {
                    "Listen Myself: OFF".to_string()
                },
                preset_changed: false,
            })
        }
        HotkeyAction::NextPreset => {
            let mut rt = runtime.lock().ok()?;
            let mut all_names: Vec<String> = Preset::ALL
                .iter()
                .map(|p| p.label().to_string())
                .collect();
            for cp in &rt.custom_presets {
                all_names.push(cp.name.clone());
            }
            if all_names.is_empty() {
                return None;
            }
            let next_idx = match rt.active_preset_name.as_deref() {
                Some(curr) => all_names
                    .iter()
                    .position(|n| n == curr)
                    .map(|i| (i + 1) % all_names.len())
                    .unwrap_or(0),
                None => 0,
            };
            let target = all_names[next_idx].clone();
            apply_named_preset(&target, params, &rt.custom_presets)?;
            rt.active_preset_name = Some(target.clone());
            Some(HotkeyEvent {
                active_preset_name: Some(target.clone()),
                summary: format!("Preset: {target}"),
                preset_changed: true,
            })
        }
        HotkeyAction::PresetSlot(slot) => {
            let mut rt = runtime.lock().ok()?;
            let target = rt.slot_targets.get(slot)?.clone();
            if target.is_empty() {
                return None;
            }
            apply_named_preset(&target, params, &rt.custom_presets)?;
            rt.active_preset_name = Some(target.clone());
            Some(HotkeyEvent {
                active_preset_name: Some(target.clone()),
                summary: format!("Preset: {target}"),
                preset_changed: true,
            })
        }
    }
}

pub fn apply_named_preset(
    name: &str,
    params: &SharedParams,
    custom_presets: &[CustomPreset],
) -> Option<()> {
    if let Some(builtin) = Preset::from_label(name) {
        params.apply_preset(builtin);
        return Some(());
    }
    if let Some(custom) = custom_presets.iter().find(|p| p.name == name) {
        params.apply_snapshot(&custom.dsp, true);
        return Some(());
    }
    None
}

struct BackendHandle {
    stop: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    portal_close: Arc<Mutex<Option<(zbus::blocking::Connection, String)>>>,
    #[cfg(target_os = "windows")]
    win_thread_id: Arc<std::sync::atomic::AtomicU32>,
}

impl Drop for BackendHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        if let Ok(mut guard) = self.portal_close.lock()
            && let Some((conn, session_path)) = guard.take()
        {
            let _ = std::thread::spawn(move || {
                if let Ok(proxy) = zbus::blocking::Proxy::new(
                    &conn,
                    "org.freedesktop.portal.Desktop",
                    session_path.as_str(),
                    "org.freedesktop.portal.Session",
                ) {
                    let _ = proxy.call_method("Close", &());
                }
            });
        }
        #[cfg(target_os = "windows")]
        {
            let tid = self.win_thread_id.load(Ordering::Relaxed);
            if tid != 0 {
                unsafe { win32::PostThreadMessageW(tid, win32::WM_QUIT, 0, 0) };
            }
        }
    }
}

pub struct HotkeyManager {
    params: Arc<SharedParams>,
    runtime: Arc<Mutex<HotkeyRuntimeData>>,
    status: Arc<Mutex<HotkeyStatus>>,
    #[allow(dead_code)]
    event_tx: Sender<HotkeyEvent>,
    event_rx: Receiver<HotkeyEvent>,
    backend: Option<BackendHandle>,
    bindings: Vec<(HotkeyAction, HotkeyBinding)>,
    enabled: bool,
}

impl HotkeyManager {
    pub fn new(
        params: Arc<SharedParams>,
        cfg: &HotkeyConfig,
        runtime_data: HotkeyRuntimeData,
    ) -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let mut mgr = Self {
            params,
            runtime: Arc::new(Mutex::new(runtime_data)),
            status: Arc::new(Mutex::new(HotkeyStatus::Disabled)),
            event_tx,
            event_rx,
            backend: None,
            bindings: Vec::new(),
            enabled: false,
        };
        mgr.reload(cfg);
        mgr
    }

    pub fn sync_runtime(&self, data: HotkeyRuntimeData) {
        if let Ok(mut rt) = self.runtime.lock() {
            *rt = data;
        }
    }

    pub fn status(&self) -> HotkeyStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(HotkeyStatus::Disabled)
    }

    pub fn poll_events(&self) -> Vec<HotkeyEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            events.push(ev);
        }
        events
    }

    pub fn handle_in_app_keys(&self, ctx: &egui::Context) -> Vec<HotkeyEvent> {
        if !self.enabled || ctx.wants_keyboard_input() {
            return Vec::new();
        }
        let status = self.status();
        if status.is_global() {
            return Vec::new();
        }
        let mut triggered = Vec::new();
        ctx.input(|input| {
            for &(action, binding) in &self.bindings {
                if binding.matches_egui(input) {
                    triggered.push(action);
                }
            }
        });
        let mut events = Vec::new();
        for action in triggered {
            if let Some(ev) = execute_action(action, &self.params, &self.runtime) {
                events.push(ev);
            }
        }
        events
    }

    pub fn reload(&mut self, cfg: &HotkeyConfig) {
        self.backend = None;
        self.enabled = cfg.enabled;
        self.bindings = collect_bindings(cfg);

        if !cfg.enabled {
            if let Ok(mut s) = self.status.lock() {
                *s = HotkeyStatus::Disabled;
            }
            return;
        }

        if let Ok(mut s) = self.status.lock() {
            *s = HotkeyStatus::Starting;
        }

        let stop = Arc::new(AtomicBool::new(false));

        #[cfg(target_os = "linux")]
        {
            let portal_close = Arc::new(Mutex::new(None));
            let handle = BackendHandle {
                stop: Arc::clone(&stop),
                portal_close: Arc::clone(&portal_close),
            };
            let bindings = self.bindings.clone();
            let params = Arc::clone(&self.params);
            let runtime = Arc::clone(&self.runtime);
            let status = Arc::clone(&self.status);
            let tx = self.event_tx.clone();

            let _ = std::thread::Builder::new()
                .name("voicerust-hotkeys".to_string())
                .spawn(move || {
                    linux_hotkey_worker(
                        bindings,
                        params,
                        runtime,
                        status,
                        tx,
                        stop,
                        portal_close,
                    );
                });

            self.backend = Some(handle);
        }

        #[cfg(target_os = "windows")]
        {
            let win_thread_id = Arc::new(std::sync::atomic::AtomicU32::new(0));
            let handle = BackendHandle {
                stop: Arc::clone(&stop),
                win_thread_id: Arc::clone(&win_thread_id),
            };
            let bindings = self.bindings.clone();
            let params = Arc::clone(&self.params);
            let runtime = Arc::clone(&self.runtime);
            let status = Arc::clone(&self.status);
            let tx = self.event_tx.clone();

            let _ = std::thread::Builder::new()
                .name("voicerust-hotkeys".to_string())
                .spawn(move || {
                    win32::windows_hotkey_worker(
                        bindings,
                        params,
                        runtime,
                        status,
                        tx,
                        stop,
                        win_thread_id,
                    );
                });

            self.backend = Some(handle);
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            if let Ok(mut s) = self.status.lock() {
                *s = HotkeyStatus::InAppOnly(
                    "Global hotkeys on macOS require Accessibility permission; using in-app shortcuts."
                        .to_string(),
                );
            }
            self.backend = Some(BackendHandle { stop });
        }
    }
}

#[cfg(target_os = "linux")]
fn set_status(status: &Mutex<HotkeyStatus>, value: HotkeyStatus) {
    if let Ok(mut guard) = status.lock() {
        *guard = value;
    }
}

#[cfg(target_os = "linux")]
fn linux_hotkey_worker(
    bindings: Vec<(HotkeyAction, HotkeyBinding)>,
    params: Arc<SharedParams>,
    runtime: Arc<Mutex<HotkeyRuntimeData>>,
    status: Arc<Mutex<HotkeyStatus>>,
    tx: Sender<HotkeyEvent>,
    stop: Arc<AtomicBool>,
    portal_close: Arc<Mutex<Option<(zbus::blocking::Connection, String)>>>,
) {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false);

    if is_wayland {
        match run_wayland_portal(
            &bindings,
            &params,
            &runtime,
            &status,
            &tx,
            &stop,
            &portal_close,
        ) {
            Ok(()) => return,
            Err(portal_err) => {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if std::env::var_os("DISPLAY").is_some()
                    && run_x11_hotkeys(&bindings, &params, &runtime, &status, &tx, &stop).is_ok()
                {
                    return;
                }
                set_status(
                    &status,
                    HotkeyStatus::InAppOnly(format!(
                        "Wayland GlobalShortcuts portal unavailable ({portal_err}); using in-app shortcuts."
                    )),
                );
                return;
            }
        }
    }

    if std::env::var_os("DISPLAY").is_some() {
        match run_x11_hotkeys(&bindings, &params, &runtime, &status, &tx, &stop) {
            Ok(()) => return,
            Err(x11_err) => {
                set_status(
                    &status,
                    HotkeyStatus::InAppOnly(format!(
                        "X11 global grab unavailable ({x11_err}); using in-app shortcuts."
                    )),
                );
                return;
            }
        }
    }

    set_status(
        &status,
        HotkeyStatus::InAppOnly("No global hotkey backend available; using in-app shortcuts.".to_string()),
    );
}

#[cfg(target_os = "linux")]
fn run_wayland_portal(
    bindings: &[(HotkeyAction, HotkeyBinding)],
    params: &Arc<SharedParams>,
    runtime: &Arc<Mutex<HotkeyRuntimeData>>,
    status: &Arc<Mutex<HotkeyStatus>>,
    tx: &Sender<HotkeyEvent>,
    stop: &Arc<AtomicBool>,
    portal_close: &Arc<Mutex<Option<(zbus::blocking::Connection, String)>>>,
) -> Result<(), String> {
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    let conn = Connection::session().map_err(|e| format!("D-Bus session error: {e}"))?;
    let unique = conn
        .unique_name()
        .ok_or_else(|| "Missing D-Bus unique name".to_string())?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);

    let portal = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.GlobalShortcuts",
    )
    .map_err(|e| format!("GlobalShortcuts proxy error: {e}"))?;

    let create_token = format!("vr_cs_{nonce}");
    let session_token = format!("vr_sess_{nonce}");
    let create_req_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{create_token}");

    let create_req_proxy = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        create_req_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(|e| format!("Request proxy error: {e}"))?;
    let mut create_responses = create_req_proxy
        .receive_signal("Response")
        .map_err(|e| format!("Signal subscribe error: {e}"))?;

    let mut create_opts: HashMap<&str, Value<'_>> = HashMap::new();
    create_opts.insert("handle_token", Value::from(create_token.as_str()));
    create_opts.insert("session_handle_token", Value::from(session_token.as_str()));

    let _: OwnedObjectPath = portal
        .call("CreateSession", &(create_opts,))
        .map_err(|e| format!("CreateSession failed: {e}"))?;

    let create_msg = create_responses
        .next()
        .ok_or_else(|| "CreateSession returned no response".to_string())?;
    let (create_code, mut create_res): (u32, HashMap<String, OwnedValue>) = create_msg
        .body()
        .deserialize()
        .map_err(|e| format!("CreateSession response decode failed: {e}"))?;
    if create_code != 0 {
        return Err(format!("CreateSession rejected (code {create_code})"));
    }
    let session_handle_str: String = create_res
        .remove("session_handle")
        .and_then(|v| String::try_from(v).ok())
        .ok_or_else(|| "Missing session_handle in CreateSession response".to_string())?;
    let session_path = OwnedObjectPath::try_from(session_handle_str.clone())
        .map_err(|e| format!("Invalid session_handle path: {e}"))?;

    if let Ok(mut guard) = portal_close.lock() {
        *guard = Some((conn.clone(), session_handle_str.clone()));
    }

    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }

    let bind_token = format!("vr_bs_{nonce}");
    let bind_req_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{bind_token}");
    let bind_req_proxy = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        bind_req_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(|e| format!("BindShortcuts request proxy error: {e}"))?;
    let mut bind_responses = bind_req_proxy
        .receive_signal("Response")
        .map_err(|e| format!("BindShortcuts response subscribe error: {e}"))?;

    let trigger_strings: Vec<String> = bindings.iter().map(|(_, b)| b.to_xdg_trigger()).collect();
    let mut shortcuts_arg: Vec<(&str, HashMap<&str, Value<'_>>)> =
        Vec::with_capacity(bindings.len());
    for ((action, _), trigger) in bindings.iter().zip(trigger_strings.iter()) {
        let mut props: HashMap<&str, Value<'_>> = HashMap::new();
        props.insert("description", Value::from(action.description()));
        props.insert("preferred_trigger", Value::from(trigger.as_str()));
        shortcuts_arg.push((action.portal_id(), props));
    }

    let mut bind_opts: HashMap<&str, Value<'_>> = HashMap::new();
    bind_opts.insert("handle_token", Value::from(bind_token.as_str()));

    let mut activated_stream = portal
        .receive_signal("Activated")
        .map_err(|e| format!("Activated signal subscribe error: {e}"))?;

    let _: OwnedObjectPath = portal
        .call("BindShortcuts", &(session_path.clone(), shortcuts_arg, "", bind_opts))
        .map_err(|e| format!("BindShortcuts failed: {e}"))?;

    if let Some(bind_msg) = bind_responses.next() {
        let (bind_code, _): (u32, HashMap<String, OwnedValue>) = bind_msg
            .body()
            .deserialize()
            .map_err(|e| format!("BindShortcuts response decode failed: {e}"))?;
        if bind_code != 0 {
            return Err(format!("BindShortcuts rejected (code {bind_code})"));
        }
    }

    set_status(status, HotkeyStatus::WaylandPortal);

    for signal in &mut activated_stream {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok((sig_session, shortcut_id, _ts, _opts)) = signal.body().deserialize::<(
            OwnedObjectPath,
            String,
            u64,
            HashMap<String, OwnedValue>,
        )>() else {
            continue;
        };
        if sig_session != session_path {
            continue;
        }
        if let Some(action) = HotkeyAction::from_portal_id(&shortcut_id)
            && let Some(ev) = execute_action(action, params, runtime)
        {
            let _ = tx.send(ev);
        }
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn run_x11_hotkeys(
    bindings: &[(HotkeyAction, HotkeyBinding)],
    params: &Arc<SharedParams>,
    runtime: &Arc<Mutex<HotkeyRuntimeData>>,
    status: &Arc<Mutex<HotkeyStatus>>,
    tx: &Sender<HotkeyEvent>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};

    let (conn, screen_num) =
        x11rb::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
    let setup = conn.setup();
    let root = setup.roots[screen_num].root;
    let min_kc = setup.min_keycode;
    let max_kc = setup.max_keycode;
    let count = max_kc.saturating_sub(min_kc).saturating_add(1);

    let mapping = conn
        .get_keyboard_mapping(min_kc, count)
        .map_err(|e| format!("X11 keymap request failed: {e}"))?
        .reply()
        .map_err(|e| format!("X11 keymap reply failed: {e}"))?;
    let syms_per_code = mapping.keysyms_per_keycode as usize;

    let find_keycode = |target_sym: u32| -> Option<u8> {
        if syms_per_code == 0 {
            return None;
        }
        for (i, chunk) in mapping.keysyms.chunks(syms_per_code).enumerate() {
            if chunk.contains(&target_sym) {
                return Some(min_kc.saturating_add(i as u8));
            }
        }
        None
    };

    let ignore_masks = [
        0_u16,
        u16::from(ModMask::LOCK),
        u16::from(ModMask::M2),
        u16::from(ModMask::LOCK) | u16::from(ModMask::M2),
    ];

    let mut registered: Vec<(u8, u16, HotkeyAction)> = Vec::new();
    for &(action, binding) in bindings {
        let Some(keycode) = find_keycode(binding.key.x11_keysym()) else {
            continue;
        };
        let mut mask = 0_u16;
        if binding.ctrl {
            mask |= u16::from(ModMask::CONTROL);
        }
        if binding.alt {
            mask |= u16::from(ModMask::M1);
        }
        if binding.shift {
            mask |= u16::from(ModMask::SHIFT);
        }
        if binding.super_key {
            mask |= u16::from(ModMask::M4);
        }
        for extra in ignore_masks {
            let _ = conn.grab_key(
                false,
                root,
                (mask | extra).into(),
                keycode,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
        }
        registered.push((keycode, mask, action));
    }
    conn.flush().map_err(|e| format!("X11 flush failed: {e}"))?;

    set_status(status, HotkeyStatus::X11Global);

    let relevant_mask = u16::from(ModMask::CONTROL)
        | u16::from(ModMask::M1)
        | u16::from(ModMask::SHIFT)
        | u16::from(ModMask::M4);

    while !stop.load(Ordering::Relaxed) {
        while let Ok(Some(event)) = conn.poll_for_event() {
            if let Event::KeyPress(ev) = event {
                let state_bits = u16::from(ev.state) & relevant_mask;
                for &(kc, mask, action) in &registered {
                    if ev.detail == kc
                        && state_bits == mask
                        && let Some(hot_ev) = execute_action(action, params, runtime)
                    {
                        let _ = tx.send(hot_ev);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    for &(kc, mask, _) in &registered {
        for extra in ignore_masks {
            let _ = conn.ungrab_key(kc, root, (mask | extra).into());
        }
    }
    let _ = conn.flush();

    Ok(())
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::atomic::AtomicU32;

    pub const WM_HOTKEY: u32 = 0x0312;
    pub const WM_QUIT: u32 = 0x0012;
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    #[repr(C)]
    #[allow(dead_code)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[allow(dead_code)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        fn GetMessageW(
            lp_msg: *mut Msg,
            hwnd: *mut c_void,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        pub fn PostThreadMessageW(
            id_thread: u32,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    pub fn windows_hotkey_worker(
        bindings: Vec<(HotkeyAction, HotkeyBinding)>,
        params: Arc<SharedParams>,
        runtime: Arc<Mutex<HotkeyRuntimeData>>,
        status: Arc<Mutex<HotkeyStatus>>,
        tx: Sender<HotkeyEvent>,
        stop: Arc<AtomicBool>,
        thread_id_out: Arc<AtomicU32>,
    ) {
        let tid = unsafe { GetCurrentThreadId() };
        thread_id_out.store(tid, Ordering::Relaxed);

        let mut registered_ids = Vec::new();
        for &(action, binding) in &bindings {
            let mut mods = MOD_NOREPEAT;
            if binding.ctrl {
                mods |= MOD_CONTROL;
            }
            if binding.alt {
                mods |= MOD_ALT;
            }
            if binding.shift {
                mods |= MOD_SHIFT;
            }
            if binding.super_key {
                mods |= MOD_WIN;
            }
            let id = action.win_id();
            if unsafe { RegisterHotKey(null_mut(), id, mods, binding.key.win32_vk()) } != 0 {
                registered_ids.push(id);
            }
        }

        if let Ok(mut guard) = status.lock() {
            *guard = if registered_ids.is_empty() && !bindings.is_empty() {
                HotkeyStatus::InAppOnly(
                    "Windows RegisterHotKey failed (keys may be in use); using in-app shortcuts."
                        .to_string(),
                )
            } else {
                HotkeyStatus::WindowsGlobal
            };
        }

        let mut msg = Msg {
            hwnd: null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };

        while !stop.load(Ordering::Relaxed) {
            let ret = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            if msg.message == WM_HOTKEY
                && let Some(action) = HotkeyAction::from_win_id(msg.wparam as i32)
                && let Some(ev) = execute_action(action, &params, &runtime)
            {
                let _ = tx.send(ev);
            }
        }

        for id in registered_ids {
            unsafe { UnregisterHotKey(null_mut(), id) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_binding_parse_and_format() {
        let b = HotkeyBinding::parse("ctrl+shift+b").expect("should parse");
        assert!(b.ctrl && b.shift && !b.alt && !b.super_key);
        assert_eq!(b.key, HotkeyKey::B);
        assert_eq!(b.format_label(), "Ctrl+Shift+B");

        let f9 = HotkeyBinding::parse("F9").expect("should parse F9");
        assert!(!f9.ctrl && !f9.alt && !f9.shift && !f9.super_key);
        assert_eq!(f9.format_label(), "F9");

        assert!(HotkeyBinding::parse("").is_none());
        assert!(HotkeyBinding::parse("Ctrl+Shift").is_none());
        assert!(HotkeyBinding::parse("Ctrl+InvalidKey").is_none());
    }
}
