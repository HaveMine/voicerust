use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }

    #[inline]
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn store(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Clean,
    Chipmunk,
    Demon,
    Robot,
    WalkieTalkie,
    Cave,
    Retro8Bit,
}

impl Preset {
    pub const ALL: &'static [Self] = &[
        Self::Clean,
        Self::Chipmunk,
        Self::Demon,
        Self::Robot,
        Self::WalkieTalkie,
        Self::Cave,
        Self::Retro8Bit,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Chipmunk => "Chipmunk",
            Self::Demon => "Demon",
            Self::Robot => "Robot",
            Self::WalkieTalkie => "Walkie-Talkie",
            Self::Cave => "Cave",
            Self::Retro8Bit => "Retro 8-Bit",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|p| p.label() == label)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DspSnapshot {
    pub gate_enabled: bool,
    pub gate_threshold_db: f32,
    pub gate_attack_ms: f32,
    pub gate_release_ms: f32,

    pub pitch_enabled: bool,
    pub pitch_semitones: f32,
    pub pitch_mix: f32,

    pub robot_enabled: bool,
    pub robot_freq_hz: f32,
    pub robot_mix: f32,

    pub radio_enabled: bool,
    pub radio_low_hz: f32,
    pub radio_high_hz: f32,
    pub radio_drive: f32,
    pub radio_mix: f32,

    pub crush_enabled: bool,
    pub crush_bits: f32,
    pub crush_downsample: f32,
    pub crush_mix: f32,

    pub reverb_enabled: bool,
    pub reverb_room_size: f32,
    pub reverb_damping: f32,
    pub reverb_mix: f32,
}

impl Default for DspSnapshot {
    fn default() -> Self {
        Self {
            gate_enabled: true,
            gate_threshold_db: -48.0,
            gate_attack_ms: 2.0,
            gate_release_ms: 80.0,

            pitch_enabled: false,
            pitch_semitones: 0.0,
            pitch_mix: 1.0,

            robot_enabled: false,
            robot_freq_hz: 90.0,
            robot_mix: 0.75,

            radio_enabled: false,
            radio_low_hz: 300.0,
            radio_high_hz: 3000.0,
            radio_drive: 4.5,
            radio_mix: 1.0,

            crush_enabled: false,
            crush_bits: 6.0,
            crush_downsample: 6.0,
            crush_mix: 1.0,

            reverb_enabled: false,
            reverb_room_size: 0.6,
            reverb_damping: 0.4,
            reverb_mix: 0.35,
        }
    }
}

pub struct SharedParams {
    pub bypass: AtomicBool,
    pub input_gain_db: AtomicF32,
    pub output_gain_db: AtomicF32,
    pub monitor_enabled: AtomicBool,
    pub monitor_gain_db: AtomicF32,

    pub gate_enabled: AtomicBool,
    pub gate_threshold_db: AtomicF32,
    pub gate_attack_ms: AtomicF32,
    pub gate_release_ms: AtomicF32,

    pub pitch_enabled: AtomicBool,
    pub pitch_semitones: AtomicF32,
    pub pitch_mix: AtomicF32,

    pub robot_enabled: AtomicBool,
    pub robot_freq_hz: AtomicF32,
    pub robot_mix: AtomicF32,

    pub radio_enabled: AtomicBool,
    pub radio_low_hz: AtomicF32,
    pub radio_high_hz: AtomicF32,
    pub radio_drive: AtomicF32,
    pub radio_mix: AtomicF32,

    pub crush_enabled: AtomicBool,
    pub crush_bits: AtomicF32,
    pub crush_downsample: AtomicF32,
    pub crush_mix: AtomicF32,

    pub reverb_enabled: AtomicBool,
    pub reverb_room_size: AtomicF32,
    pub reverb_damping: AtomicF32,
    pub reverb_mix: AtomicF32,

    pub input_rms: AtomicF32,
    pub input_peak: AtomicF32,
    pub output_rms: AtomicF32,
    pub output_peak: AtomicF32,

    pub overruns: AtomicU32,
    pub underruns: AtomicU32,
    pub stream_error: AtomicBool,
    pub monitor_stream_error: AtomicBool,
}

impl Default for SharedParams {
    fn default() -> Self {
        Self {
            bypass: AtomicBool::new(false),
            input_gain_db: AtomicF32::new(0.0),
            output_gain_db: AtomicF32::new(0.0),
            monitor_enabled: AtomicBool::new(false),
            monitor_gain_db: AtomicF32::new(0.0),

            gate_enabled: AtomicBool::new(true),
            gate_threshold_db: AtomicF32::new(-48.0),
            gate_attack_ms: AtomicF32::new(2.0),
            gate_release_ms: AtomicF32::new(80.0),

            pitch_enabled: AtomicBool::new(false),
            pitch_semitones: AtomicF32::new(0.0),
            pitch_mix: AtomicF32::new(1.0),

            robot_enabled: AtomicBool::new(false),
            robot_freq_hz: AtomicF32::new(90.0),
            robot_mix: AtomicF32::new(0.75),

            radio_enabled: AtomicBool::new(false),
            radio_low_hz: AtomicF32::new(300.0),
            radio_high_hz: AtomicF32::new(3000.0),
            radio_drive: AtomicF32::new(4.5),
            radio_mix: AtomicF32::new(1.0),

            crush_enabled: AtomicBool::new(false),
            crush_bits: AtomicF32::new(6.0),
            crush_downsample: AtomicF32::new(6.0),
            crush_mix: AtomicF32::new(1.0),

            reverb_enabled: AtomicBool::new(false),
            reverb_room_size: AtomicF32::new(0.6),
            reverb_damping: AtomicF32::new(0.4),
            reverb_mix: AtomicF32::new(0.35),

            input_rms: AtomicF32::new(0.0),
            input_peak: AtomicF32::new(0.0),
            output_rms: AtomicF32::new(0.0),
            output_peak: AtomicF32::new(0.0),

            overruns: AtomicU32::new(0),
            underruns: AtomicU32::new(0),
            stream_error: AtomicBool::new(false),
            monitor_stream_error: AtomicBool::new(false),
        }
    }
}

impl SharedParams {
    pub fn reset_telemetry(&self) {
        self.input_rms.store(0.0);
        self.input_peak.store(0.0);
        self.output_rms.store(0.0);
        self.output_peak.store(0.0);
        self.overruns.store(0, Ordering::Relaxed);
        self.underruns.store(0, Ordering::Relaxed);
        self.stream_error.store(false, Ordering::Relaxed);
        self.monitor_stream_error.store(false, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> DspSnapshot {
        DspSnapshot {
            gate_enabled: self.gate_enabled.load(Ordering::Relaxed),
            gate_threshold_db: self.gate_threshold_db.load(),
            gate_attack_ms: self.gate_attack_ms.load(),
            gate_release_ms: self.gate_release_ms.load(),

            pitch_enabled: self.pitch_enabled.load(Ordering::Relaxed),
            pitch_semitones: self.pitch_semitones.load(),
            pitch_mix: self.pitch_mix.load(),

            robot_enabled: self.robot_enabled.load(Ordering::Relaxed),
            robot_freq_hz: self.robot_freq_hz.load(),
            robot_mix: self.robot_mix.load(),

            radio_enabled: self.radio_enabled.load(Ordering::Relaxed),
            radio_low_hz: self.radio_low_hz.load(),
            radio_high_hz: self.radio_high_hz.load(),
            radio_drive: self.radio_drive.load(),
            radio_mix: self.radio_mix.load(),

            crush_enabled: self.crush_enabled.load(Ordering::Relaxed),
            crush_bits: self.crush_bits.load(),
            crush_downsample: self.crush_downsample.load(),
            crush_mix: self.crush_mix.load(),

            reverb_enabled: self.reverb_enabled.load(Ordering::Relaxed),
            reverb_room_size: self.reverb_room_size.load(),
            reverb_damping: self.reverb_damping.load(),
            reverb_mix: self.reverb_mix.load(),
        }
    }

    pub fn apply_snapshot(&self, snap: &DspSnapshot, clear_bypass: bool) {
        if clear_bypass {
            self.bypass.store(false, Ordering::Relaxed);
        }

        self.gate_enabled.store(snap.gate_enabled, Ordering::Relaxed);
        self.gate_threshold_db
            .store(snap.gate_threshold_db.clamp(-80.0, 0.0));
        self.gate_attack_ms
            .store(snap.gate_attack_ms.clamp(0.5, 50.0));
        self.gate_release_ms
            .store(snap.gate_release_ms.clamp(10.0, 500.0));

        self.pitch_enabled
            .store(snap.pitch_enabled, Ordering::Relaxed);
        self.pitch_semitones
            .store(snap.pitch_semitones.clamp(-12.0, 12.0));
        self.pitch_mix.store(snap.pitch_mix.clamp(0.0, 1.0));

        self.robot_enabled
            .store(snap.robot_enabled, Ordering::Relaxed);
        self.robot_freq_hz
            .store(snap.robot_freq_hz.clamp(20.0, 500.0));
        self.robot_mix.store(snap.robot_mix.clamp(0.0, 1.0));

        self.radio_enabled
            .store(snap.radio_enabled, Ordering::Relaxed);
        self.radio_low_hz
            .store(snap.radio_low_hz.clamp(100.0, 1000.0));
        self.radio_high_hz
            .store(snap.radio_high_hz.clamp(1500.0, 6000.0));
        self.radio_drive.store(snap.radio_drive.clamp(1.0, 15.0));
        self.radio_mix.store(snap.radio_mix.clamp(0.0, 1.0));

        self.crush_enabled
            .store(snap.crush_enabled, Ordering::Relaxed);
        self.crush_bits.store(snap.crush_bits.clamp(2.0, 16.0));
        self.crush_downsample
            .store(snap.crush_downsample.clamp(1.0, 32.0));
        self.crush_mix.store(snap.crush_mix.clamp(0.0, 1.0));

        self.reverb_enabled
            .store(snap.reverb_enabled, Ordering::Relaxed);
        self.reverb_room_size
            .store(snap.reverb_room_size.clamp(0.1, 0.95));
        self.reverb_damping
            .store(snap.reverb_damping.clamp(0.0, 0.9));
        self.reverb_mix.store(snap.reverb_mix.clamp(0.0, 1.0));
    }

    pub fn apply_preset(&self, preset: Preset) {
        self.bypass.store(false, Ordering::Relaxed);

        self.gate_enabled.store(true, Ordering::Relaxed);
        self.gate_threshold_db.store(-46.0);
        self.gate_attack_ms.store(2.0);
        self.gate_release_ms.store(80.0);

        self.pitch_enabled.store(false, Ordering::Relaxed);
        self.pitch_semitones.store(0.0);
        self.pitch_mix.store(1.0);

        self.robot_enabled.store(false, Ordering::Relaxed);
        self.robot_freq_hz.store(90.0);
        self.robot_mix.store(0.75);

        self.radio_enabled.store(false, Ordering::Relaxed);
        self.radio_low_hz.store(300.0);
        self.radio_high_hz.store(3000.0);
        self.radio_drive.store(4.5);
        self.radio_mix.store(1.0);

        self.crush_enabled.store(false, Ordering::Relaxed);
        self.crush_bits.store(6.0);
        self.crush_downsample.store(6.0);
        self.crush_mix.store(1.0);

        self.reverb_enabled.store(false, Ordering::Relaxed);
        self.reverb_room_size.store(0.6);
        self.reverb_damping.store(0.4);
        self.reverb_mix.store(0.35);

        match preset {
            Preset::Clean => {
                self.gate_threshold_db.store(-48.0);
            }
            Preset::Chipmunk => {
                self.pitch_enabled.store(true, Ordering::Relaxed);
                self.pitch_semitones.store(7.0);
                self.pitch_mix.store(1.0);
            }
            Preset::Demon => {
                self.pitch_enabled.store(true, Ordering::Relaxed);
                self.pitch_semitones.store(-6.5);
                self.pitch_mix.store(1.0);

                self.robot_enabled.store(true, Ordering::Relaxed);
                self.robot_freq_hz.store(32.0);
                self.robot_mix.store(0.22);

                self.reverb_enabled.store(true, Ordering::Relaxed);
                self.reverb_room_size.store(0.68);
                self.reverb_damping.store(0.5);
                self.reverb_mix.store(0.32);
            }
            Preset::Robot => {
                self.robot_enabled.store(true, Ordering::Relaxed);
                self.robot_freq_hz.store(95.0);
                self.robot_mix.store(0.85);

                self.reverb_enabled.store(true, Ordering::Relaxed);
                self.reverb_room_size.store(0.28);
                self.reverb_damping.store(0.25);
                self.reverb_mix.store(0.18);
            }
            Preset::WalkieTalkie => {
                self.gate_threshold_db.store(-42.0);

                self.radio_enabled.store(true, Ordering::Relaxed);
                self.radio_low_hz.store(320.0);
                self.radio_high_hz.store(2900.0);
                self.radio_drive.store(6.0);
                self.radio_mix.store(1.0);

                self.crush_enabled.store(true, Ordering::Relaxed);
                self.crush_bits.store(10.0);
                self.crush_downsample.store(2.0);
                self.crush_mix.store(0.25);
            }
            Preset::Cave => {
                self.gate_threshold_db.store(-48.0);

                self.pitch_enabled.store(true, Ordering::Relaxed);
                self.pitch_semitones.store(-1.5);
                self.pitch_mix.store(0.25);

                self.reverb_enabled.store(true, Ordering::Relaxed);
                self.reverb_room_size.store(0.9);
                self.reverb_damping.store(0.25);
                self.reverb_mix.store(0.65);
            }
            Preset::Retro8Bit => {
                self.crush_enabled.store(true, Ordering::Relaxed);
                self.crush_bits.store(5.0);
                self.crush_downsample.store(8.0);
                self.crush_mix.store(1.0);

                self.radio_enabled.store(true, Ordering::Relaxed);
                self.radio_low_hz.store(220.0);
                self.radio_high_hz.store(4200.0);
                self.radio_drive.store(2.2);
                self.radio_mix.store(0.45);
            }
        }
    }
}
