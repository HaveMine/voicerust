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
