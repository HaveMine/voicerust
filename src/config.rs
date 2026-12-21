use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use crate::state::DspSnapshot;

pub const PRESET_SLOT_COUNT: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct CustomPreset {
    pub name: String,
    pub dsp: DspSnapshot,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub toggle_bypass: String,
    pub toggle_listen: String,
    pub next_preset: String,
    pub preset_slots: [String; PRESET_SLOT_COUNT],
    pub preset_slot_targets: [String; PRESET_SLOT_COUNT],
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            toggle_bypass: "Ctrl+Shift+B".to_string(),
            toggle_listen: "Ctrl+Shift+M".to_string(),
            next_preset: "Ctrl+Shift+N".to_string(),
            preset_slots: [
                "Ctrl+Shift+1".to_string(),
                "Ctrl+Shift+2".to_string(),
                "Ctrl+Shift+3".to_string(),
                "Ctrl+Shift+4".to_string(),
            ],
            preset_slot_targets: [
                "Clean".to_string(),
                "Chipmunk".to_string(),
                "Demon".to_string(),
                "Walkie-Talkie".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub monitor_device: Option<String>,
    pub buffer_frames: u32,
    pub input_gain_db: f32,
    pub output_gain_db: f32,
    pub monitor_gain_db: f32,
    pub active_preset_name: Option<String>,
    pub dsp: DspSnapshot,
    pub custom_presets: Vec<CustomPreset>,
    pub hotkeys: HotkeyConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            output_device: None,
            monitor_device: None,
            buffer_frames: 256,
            input_gain_db: 0.0,
            output_gain_db: 0.0,
            monitor_gain_db: 0.0,
            active_preset_name: Some("Clean".to_string()),
            dsp: DspSnapshot::default(),
            custom_presets: Vec::new(),
            hotkeys: HotkeyConfig::default(),
        }
    }
}

pub fn config_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.is_empty()
        {
            return Some(PathBuf::from(appdata).join("voicerust").join("config.toml"));
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.is_empty()
        {
            return Some(
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("voicerust")
                    .join("config.toml"),
            );
        }
        None
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("voicerust").join("config.toml"));
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.is_empty()
        {
            return Some(
                PathBuf::from(home)
                    .join(".config")
                    .join("voicerust")
                    .join("config.toml"),
            );
        }
        None
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let Some(path) = config_file_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::from_toml(&content)
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = config_file_path()
            .ok_or_else(|| "Could not determine user config directory".to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {e}"))?;
        }
        let tmp_path = path.with_extension("toml.tmp");
        let serialized = self.to_toml();
        fs::write(&tmp_path, serialized)
            .map_err(|e| format!("Failed to write config file: {e}"))?;
        fs::rename(&tmp_path, &path)
            .map_err(|e| format!("Failed to finalize config file: {e}"))?;
        Ok(path)
    }

    pub fn to_toml(&self) -> String {
        let mut out = String::with_capacity(2048);

        let _ = writeln!(out, "[general]");
        write_opt_str(&mut out, "input_device", self.input_device.as_deref());
        write_opt_str(&mut out, "output_device", self.output_device.as_deref());
        write_opt_str(&mut out, "monitor_device", self.monitor_device.as_deref());
        let _ = writeln!(out, "buffer_frames = {}", self.buffer_frames);
        let _ = writeln!(out, "input_gain_db = {:.3}", self.input_gain_db);
        let _ = writeln!(out, "output_gain_db = {:.3}", self.output_gain_db);
        let _ = writeln!(out, "monitor_gain_db = {:.3}", self.monitor_gain_db);
        write_opt_str(
            &mut out,
            "active_preset_name",
            self.active_preset_name.as_deref(),
        );

        let _ = writeln!(out, "\n[dsp]");
        write_dsp(&mut out, &self.dsp);

        let _ = writeln!(out, "\n[hotkeys]");
        let _ = writeln!(out, "enabled = {}", self.hotkeys.enabled);
        let _ = writeln!(
            out,
            "toggle_bypass = {}",
            quote_toml(&self.hotkeys.toggle_bypass)
        );
        let _ = writeln!(
            out,
            "toggle_listen = {}",
            quote_toml(&self.hotkeys.toggle_listen)
        );
        let _ = writeln!(
            out,
            "next_preset = {}",
            quote_toml(&self.hotkeys.next_preset)
        );
        for idx in 0..PRESET_SLOT_COUNT {
            let n = idx + 1;
            let _ = writeln!(
                out,
                "preset_slot_{n} = {}",
                quote_toml(&self.hotkeys.preset_slots[idx])
            );
            let _ = writeln!(
                out,
                "preset_target_{n} = {}",
                quote_toml(&self.hotkeys.preset_slot_targets[idx])
            );
        }

        for preset in &self.custom_presets {
            let _ = writeln!(out, "\n[[custom_presets]]");
            let _ = writeln!(out, "name = {}", quote_toml(&preset.name));
            write_dsp(&mut out, &preset.dsp);
        }

        out
    }

    pub fn from_toml(input: &str) -> Self {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Section {
            None,
            General,
            Dsp,
            Hotkeys,
            CustomPreset,
        }

        let mut cfg = Self::default();
        let mut section = Section::None;

        for raw_line in input.lines() {
            let line = strip_inline_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line == "[[custom_presets]]" {
                cfg.custom_presets.push(CustomPreset {
                    name: String::new(),
                    dsp: DspSnapshot::default(),
                });
                section = Section::CustomPreset;
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = match line[1..line.len() - 1].trim() {
                    "general" => Section::General,
                    "dsp" => Section::Dsp,
                    "hotkeys" => Section::Hotkeys,
                    _ => Section::None,
                };
                continue;
            }

            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim();
            let val = raw_val.trim();

            match section {
                Section::General => match key {
                    "input_device" => cfg.input_device = parse_opt_string(val),
                    "output_device" => cfg.output_device = parse_opt_string(val),
                    "monitor_device" => cfg.monitor_device = parse_opt_string(val),
                    "buffer_frames" => {
                        if let Ok(v) = val.parse::<u32>()
                            && matches!(v, 128 | 256 | 512 | 1024)
                        {
                            cfg.buffer_frames = v;
                        }
                    }
                    "input_gain_db" => {
                        if let Ok(v) = val.parse::<f32>() {
                            cfg.input_gain_db = v.clamp(-24.0, 24.0);
                        }
                    }
                    "output_gain_db" => {
                        if let Ok(v) = val.parse::<f32>() {
                            cfg.output_gain_db = v.clamp(-24.0, 24.0);
                        }
                    }
                    "monitor_gain_db" => {
                        if let Ok(v) = val.parse::<f32>() {
                            cfg.monitor_gain_db = v.clamp(-36.0, 12.0);
                        }
                    }
                    "active_preset_name" => cfg.active_preset_name = parse_opt_string(val),
                    _ => {}
                },
                Section::Dsp => apply_dsp_kv(&mut cfg.dsp, key, val),
                Section::Hotkeys => match key {
                    "enabled" => {
                        if let Some(b) = parse_bool(val) {
                            cfg.hotkeys.enabled = b;
                        }
                    }
                    "toggle_bypass" => {
                        if let Some(s) = parse_string(val) {
                            cfg.hotkeys.toggle_bypass = s;
                        }
                    }
                    "toggle_listen" => {
                        if let Some(s) = parse_string(val) {
                            cfg.hotkeys.toggle_listen = s;
                        }
                    }
                    "next_preset" => {
                        if let Some(s) = parse_string(val) {
                            cfg.hotkeys.next_preset = s;
                        }
                    }
                    _ => {
                        for idx in 0..PRESET_SLOT_COUNT {
                            let n = idx + 1;
                            if key == format!("preset_slot_{n}")
                                && let Some(s) = parse_string(val)
                            {
                                cfg.hotkeys.preset_slots[idx] = s;
                            } else if key == format!("preset_target_{n}")
                                && let Some(s) = parse_string(val)
                            {
                                cfg.hotkeys.preset_slot_targets[idx] = s;
                            }
                        }
                    }
                },
                Section::CustomPreset => {
                    if let Some(curr) = cfg.custom_presets.last_mut() {
                        if key == "name" {
                            if let Some(s) = parse_string(val) {
                                curr.name = s;
                            }
                        } else {
                            apply_dsp_kv(&mut curr.dsp, key, val);
                        }
                    }
                }
                Section::None => {}
            }
        }

        cfg.custom_presets.retain(|p| !p.name.trim().is_empty());
        cfg
    }
}

fn write_opt_str(out: &mut String, key: &str, value: Option<&str>) {
    match value {
        Some(s) if !s.is_empty() => {
            let _ = writeln!(out, "{key} = {}", quote_toml(s));
        }
        _ => {
            let _ = writeln!(out, "{key} = \"\"");
        }
    }
}

fn write_dsp(out: &mut String, dsp: &DspSnapshot) {
    let _ = writeln!(out, "gate_enabled = {}", dsp.gate_enabled);
    let _ = writeln!(out, "gate_threshold_db = {:.3}", dsp.gate_threshold_db);
    let _ = writeln!(out, "gate_attack_ms = {:.3}", dsp.gate_attack_ms);
    let _ = writeln!(out, "gate_release_ms = {:.3}", dsp.gate_release_ms);
    let _ = writeln!(out, "pitch_enabled = {}", dsp.pitch_enabled);
    let _ = writeln!(out, "pitch_semitones = {:.3}", dsp.pitch_semitones);
    let _ = writeln!(out, "pitch_mix = {:.4}", dsp.pitch_mix);
    let _ = writeln!(out, "robot_enabled = {}", dsp.robot_enabled);
    let _ = writeln!(out, "robot_freq_hz = {:.3}", dsp.robot_freq_hz);
    let _ = writeln!(out, "robot_mix = {:.4}", dsp.robot_mix);
    let _ = writeln!(out, "radio_enabled = {}", dsp.radio_enabled);
    let _ = writeln!(out, "radio_low_hz = {:.3}", dsp.radio_low_hz);
    let _ = writeln!(out, "radio_high_hz = {:.3}", dsp.radio_high_hz);
    let _ = writeln!(out, "radio_drive = {:.3}", dsp.radio_drive);
    let _ = writeln!(out, "radio_mix = {:.4}", dsp.radio_mix);
    let _ = writeln!(out, "crush_enabled = {}", dsp.crush_enabled);
    let _ = writeln!(out, "crush_bits = {:.3}", dsp.crush_bits);
    let _ = writeln!(out, "crush_downsample = {:.3}", dsp.crush_downsample);
    let _ = writeln!(out, "crush_mix = {:.4}", dsp.crush_mix);
    let _ = writeln!(out, "reverb_enabled = {}", dsp.reverb_enabled);
    let _ = writeln!(out, "reverb_room_size = {:.4}", dsp.reverb_room_size);
    let _ = writeln!(out, "reverb_damping = {:.4}", dsp.reverb_damping);
    let _ = writeln!(out, "reverb_mix = {:.4}", dsp.reverb_mix);
}

fn apply_dsp_kv(dsp: &mut DspSnapshot, key: &str, val: &str) {
    match key {
        "gate_enabled" => {
            if let Some(b) = parse_bool(val) {
                dsp.gate_enabled = b;
            }
        }
        "gate_threshold_db" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.gate_threshold_db = v.clamp(-80.0, 0.0);
            }
        }
        "gate_attack_ms" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.gate_attack_ms = v.clamp(0.5, 50.0);
            }
        }
        "gate_release_ms" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.gate_release_ms = v.clamp(10.0, 500.0);
            }
        }
        "pitch_enabled" => {
            if let Some(b) = parse_bool(val) {
                dsp.pitch_enabled = b;
            }
        }
        "pitch_semitones" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.pitch_semitones = v.clamp(-12.0, 12.0);
            }
        }
        "pitch_mix" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.pitch_mix = v.clamp(0.0, 1.0);
            }
        }
        "robot_enabled" => {
            if let Some(b) = parse_bool(val) {
                dsp.robot_enabled = b;
            }
        }
        "robot_freq_hz" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.robot_freq_hz = v.clamp(20.0, 500.0);
            }
        }
        "robot_mix" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.robot_mix = v.clamp(0.0, 1.0);
            }
        }
        "radio_enabled" => {
            if let Some(b) = parse_bool(val) {
                dsp.radio_enabled = b;
            }
        }
        "radio_low_hz" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.radio_low_hz = v.clamp(100.0, 1000.0);
            }
        }
        "radio_high_hz" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.radio_high_hz = v.clamp(1500.0, 6000.0);
            }
        }
        "radio_drive" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.radio_drive = v.clamp(1.0, 15.0);
            }
        }
        "radio_mix" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.radio_mix = v.clamp(0.0, 1.0);
            }
        }
        "crush_enabled" => {
            if let Some(b) = parse_bool(val) {
                dsp.crush_enabled = b;
            }
        }
        "crush_bits" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.crush_bits = v.clamp(2.0, 16.0);
            }
        }
        "crush_downsample" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.crush_downsample = v.clamp(1.0, 32.0);
            }
        }
        "crush_mix" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.crush_mix = v.clamp(0.0, 1.0);
            }
        }
        "reverb_enabled" => {
            if let Some(b) = parse_bool(val) {
                dsp.reverb_enabled = b;
            }
        }
        "reverb_room_size" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.reverb_room_size = v.clamp(0.1, 0.95);
            }
        }
        "reverb_damping" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.reverb_damping = v.clamp(0.0, 0.9);
            }
        }
        "reverb_mix" => {
            if let Ok(v) = val.parse::<f32>() {
                dsp.reverb_mix = v.clamp(0.0, 1.0);
            }
        }
        _ => {}
    }
}

fn quote_toml(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_bool(val: &str) -> Option<bool> {
    match val {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_string(val: &str) -> Option<String> {
    let bytes = val.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return None;
    }
    let inner = &val[1..val.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

fn parse_opt_string(val: &str) -> Option<String> {
    parse_string(val).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_toml() {
        let dsp = DspSnapshot {
            pitch_enabled: true,
            pitch_semitones: -4.5,
            ..Default::default()
        };
        let mut hotkeys = HotkeyConfig {
            toggle_bypass: "Ctrl+Alt+B".to_string(),
            ..Default::default()
        };
        hotkeys.preset_slot_targets[0] = "My \"Custom\" Voice".to_string();
        let cfg = AppConfig {
            input_device: Some("bluez_input.25:11:21:B6:F0:0A".to_string()),
            output_device: Some("VoiceRust_Sink".to_string()),
            monitor_device: Some("alsa_output.speaker".to_string()),
            buffer_frames: 512,
            input_gain_db: 3.5,
            output_gain_db: -2.0,
            monitor_gain_db: -6.0,
            active_preset_name: Some("My \"Custom\" Voice".to_string()),
            dsp: dsp.clone(),
            custom_presets: vec![CustomPreset {
                name: "My \"Custom\" Voice".to_string(),
                dsp,
            }],
            hotkeys,
        };

        let toml = cfg.to_toml();
        let parsed = AppConfig::from_toml(&toml);
        assert_eq!(cfg, parsed);
    }
}
