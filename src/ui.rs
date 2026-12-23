use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::audio::{AudioDeviceInfo, AudioEngine, MonitorState, is_virtual_output_device};
use crate::config::{AppConfig, CustomPreset, HotkeyConfig, PRESET_SLOT_COUNT};
use crate::dsp::linear_to_db;
use crate::hotkeys::{
    HotkeyAction, HotkeyBinding, HotkeyKey, HotkeyManager, HotkeyRuntimeData, HotkeyStatus,
    apply_named_preset,
};
use crate::state::{Preset, SharedParams};

const BG_DARK: Color32 = Color32::from_rgb(15, 17, 23);
const BG_PANEL: Color32 = Color32::from_rgb(24, 28, 38);
const BG_CARD: Color32 = Color32::from_rgb(30, 35, 48);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 56, 74);
const ACCENT: Color32 = Color32::from_rgb(45, 212, 191);
const ACCENT_DIM: Color32 = Color32::from_rgb(20, 82, 78);
const WARN_AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const DANGER_RED: Color32 = Color32::from_rgb(239, 68, 68);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

const BUFFER_OPTIONS: &[u32] = &[128, 256, 512, 1024];

pub struct VoiceChangerApp {
    engine: AudioEngine,
    params: Arc<SharedParams>,

    input_devices: Vec<AudioDeviceInfo>,
    output_devices: Vec<AudioDeviceInfo>,
    selected_input: String,
    selected_output: Option<String>,
    selected_monitor: Option<String>,
    buffer_frames: u32,

    active_preset_name: Option<String>,
    custom_presets: Vec<CustomPreset>,
    new_preset_name: String,

    hotkey_config: HotkeyConfig,
    hotkeys: HotkeyManager,
    hotkeys_expanded: bool,
    capturing_hotkey: Option<HotkeyAction>,
    last_hotkey_summary: Option<String>,

    config_dirty: bool,
    last_edit_time: Instant,
    error_message: Option<String>,

    in_meter_smooth: f32,
    in_peak_hold: f32,
    out_meter_smooth: f32,
    out_peak_hold: f32,
}

impl VoiceChangerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_dark_theme(&cc.egui_ctx);

        let saved = AppConfig::load();

        let params = Arc::new(SharedParams::default());
        params.input_gain_db.store(saved.input_gain_db);
        params.output_gain_db.store(saved.output_gain_db);
        params.monitor_gain_db.store(saved.monitor_gain_db);
        params.apply_snapshot(&saved.dsp, false);

        let mut engine = AudioEngine::new();
        let _ = engine.ensure_virtual_mic();
        let (input_devices, output_devices) = engine.list_devices();

        let selected_input = saved
            .input_device
            .filter(|id| input_devices.iter().any(|d| d.id == *id))
            .or_else(|| input_devices.first().map(|d| d.id.clone()))
            .unwrap_or_default();

        let selected_output = saved
            .output_device
            .filter(|id| output_devices.iter().any(|d| d.id == *id))
            .or_else(|| pick_default_virtual_output(&output_devices));

        let selected_monitor = saved
            .monitor_device
            .filter(|id| output_devices.iter().any(|d| d.id == *id))
            .or_else(|| pick_default_monitor_output(&output_devices));

        let same_as_output =
            selected_monitor.is_some() && selected_monitor == selected_output;
        let can_toggle_listen = selected_monitor.is_some() && !same_as_output;

        let runtime_data = HotkeyRuntimeData {
            custom_presets: saved.custom_presets.clone(),
            slot_targets: saved.hotkeys.preset_slot_targets.clone(),
            active_preset_name: saved.active_preset_name.clone(),
            can_toggle_listen,
        };
        let hotkeys = HotkeyManager::new(Arc::clone(&params), &saved.hotkeys, runtime_data);

        Self {
            engine,
            params,
            input_devices,
            output_devices,
            selected_input,
            selected_output,
            selected_monitor,
            buffer_frames: saved.buffer_frames,
            active_preset_name: saved.active_preset_name,
            custom_presets: saved.custom_presets,
            new_preset_name: String::new(),
            hotkey_config: saved.hotkeys,
            hotkeys,
            hotkeys_expanded: false,
            capturing_hotkey: None,
            last_hotkey_summary: None,
            config_dirty: false,
            last_edit_time: Instant::now(),
            error_message: None,
            in_meter_smooth: 0.0,
            in_peak_hold: 0.0,
            out_meter_smooth: 0.0,
            out_peak_hold: 0.0,
        }
    }

    fn build_config_snapshot(&self) -> AppConfig {
        AppConfig {
            input_device: (!self.selected_input.is_empty()).then(|| self.selected_input.clone()),
            output_device: self.selected_output.clone(),
            monitor_device: self.selected_monitor.clone(),
            buffer_frames: self.buffer_frames,
            input_gain_db: self.params.input_gain_db.load(),
            output_gain_db: self.params.output_gain_db.load(),
            monitor_gain_db: self.params.monitor_gain_db.load(),
            active_preset_name: self.active_preset_name.clone(),
            dsp: self.params.snapshot(),
            custom_presets: self.custom_presets.clone(),
            hotkeys: self.hotkey_config.clone(),
        }
    }

    fn mark_config_dirty(&mut self) {
        self.config_dirty = true;
        self.last_edit_time = Instant::now();
    }

    fn save_config_now(&mut self) {
        let cfg = self.build_config_snapshot();
        if let Err(err) = cfg.save() {
            self.error_message = Some(err);
        }
        self.config_dirty = false;
    }

    fn maybe_flush_config(&mut self) {
        if self.config_dirty && self.last_edit_time.elapsed() >= Duration::from_millis(500) {
            self.save_config_now();
        }
    }

    fn sync_hotkey_runtime(&self) {
        let same_as_output =
            self.selected_monitor.is_some() && self.selected_monitor == self.selected_output;
        let monitor_failed =
            self.engine.stream_info().map(|i| i.monitor) == Some(MonitorState::Failed);
        let can_toggle_listen =
            self.selected_monitor.is_some() && !same_as_output && !monitor_failed;

        self.hotkeys.sync_runtime(HotkeyRuntimeData {
            custom_presets: self.custom_presets.clone(),
            slot_targets: self.hotkey_config.preset_slot_targets.clone(),
            active_preset_name: self.active_preset_name.clone(),
            can_toggle_listen,
        });
    }

    fn all_preset_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Preset::ALL
            .iter()
            .map(|p| p.label().to_string())
            .collect();
        for cp in &self.custom_presets {
            names.push(cp.name.clone());
        }
        names
    }

    fn save_current_as_custom_preset(&mut self) {
        let trimmed = self.new_preset_name.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if Preset::from_label(&trimmed).is_some() {
            self.error_message = Some(format!(
                "'{trimmed}' is a built-in preset name. Choose a different name."
            ));
            return;
        }
        let snap = self.params.snapshot();
        if let Some(existing) = self.custom_presets.iter_mut().find(|p| p.name == trimmed) {
            existing.dsp = snap;
        } else {
            self.custom_presets.push(CustomPreset {
                name: trimmed.clone(),
                dsp: snap,
            });
        }
        self.active_preset_name = Some(trimmed);
        self.new_preset_name.clear();
        self.sync_hotkey_runtime();
        self.save_config_now();
    }

    fn delete_custom_preset(&mut self, name: &str) {
        self.custom_presets.retain(|p| p.name != name);
        if self.active_preset_name.as_deref() == Some(name) {
            self.active_preset_name = None;
        }
        for target in &mut self.hotkey_config.preset_slot_targets {
            if target == name {
                *target = Preset::Clean.label().to_string();
            }
        }
        self.sync_hotkey_runtime();
        self.save_config_now();
    }

    fn set_hotkey_binding(&mut self, action: HotkeyAction, value: String) {
        match action {
            HotkeyAction::ToggleBypass => self.hotkey_config.toggle_bypass = value,
            HotkeyAction::ToggleListen => self.hotkey_config.toggle_listen = value,
            HotkeyAction::NextPreset => self.hotkey_config.next_preset = value,
            HotkeyAction::PresetSlot(idx) => {
                if let Some(slot) = self.hotkey_config.preset_slots.get_mut(idx) {
                    *slot = value;
                }
            }
        }
        self.hotkeys.reload(&self.hotkey_config);
        self.sync_hotkey_runtime();
        self.save_config_now();
    }

    fn get_hotkey_binding(&self, action: HotkeyAction) -> &str {
        match action {
            HotkeyAction::ToggleBypass => &self.hotkey_config.toggle_bypass,
            HotkeyAction::ToggleListen => &self.hotkey_config.toggle_listen,
            HotkeyAction::NextPreset => &self.hotkey_config.next_preset,
            HotkeyAction::PresetSlot(idx) => self
                .hotkey_config
                .preset_slots
                .get(idx)
                .map(String::as_str)
                .unwrap_or(""),
        }
    }

    fn poll_hotkey_capture(&mut self, ctx: &egui::Context) {
        let Some(action) = self.capturing_hotkey else {
            return;
        };
        let mut captured: Option<Option<String>> = None;
        ctx.input(|input| {
            if input.key_pressed(egui::Key::Escape) {
                captured = Some(None);
                return;
            }
            if input.key_pressed(egui::Key::Backspace) || input.key_pressed(egui::Key::Delete) {
                captured = Some(Some(String::new()));
                return;
            }
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                    && let Some(hk) = HotkeyKey::from_egui_key(*key)
                {
                    let binding = HotkeyBinding {
                        ctrl: modifiers.ctrl,
                        alt: modifiers.alt,
                        shift: modifiers.shift,
                        super_key: modifiers.mac_cmd,
                        key: hk,
                    };
                    captured = Some(Some(binding.format_label()));
                    break;
                }
            }
        });
        if let Some(result) = captured {
            self.capturing_hotkey = None;
            if let Some(binding_str) = result {
                self.set_hotkey_binding(action, binding_str);
            }
        }
    }

    fn process_hotkey_events(&mut self, ctx: &egui::Context) {
        let mut events = self.hotkeys.poll_events();
        if self.capturing_hotkey.is_none() {
            events.extend(self.hotkeys.handle_in_app_keys(ctx));
        }
        for ev in events {
            if ev.preset_changed {
                self.active_preset_name = ev.active_preset_name;
                self.mark_config_dirty();
            }
            self.last_hotkey_summary = Some(ev.summary);
        }
    }

    fn refresh_devices(&mut self) {
        let _ = self.engine.ensure_virtual_mic();
        let (inputs, outputs) = self.engine.list_devices();
        self.input_devices = inputs;
        self.output_devices = outputs;

        if !self.input_devices.iter().any(|d| d.id == self.selected_input) {
            self.selected_input = self
                .input_devices
                .first()
                .map(|d| d.id.clone())
                .unwrap_or_default();
        }
        match &self.selected_output {
            Some(out_id) if !self.output_devices.iter().any(|d| d.id == *out_id) => {
                self.selected_output = pick_default_virtual_output(&self.output_devices);
            }
            None => {
                if let Some(virt) = pick_default_virtual_output(&self.output_devices) {
                    self.selected_output = Some(virt);
                }
            }
            _ => {}
        }
        if let Some(ref mon_id) = self.selected_monitor
            && !self.output_devices.iter().any(|d| d.id == *mon_id)
        {
            self.selected_monitor = pick_default_monitor_output(&self.output_devices);
        }
        self.sync_hotkey_runtime();
    }

    fn toggle_engine(&mut self) {
        if self.engine.is_running() {
            self.engine.stop(&self.params);
            self.error_message = None;
        } else {
            if self.selected_input.is_empty() {
                self.error_message = Some("Select an input microphone first.".to_string());
                return;
            }
            if self.selected_output.is_none() && self.selected_monitor.is_none() {
                self.error_message = Some(
                    "Select an Output Device or a Monitor Output Device first.".to_string(),
                );
                return;
            }
            match self.engine.start(
                &self.selected_input,
                self.selected_output.as_deref(),
                self.selected_monitor.as_deref(),
                self.buffer_frames,
                Arc::clone(&self.params),
            ) {
                Ok(info) => self.error_message = info.monitor_warning,
                Err(err) => self.error_message = Some(err),
            }
        }
        self.sync_hotkey_runtime();
    }

    fn update_meters(&mut self) {
        let in_rms = self.params.input_rms.load();
        let in_peak = self.params.input_peak.load();
        let out_rms = self.params.output_rms.load();
        let out_peak = self.params.output_peak.load();

        self.in_meter_smooth = smooth_level(self.in_meter_smooth, in_rms);
        self.in_peak_hold = peak_decay(self.in_peak_hold, in_peak);
        self.out_meter_smooth = smooth_level(self.out_meter_smooth, out_rms);
        self.out_peak_hold = peak_decay(self.out_peak_hold, out_peak);

        if self.engine.is_running() && self.params.stream_error.swap(false, Ordering::Relaxed) {
            self.error_message =
                Some("Audio stream reported a device error. Check your connections.".to_string());
        }
        if self.engine.is_running()
            && self
                .params
                .monitor_stream_error
                .swap(false, Ordering::Relaxed)
        {
            self.error_message = Some(
                "Monitor output stream reported a device error. Check your headphones/speaker."
                    .to_string(),
            );
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("VOICERUST")
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(8.0);
                            let (status_text, status_color) = if self.engine.is_running() {
                                ("LIVE", ACCENT)
                            } else {
                                ("IDLE", TEXT_MUTED)
                            };
                            status_pill(ui, status_text, status_color);

                            if let Some(info) = self.engine.stream_info() {
                                ui.add_space(6.0);
                                let rate_text = if info.resampled {
                                    format!(
                                        "{} Hz -> {} Hz (resampled)",
                                        info.input_rate, info.output_rate
                                    )
                                } else {
                                    format!("{} Hz", info.output_rate)
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{rate_text}  |  {} buf  |  {}ch -> {}ch",
                                        info.buffer_frames,
                                        info.input_channels,
                                        info.output_channels
                                    ))
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                                );

                                let over = self.params.overruns.load(Ordering::Relaxed);
                                let under = self.params.underruns.load(Ordering::Relaxed);
                                if over > 0 || under > 0 {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!("XRun: {over}o / {under}u"))
                                            .size(11.0)
                                            .color(WARN_AMBER),
                                    );
                                }
                            }
                        });
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let running = self.engine.is_running();
                        let (btn_label, btn_fill, btn_text) = if running {
                            ("Stop Engine", DANGER_RED, Color32::WHITE)
                        } else {
                            ("Start Engine", ACCENT, Color32::from_rgb(10, 18, 22))
                        };

                        let start_btn = egui::Button::new(
                            RichText::new(btn_label).strong().size(14.0).color(btn_text),
                        )
                        .fill(btn_fill)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(124.0, 34.0));

                        if ui.add(start_btn).clicked() {
                            self.toggle_engine();
                        }

                        ui.add_space(8.0);

                        let bypassed = self.params.bypass.load(Ordering::Relaxed);
                        let (bp_fill, bp_stroke, bp_text) = if bypassed {
                            (
                                WARN_AMBER.linear_multiply(0.25),
                                Stroke::new(1.5_f32, WARN_AMBER),
                                WARN_AMBER,
                            )
                        } else {
                            (BG_CARD, Stroke::new(1.0_f32, BORDER_SUBTLE), Color32::LIGHT_GRAY)
                        };

                        let bypass_btn = egui::Button::new(
                            RichText::new(if bypassed {
                                "Bypass: ON"
                            } else {
                                "Master Bypass"
                            })
                            .strong()
                            .size(13.0)
                            .color(bp_text),
                        )
                        .fill(bp_fill)
                        .stroke(bp_stroke)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(124.0, 34.0));

                        if ui.add(bypass_btn).clicked() {
                            self.params.bypass.store(!bypassed, Ordering::Relaxed);
                        }
                    });
                });
            });
    }

    fn render_error_banner(&mut self, ui: &mut egui::Ui) {
        let mut dismiss = false;
        if let Some(err) = &self.error_message {
            Frame::new()
                .fill(Color32::from_rgb(65, 22, 26))
                .stroke(Stroke::new(1.0_f32, DANGER_RED))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Error:").strong().color(DANGER_RED));
                        ui.label(RichText::new(err).color(Color32::from_rgb(254, 202, 202)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                dismiss = true;
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
        if dismiss {
            self.error_message = None;
        }
    }

    fn render_routing_and_master(&mut self, ui: &mut egui::Ui) {
        let mut routing_changed = false;
        let mut gain_changed = false;

        section_card(ui, "Audio Routing & Master Controls", |ui| {
            let running = self.engine.is_running();

            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Input Device (Microphone)").color(TEXT_MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(!running, egui::Button::new("Refresh").small())
                                .clicked()
                            {
                                self.refresh_devices();
                            }
                        });
                    });
                    let input_selected_label =
                        device_display_label(&self.input_devices, &self.selected_input);
                    ui.add_enabled_ui(!running, |ui| {
                        egui::ComboBox::from_id_salt("input_device_combo")
                            .width(ui.available_width())
                            .selected_text(truncate_label(&input_selected_label, 42))
                            .show_ui(ui, |ui| {
                                for dev in &self.input_devices {
                                    let label = format_device_label(dev);
                                    if ui
                                        .selectable_value(
                                            &mut self.selected_input,
                                            dev.id.clone(),
                                            label,
                                        )
                                        .changed()
                                    {
                                        routing_changed = true;
                                    }
                                }
                            });
                    });

                    ui.add_space(10.0);
                    level_meter(ui, "INPUT", self.in_meter_smooth, self.in_peak_hold);
                    ui.add_space(6.0);
                    gain_changed |= atomic_slider(
                        ui,
                        "Input Gain",
                        &self.params.input_gain_db,
                        -24.0..=24.0,
                        " dB",
                        1,
                    );
                });

                cols[1].vertical(|ui| {
                    let selected_output_dev = self
                        .selected_output
                        .as_deref()
                        .and_then(|id| self.output_devices.iter().find(|d| d.id == id));
                    let virtual_output_selected =
                        selected_output_dev.is_some_and(is_virtual_output_device);
                    let physical_output_selected =
                        selected_output_dev.is_some_and(|dev| !is_virtual_output_device(dev));

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Output Device (Virtual Cable / Sink)").color(TEXT_MUTED),
                        );
                        let (route_badge, route_color) = if virtual_output_selected {
                            ("VIRTUAL MIC", ACCENT)
                        } else if physical_output_selected {
                            ("PHYSICAL", WARN_AMBER)
                        } else {
                            ("LOCAL TEST", TEXT_MUTED)
                        };
                        status_pill(ui, route_badge, route_color);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!running, |ui| {
                                egui::ComboBox::from_id_salt("buffer_size_combo")
                                    .width(120.0)
                                    .selected_text(format!("{} frames", self.buffer_frames))
                                    .show_ui(ui, |ui| {
                                        for &frames in BUFFER_OPTIONS {
                                            let ms = (frames as f32 / 48.0).round() as u32;
                                            if ui
                                                .selectable_value(
                                                    &mut self.buffer_frames,
                                                    frames,
                                                    format!("{frames} frames (~{ms} ms)"),
                                                )
                                                .changed()
                                            {
                                                routing_changed = true;
                                            }
                                        }
                                    });
                            });
                        });
                    });

                    let output_selected_label = match &self.selected_output {
                        Some(id) => truncate_label(
                            &device_display_label(&self.output_devices, id),
                            42,
                        ),
                        None => "None (Local Test Only)".to_string(),
                    };
                    ui.add_enabled_ui(!running, |ui| {
                        egui::ComboBox::from_id_salt("output_device_combo")
                            .width(ui.available_width())
                            .selected_text(output_selected_label)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_value(
                                        &mut self.selected_output,
                                        None,
                                        "None (Local Test Only)",
                                    )
                                    .changed()
                                {
                                    routing_changed = true;
                                }
                                for dev in &self.output_devices {
                                    let label = format_output_device_label(dev);
                                    if ui
                                        .selectable_value(
                                            &mut self.selected_output,
                                            Some(dev.id.clone()),
                                            label,
                                        )
                                        .changed()
                                    {
                                        routing_changed = true;
                                    }
                                }
                            });
                    });

                    if virtual_output_selected {
                        ui.add_space(4.0);
                        let hint = if self.selected_output.as_deref() == Some("VoiceRust_Sink") {
                            "Discord / OBS: select 'VoiceRust_Virtual_Mic' as Microphone."
                        } else {
                            "Virtual mic routing ready — select matching virtual mic in Discord / OBS."
                        };
                        ui.label(RichText::new(hint).size(11.0).color(ACCENT));
                    } else if self.selected_output.is_none() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Local test mode — toggle Listen Myself below to preview voice.",
                            )
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    } else if physical_output_selected {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Warning: Physical output selected — use headphones or a Virtual Mic to avoid feedback.",
                            )
                            .size(11.0)
                            .color(WARN_AMBER),
                        );
                    }

                    ui.add_space(10.0);
                    level_meter(ui, "OUTPUT", self.out_meter_smooth, self.out_peak_hold);
                    ui.add_space(6.0);
                    gain_changed |= atomic_slider(
                        ui,
                        "Output Volume",
                        &self.params.output_gain_db,
                        -24.0..=24.0,
                        " dB",
                        1,
                    );
                });
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            let same_as_output = self.selected_monitor.is_some()
                && self.selected_monitor == self.selected_output;
            let live_monitor_state = self.engine.stream_info().map(|i| i.monitor);
            let monitor_failed = live_monitor_state == Some(MonitorState::Failed);
            let can_listen =
                self.selected_monitor.is_some() && !same_as_output && !monitor_failed;

            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Monitor Output Device (Listen Myself)")
                                .color(TEXT_MUTED),
                        );
                        if let Some(state) = live_monitor_state {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (badge, color) = match state {
                                    MonitorState::Active {
                                        rate,
                                        channels,
                                        resampled,
                                    } => {
                                        let suffix = if resampled { " resamp" } else { "" };
                                        (format!("{rate} Hz {channels}ch{suffix}"), ACCENT)
                                    }
                                    MonitorState::SameAsOutput => {
                                        ("Same as Output".to_string(), WARN_AMBER)
                                    }
                                    MonitorState::Disabled => ("Off".to_string(), TEXT_MUTED),
                                    MonitorState::Failed => ("Failed".to_string(), DANGER_RED),
                                };
                                ui.label(RichText::new(badge).size(11.0).color(color));
                            });
                        }
                    });

                    let mon_selected_text = match &self.selected_monitor {
                        Some(id) => truncate_label(
                            &device_display_label(&self.output_devices, id),
                            42,
                        ),
                        None => "None (Disabled)".to_string(),
                    };

                    ui.add_enabled_ui(!running, |ui| {
                        egui::ComboBox::from_id_salt("monitor_device_combo")
                            .width(ui.available_width())
                            .selected_text(mon_selected_text)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_value(
                                        &mut self.selected_monitor,
                                        None,
                                        "None (Disabled)",
                                    )
                                    .changed()
                                {
                                    routing_changed = true;
                                }
                                for dev in &self.output_devices {
                                    let label = format_device_label(dev);
                                    if ui
                                        .selectable_value(
                                            &mut self.selected_monitor,
                                            Some(dev.id.clone()),
                                            label,
                                        )
                                        .changed()
                                    {
                                        routing_changed = true;
                                    }
                                }
                            });
                    });
                });

                cols[1].vertical(|ui| {
                    let listen_on = self.params.monitor_enabled.load(Ordering::Relaxed);
                    let active_visual = listen_on && can_listen;

                    ui.horizontal(|ui| {
                        let (btn_fill, btn_stroke, btn_text) = if active_visual {
                            (
                                ACCENT_DIM,
                                Stroke::new(1.5_f32, ACCENT),
                                Color32::WHITE,
                            )
                        } else {
                            (
                                BG_CARD,
                                Stroke::new(1.0_f32, BORDER_SUBTLE),
                                Color32::LIGHT_GRAY,
                            )
                        };

                        let listen_btn = egui::Button::new(
                            RichText::new(if active_visual {
                                "Listen Myself: ON"
                            } else {
                                "Listen Myself: OFF"
                            })
                            .strong()
                            .size(12.5)
                            .color(btn_text),
                        )
                        .fill(btn_fill)
                        .stroke(btn_stroke)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(142.0, 26.0));

                        if ui.add_enabled(can_listen, listen_btn).clicked() {
                            self.params
                                .monitor_enabled
                                .store(!listen_on, Ordering::Relaxed);
                        }

                        ui.add_space(6.0);

                        let (hint, hint_color) = if self.selected_monitor.is_none() {
                            ("Select a monitor device to preview voice", TEXT_MUTED)
                        } else if same_as_output {
                            ("Matches Output Device (already audible)", WARN_AMBER)
                        } else if monitor_failed {
                            ("Monitor stream unavailable", DANGER_RED)
                        } else if listen_on {
                            ("Hearing modified voice live", ACCENT)
                        } else {
                            ("Preview modified voice in headphones", TEXT_MUTED)
                        };
                        ui.label(RichText::new(hint).size(11.5).color(hint_color));
                    });

                    ui.add_space(6.0);

                    ui.add_enabled_ui(can_listen, |ui| {
                        gain_changed |= atomic_slider(
                            ui,
                            "Monitor Vol",
                            &self.params.monitor_gain_db,
                            -36.0..=12.0,
                            " dB",
                            1,
                        );
                    });
                });
            });
        });

        if routing_changed {
            self.sync_hotkey_runtime();
            self.mark_config_dirty();
        } else if gain_changed {
            self.mark_config_dirty();
        }
    }

    fn render_presets(&mut self, ui: &mut egui::Ui) {
        let mut preset_to_apply: Option<String> = None;
        let mut preset_to_delete: Option<String> = None;
        let mut trigger_save = false;

        section_card(ui, "Voice Presets", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for &preset in Preset::ALL {
                    let selected = self.active_preset_name.as_deref() == Some(preset.label());
                    let (fill, stroke, text_color) = if selected {
                        (ACCENT_DIM, Stroke::new(1.5_f32, ACCENT), Color32::WHITE)
                    } else {
                        (BG_CARD, Stroke::new(1.0_f32, BORDER_SUBTLE), Color32::LIGHT_GRAY)
                    };

                    let btn = egui::Button::new(
                        RichText::new(preset.label())
                            .size(13.0)
                            .strong()
                            .color(text_color),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(8))
                    .min_size(Vec2::new(108.0, 32.0));

                    if ui.add(btn).clicked() {
                        preset_to_apply = Some(preset.label().to_string());
                    }
                }
            });

            if !self.custom_presets.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    ui.label(RichText::new("Custom:").size(12.0).color(TEXT_MUTED));
                    for cp in &self.custom_presets {
                        let selected = self.active_preset_name.as_deref() == Some(cp.name.as_str());
                        let (fill, stroke, text_color) = if selected {
                            (ACCENT_DIM, Stroke::new(1.5_f32, ACCENT), Color32::WHITE)
                        } else {
                            (BG_CARD, Stroke::new(1.0_f32, BORDER_SUBTLE), Color32::LIGHT_GRAY)
                        };

                        Frame::new()
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let select_btn = egui::Button::new(
                                        RichText::new(&cp.name)
                                            .size(12.5)
                                            .strong()
                                            .color(text_color),
                                    )
                                    .frame(false);
                                    if ui.add(select_btn).clicked() {
                                        preset_to_apply = Some(cp.name.clone());
                                    }

                                    let del_btn = egui::Button::new(
                                        RichText::new("x").size(11.0).color(TEXT_MUTED),
                                    )
                                    .frame(false);
                                    if ui
                                        .add(del_btn)
                                        .on_hover_text("Delete custom preset")
                                        .clicked()
                                    {
                                        preset_to_delete = Some(cp.name.clone());
                                    }
                                });
                            });
                    }
                });
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let input_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.new_preset_name)
                        .desired_width(220.0)
                        .hint_text("Custom preset name..."),
                );
                let enter_pressed =
                    input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let can_save = !self.new_preset_name.trim().is_empty();
                let save_btn = egui::Button::new(
                    RichText::new("Save Current")
                        .size(12.5)
                        .strong()
                        .color(if can_save { Color32::WHITE } else { TEXT_MUTED }),
                )
                .fill(if can_save { ACCENT_DIM } else { BG_CARD })
                .stroke(Stroke::new(
                    1.0_f32,
                    if can_save { ACCENT } else { BORDER_SUBTLE },
                ))
                .corner_radius(CornerRadius::same(6));

                if ui.add_enabled(can_save, save_btn).clicked() || (can_save && enter_pressed) {
                    trigger_save = true;
                }
            });
        });

        if let Some(name) = preset_to_apply
            && apply_named_preset(&name, &self.params, &self.custom_presets).is_some()
        {
            self.active_preset_name = Some(name);
            self.sync_hotkey_runtime();
            self.mark_config_dirty();
        }
        if let Some(name) = preset_to_delete {
            self.delete_custom_preset(&name);
        }
        if trigger_save {
            self.save_current_as_custom_preset();
        }
    }

    fn render_hotkeys(&mut self, ui: &mut egui::Ui) {
        let status = self.hotkeys.status();
        let (status_color, status_detail) = match &status {
            HotkeyStatus::Disabled => (TEXT_MUTED, None),
            HotkeyStatus::Starting => (WARN_AMBER, None),
            HotkeyStatus::WaylandPortal => (
                ACCENT,
                Some(
                    "Wayland GlobalShortcuts portal active. On Hyprland you can also bind global, voicerust:toggle_bypass etc."
                        .to_string(),
                ),
            ),
            HotkeyStatus::X11Global | HotkeyStatus::WindowsGlobal => (ACCENT, None),
            HotkeyStatus::InAppOnly(reason) => (WARN_AMBER, Some(reason.clone())),
        };

        let mut reload_needed = false;
        let mut reset_defaults = false;
        let mut clear_action: Option<HotkeyAction> = None;
        let mut targets_changed = false;

        Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let arrow = if self.hotkeys_expanded { "v" } else { ">" };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{arrow}  Global Hotkeys"))
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        self.hotkeys_expanded = !self.hotkeys_expanded;
                        if !self.hotkeys_expanded {
                            self.capturing_hotkey = None;
                        }
                    }

                    ui.add_space(6.0);
                    status_pill(ui, status.short_label(), status_color);

                    if let Some(ref last) = self.last_hotkey_summary {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("Last: {last}"))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut enabled = self.hotkey_config.enabled;
                        if ui.checkbox(&mut enabled, "Enable").changed() {
                            self.hotkey_config.enabled = enabled;
                            reload_needed = true;
                        }
                    });
                });

                if self.hotkeys_expanded {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    if let Some(detail) = status_detail {
                        ui.label(RichText::new(detail).size(11.5).color(TEXT_MUTED));
                        ui.add_space(8.0);
                    }

                    let all_presets = self.all_preset_names();

                    ui.add_enabled_ui(self.hotkey_config.enabled, |ui| {
                        ui.columns(2, |cols| {
                            cols[0].vertical(|ui| {
                                let core_actions = [
                                    ("Master Bypass", HotkeyAction::ToggleBypass),
                                    ("Listen Myself", HotkeyAction::ToggleListen),
                                    ("Next Preset", HotkeyAction::NextPreset),
                                ];
                                for (label, action) in core_actions {
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [104.0, 24.0],
                                            egui::Label::new(
                                                RichText::new(label)
                                                    .size(12.5)
                                                    .color(TEXT_MUTED),
                                            ),
                                        );
                                        let is_capturing = self.capturing_hotkey == Some(action);
                                        let current = self.get_hotkey_binding(action).to_string();
                                        let btn_text = if is_capturing {
                                            "Press keys... (Esc)".to_string()
                                        } else if current.is_empty() {
                                            "Unbound".to_string()
                                        } else {
                                            current.to_string()
                                        };
                                        let bind_btn = egui::Button::new(
                                            RichText::new(btn_text).size(12.0).color(
                                                if is_capturing {
                                                    ACCENT
                                                } else if current.is_empty() {
                                                    TEXT_MUTED
                                                } else {
                                                    Color32::WHITE
                                                },
                                            ),
                                        )
                                        .fill(if is_capturing { ACCENT_DIM } else { BG_CARD })
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if is_capturing { ACCENT } else { BORDER_SUBTLE },
                                        ))
                                        .min_size(Vec2::new(136.0, 24.0));

                                        if ui.add(bind_btn).clicked() {
                                            self.capturing_hotkey = if is_capturing {
                                                None
                                            } else {
                                                Some(action)
                                            };
                                        }
                                        if !current.is_empty() && ui.small_button("x").clicked() {
                                            clear_action = Some(action);
                                        }
                                    });
                                    ui.add_space(4.0);
                                }
                            });

                            cols[1].vertical(|ui| {
                                for slot in 0..PRESET_SLOT_COUNT {
                                    let action = HotkeyAction::PresetSlot(slot);
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [54.0, 24.0],
                                            egui::Label::new(
                                                RichText::new(format!("Slot {}", slot + 1))
                                                    .size(12.5)
                                                    .color(TEXT_MUTED),
                                            ),
                                        );
                                        let is_capturing = self.capturing_hotkey == Some(action);
                                        let current = self.get_hotkey_binding(action).to_string();
                                        let btn_text = if is_capturing {
                                            "Press keys...".to_string()
                                        } else if current.is_empty() {
                                            "Unbound".to_string()
                                        } else {
                                            current.to_string()
                                        };
                                        let bind_btn = egui::Button::new(
                                            RichText::new(btn_text).size(12.0).color(
                                                if is_capturing {
                                                    ACCENT
                                                } else if current.is_empty() {
                                                    TEXT_MUTED
                                                } else {
                                                    Color32::WHITE
                                                },
                                            ),
                                        )
                                        .fill(if is_capturing { ACCENT_DIM } else { BG_CARD })
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if is_capturing { ACCENT } else { BORDER_SUBTLE },
                                        ))
                                        .min_size(Vec2::new(112.0, 24.0));

                                        if ui.add(bind_btn).clicked() {
                                            self.capturing_hotkey = if is_capturing {
                                                None
                                            } else {
                                                Some(action)
                                            };
                                        }
                                        if !current.is_empty() && ui.small_button("x").clicked() {
                                            clear_action = Some(action);
                                        }

                                        let target = &mut self.hotkey_config.preset_slot_targets[slot];
                                        egui::ComboBox::from_id_salt(format!("hotkey_slot_target_{slot}"))
                                            .width(126.0)
                                            .selected_text(truncate_label(target, 16))
                                            .show_ui(ui, |ui| {
                                                for name in &all_presets {
                                                    if ui
                                                        .selectable_value(target, name.clone(), name)
                                                        .changed()
                                                    {
                                                        targets_changed = true;
                                                    }
                                                }
                                            });
                                    });
                                    ui.add_space(4.0);
                                }
                            });
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Re-register Hotkeys").clicked() {
                                reload_needed = true;
                            }
                            if ui.button("Reset Defaults").clicked() {
                                reset_defaults = true;
                            }
                        });
                    });
                }
            });

        if let Some(action) = clear_action {
            self.set_hotkey_binding(action, String::new());
        }
        if targets_changed {
            self.sync_hotkey_runtime();
            self.save_config_now();
        }
        if reset_defaults {
            self.capturing_hotkey = None;
            let keep_enabled = self.hotkey_config.enabled;
            self.hotkey_config = HotkeyConfig::default();
            self.hotkey_config.enabled = keep_enabled;
            reload_needed = true;
        }
        if reload_needed {
            self.hotkeys.reload(&self.hotkey_config);
            self.sync_hotkey_runtime();
            self.save_config_now();
        }
    }

    fn render_effect_rack(&mut self, ui: &mut egui::Ui) {
        let mut modified = false;

        ui.label(
            RichText::new("DSP Effect Rack")
                .size(14.0)
                .strong()
                .color(Color32::WHITE),
        );
        ui.add_space(6.0);

        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                modified |= effect_card(
                    ui,
                    "Noise Gate",
                    &self.params.gate_enabled,
                    |ui| {
                        let mut changed = false;
                        changed |= atomic_slider(
                            ui,
                            "Threshold",
                            &self.params.gate_threshold_db,
                            -80.0..=0.0,
                            " dB",
                            1,
                        );
                        changed |= atomic_slider(
                            ui,
                            "Attack",
                            &self.params.gate_attack_ms,
                            0.5..=50.0,
                            " ms",
                            1,
                        );
                        changed |= atomic_slider(
                            ui,
                            "Release",
                            &self.params.gate_release_ms,
                            10.0..=500.0,
                            " ms",
                            0,
                        );
                        changed
                    },
                );

                ui.add_space(10.0);

                modified |= effect_card(
                    ui,
                    "Robot / Ring Modulator",
                    &self.params.robot_enabled,
                    |ui| {
                        let mut changed = false;
                        changed |= atomic_slider(
                            ui,
                            "Carrier Freq",
                            &self.params.robot_freq_hz,
                            20.0..=500.0,
                            " Hz",
                            0,
                        );
                        changed |= percent_slider(ui, "Wet / Dry", &self.params.robot_mix);
                        changed
                    },
                );

                ui.add_space(10.0);

                modified |= effect_card(
                    ui,
                    "Bitcrusher",
                    &self.params.crush_enabled,
                    |ui| {
                        let mut changed = false;
                        changed |= atomic_slider(
                            ui,
                            "Bit Depth",
                            &self.params.crush_bits,
                            2.0..=16.0,
                            " bit",
                            1,
                        );
                        changed |= atomic_slider(
                            ui,
                            "Decimation",
                            &self.params.crush_downsample,
                            1.0..=32.0,
                            "x",
                            1,
                        );
                        changed |= percent_slider(ui, "Wet / Dry", &self.params.crush_mix);
                        changed
                    },
                );
            });

            cols[1].vertical(|ui| {
                modified |= effect_card(
                    ui,
                    "Pitch Shifter",
                    &self.params.pitch_enabled,
                    |ui| {
                        let mut changed = false;
                        changed |= atomic_slider(
                            ui,
                            "Semitones",
                            &self.params.pitch_semitones,
                            -12.0..=12.0,
                            " st",
                            1,
                        );
                        changed |= percent_slider(ui, "Wet / Dry", &self.params.pitch_mix);
                        changed
                    },
                );

                ui.add_space(10.0);

                modified |= effect_card(
                    ui,
                    "Radio / Walkie-Talkie",
                    &self.params.radio_enabled,
                    |ui| {
                        let mut changed = false;
                        changed |= atomic_slider(
                            ui,
                            "Low Cut",
                            &self.params.radio_low_hz,
                            100.0..=1000.0,
                            " Hz",
                            0,
                        );
                        changed |= atomic_slider(
                            ui,
                            "High Cut",
                            &self.params.radio_high_hz,
                            1500.0..=6000.0,
                            " Hz",
                            0,
                        );
                        changed |= atomic_slider(
                            ui,
                            "Drive",
                            &self.params.radio_drive,
                            1.0..=15.0,
                            "x",
                            1,
                        );
                        changed |= percent_slider(ui, "Wet / Dry", &self.params.radio_mix);
                        changed
                    },
                );

                ui.add_space(10.0);

                modified |= effect_card(
                    ui,
                    "Reverb / Echo",
                    &self.params.reverb_enabled,
                    |ui| {
                        let mut changed = false;
                        changed |= percent_slider(ui, "Room Size", &self.params.reverb_room_size);
                        changed |= percent_slider(ui, "Damping", &self.params.reverb_damping);
                        changed |= percent_slider(ui, "Wet / Dry", &self.params.reverb_mix);
                        changed
                    },
                );
            });
        });

        if modified {
            self.active_preset_name = None;
            self.sync_hotkey_runtime();
            self.mark_config_dirty();
        }
    }
}

impl eframe::App for VoiceChangerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_hotkey_capture(ctx);
        self.process_hotkey_events(ctx);
        self.update_meters();
        self.maybe_flush_config();

        egui::TopBottomPanel::top("header_panel")
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                self.render_header(ui);
            });

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG_DARK)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.render_error_banner(ui);
                    self.render_routing_and_master(ui);
                    ui.add_space(12.0);
                    self.render_presets(ui);
                    ui.add_space(12.0);
                    self.render_hotkeys(ui);
                    ui.add_space(14.0);
                    self.render_effect_rack(ui);
                });
            });

        let (focused, minimized) = ctx.input(|i| {
            (
                i.focused,
                i.viewport().minimized.unwrap_or(false),
            )
        });
        if focused && !minimized {
            if self.engine.is_running() {
                ctx.request_repaint_after(Duration::from_millis(20));
            } else if self.config_dirty || matches!(self.hotkeys.status(), HotkeyStatus::Starting) {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_config_now();
        self.engine.shutdown(&self.params);
    }
}

fn apply_dark_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_DARK;
    visuals.window_fill = BG_PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(10, 12, 16);
    visuals.selection.bg_fill = ACCENT_DIM;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.weak_bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 46, 64);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.bg_fill = ACCENT_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(visuals);
}

fn status_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.linear_multiply(0.18))
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(color));
        });
}

fn section_card(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.label(RichText::new(title).size(14.0).strong().color(Color32::WHITE));
            ui.add_space(8.0);
            content(ui);
        });
}

fn effect_card(
    ui: &mut egui::Ui,
    title: &str,
    enabled_atomic: &std::sync::atomic::AtomicBool,
    content: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let mut enabled = enabled_atomic.load(Ordering::Relaxed);
    let mut changed = false;

    let border = if enabled {
        Stroke::new(1.2_f32, ACCENT.linear_multiply(0.7))
    } else {
        Stroke::new(1.0_f32, BORDER_SUBTLE)
    };

    Frame::new()
        .fill(BG_PANEL)
        .stroke(border)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(13.5)
                        .strong()
                        .color(if enabled { Color32::WHITE } else { TEXT_MUTED }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let toggle_label = if enabled { "ON" } else { "OFF" };
                    if ui.checkbox(&mut enabled, toggle_label).changed() {
                        enabled_atomic.store(enabled, Ordering::Relaxed);
                        changed = true;
                    }
                });
            });
            ui.add_space(6.0);
            ui.add_enabled_ui(enabled, |ui| {
                changed |= content(ui);
            });
        });

    changed
}

fn atomic_slider(
    ui: &mut egui::Ui,
    label: &str,
    param: &crate::state::AtomicF32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    decimals: usize,
) -> bool {
    let mut val = param.load();
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.add_sized(
            [86.0, 20.0],
            egui::Label::new(RichText::new(label).size(12.5).color(TEXT_MUTED)),
        );
        ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(80.0);
        let resp = ui.add(
            egui::Slider::new(&mut val, range)
                .suffix(suffix)
                .fixed_decimals(decimals),
        );
        if resp.changed() {
            param.store(val);
            changed = true;
        }
    });

    changed
}

fn percent_slider(ui: &mut egui::Ui, label: &str, param: &crate::state::AtomicF32) -> bool {
    let mut pct = param.load() * 100.0;
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.add_sized(
            [86.0, 20.0],
            egui::Label::new(RichText::new(label).size(12.5).color(TEXT_MUTED)),
        );
        ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(80.0);
        let resp = ui.add(
            egui::Slider::new(&mut pct, 0.0..=100.0)
                .suffix("%")
                .fixed_decimals(0),
        );
        if resp.changed() {
            param.store((pct * 0.01).clamp(0.0, 1.0));
            changed = true;
        }
    });

    changed
}

fn level_meter(ui: &mut egui::Ui, label: &str, rms: f32, peak: f32) {
    let db = linear_to_db(peak);
    let rms_norm = ((linear_to_db(rms) + 60.0) / 60.0).clamp(0.0, 1.0);
    let peak_norm = ((db + 60.0) / 60.0).clamp(0.0, 1.0);

    ui.horizontal(|ui| {
        ui.add_sized(
            [52.0, 16.0],
            egui::Label::new(RichText::new(label).size(11.0).strong().color(TEXT_MUTED)),
        );

        let bar_width = (ui.available_width() - 56.0).max(80.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, 12.0), Sense::hover());
        let painter = ui.painter();

        painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(12, 15, 22));
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, BORDER_SUBTLE),
            StrokeKind::Inside,
        );

        if rms_norm > 0.001 {
            let fill_w = rect.width() * rms_norm;
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
            let bar_color = if peak_norm > 0.90 {
                DANGER_RED
            } else if peak_norm > 0.72 {
                WARN_AMBER
            } else {
                ACCENT
            };
            painter.rect_filled(fill_rect, CornerRadius::same(4), bar_color);
        }

        if peak_norm > 0.01 {
            let x = rect.min.x + rect.width() * peak_norm;
            let marker = Rect::from_min_max(
                egui::pos2((x - 1.5).max(rect.min.x), rect.min.y + 1.0),
                egui::pos2((x + 1.5).min(rect.max.x), rect.max.y - 1.0),
            );
            let marker_color = if peak_norm > 0.92 {
                DANGER_RED
            } else {
                Color32::WHITE
            };
            painter.rect_filled(marker, CornerRadius::same(1), marker_color);
        }

        let db_text = if peak < 1e-5 {
            "-inf".to_string()
        } else {
            format!("{db:>5.1}")
        };
        ui.add_sized(
            [48.0, 16.0],
            egui::Label::new(RichText::new(db_text).size(11.0).monospace().color(TEXT_MUTED)),
        );
    });
}

fn smooth_level(current: f32, target: f32) -> f32 {
    if target > current {
        current + (target - current) * 0.5
    } else {
        current * 0.85 + target * 0.15
    }
}

fn peak_decay(current: f32, target: f32) -> f32 {
    if target >= current {
        target
    } else {
        (current * 0.94).max(target)
    }
}

fn pick_default_virtual_output(output_devices: &[AudioDeviceInfo]) -> Option<String> {
    output_devices
        .iter()
        .find(|d| is_virtual_output_device(d))
        .map(|d| d.id.clone())
}

fn pick_default_monitor_output(output_devices: &[AudioDeviceInfo]) -> Option<String> {
    output_devices
        .iter()
        .find(|d| d.is_default && !is_virtual_output_device(d))
        .or_else(|| output_devices.iter().find(|d| !is_virtual_output_device(d)))
        .or_else(|| output_devices.first())
        .map(|d| d.id.clone())
}

fn format_output_device_label(dev: &AudioDeviceInfo) -> String {
    let base = format_device_label(dev);
    if is_virtual_output_device(dev) {
        format!("[Virtual] {base}")
    } else {
        base
    }
}

fn format_device_label(dev: &AudioDeviceInfo) -> String {
    if dev.is_default {
        format!("{} (Default)", dev.label)
    } else {
        dev.label.clone()
    }
}

fn device_display_label(devices: &[AudioDeviceInfo], id: &str) -> String {
    if id.is_empty() {
        return "No device available".to_string();
    }
    devices
        .iter()
        .find(|d| d.id == id)
        .map(format_device_label)
        .unwrap_or_else(|| id.to_string())
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max_chars.saturating_sub(3)).collect();
        s.push_str("...");
        s
    }
}
