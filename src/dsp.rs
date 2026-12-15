use std::f32::consts::TAU;
use std::sync::atomic::Ordering;

use crate::state::SharedParams;

#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db * 0.05)
}

#[inline]
pub fn linear_to_db(lin: f32) -> f32 {
    20.0 * lin.max(1e-6).log10()
}

#[inline]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

#[inline]
pub fn soft_limit(x: f32) -> f32 {
    let abs = x.abs();
    if abs <= 0.92 {
        x
    } else {
        let excess = abs - 0.92;
        let compressed = 0.92 + 0.08 * (excess / 0.08).tanh();
        compressed.copysign(x)
    }
}

struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
    last_freq: f32,
    last_q: f32,
}

impl Biquad {
    fn new() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
            last_freq: -1.0,
            last_q: -1.0,
        }
    }

    fn set_highpass(&mut self, sample_rate: f32, freq: f32, q: f32) {
        let freq = freq.clamp(20.0, sample_rate * 0.45);
        if (freq - self.last_freq).abs() < 0.05 && (q - self.last_q).abs() < 1e-4 {
            return;
        }
        self.last_freq = freq;
        self.last_q = q;

        let w0 = TAU * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        self.b0 = ((1.0 + cos_w0) * 0.5) * inv_a0;
        self.b1 = -(1.0 + cos_w0) * inv_a0;
        self.b2 = ((1.0 + cos_w0) * 0.5) * inv_a0;
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha) * inv_a0;
    }

    fn set_lowpass(&mut self, sample_rate: f32, freq: f32, q: f32) {
        let freq = freq.clamp(20.0, sample_rate * 0.45);
        if (freq - self.last_freq).abs() < 0.05 && (q - self.last_q).abs() < 1e-4 {
            return;
        }
        self.last_freq = freq;
        self.last_q = q;

        let w0 = TAU * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        self.b0 = ((1.0 - cos_w0) * 0.5) * inv_a0;
        self.b1 = (1.0 - cos_w0) * inv_a0;
        self.b2 = ((1.0 - cos_w0) * 0.5) * inv_a0;
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha) * inv_a0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush_denormal(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush_denormal(self.b2 * x - self.a2 * y);
        y
    }
}

struct NoiseGate {
    sample_rate: f32,
    env: f32,
    gain: f32,
    open: bool,
}

impl NoiseGate {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            env: 0.0,
            gain: 1.0,
            open: false,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, threshold_db: f32, attack_ms: f32, release_ms: f32) -> f32 {
        let level = x.abs();
        let env_attack = (-1.0 / (0.001 * self.sample_rate)).exp();
        let env_release = (-1.0 / (0.030 * self.sample_rate)).exp();

        if level > self.env {
            self.env = env_attack * self.env + (1.0 - env_attack) * level;
        } else {
            self.env = env_release * self.env + (1.0 - env_release) * level;
        }
        self.env = flush_denormal(self.env);

        let open_thresh = db_to_linear(threshold_db);
        let close_thresh = db_to_linear(threshold_db - 4.0);

        if self.open {
            if self.env < close_thresh {
                self.open = false;
            }
        } else if self.env > open_thresh {
            self.open = true;
        }

        let target = if self.open { 1.0 } else { 0.0 };
        let time_s = if target > self.gain {
            (attack_ms.clamp(0.5, 100.0)) * 0.001
        } else {
            (release_ms.clamp(5.0, 1000.0)) * 0.001
        };
        let coeff = (-1.0 / (time_s * self.sample_rate)).exp();
        self.gain = flush_denormal(coeff * self.gain + (1.0 - coeff) * target);

        x * self.gain
    }
}

const PITCH_BUF_LEN: usize = 8192;
const PITCH_BUF_MASK: usize = PITCH_BUF_LEN - 1;

struct PitchShifter {
    buffer: Vec<f32>,
    write_pos: usize,
    window_size: f32,
    phase: f32,
    smoothed_semitones: f32,
}

impl PitchShifter {
    fn new(sample_rate: f32) -> Self {
        let window_size = (sample_rate * 0.036).clamp(512.0, 2048.0);
        Self {
            buffer: vec![0.0; PITCH_BUF_LEN],
            write_pos: 0,
            window_size,
            phase: 0.0,
            smoothed_semitones: 0.0,
        }
    }

    #[inline]
    fn read_cubic(&self, delay: f32) -> f32 {
        let read_pos = (self.write_pos as f32) - delay;
        let idx_floor = read_pos.floor() as isize;
        let frac = read_pos - read_pos.floor();

        let i0 = (idx_floor - 1).rem_euclid(PITCH_BUF_LEN as isize) as usize;
        let i1 = idx_floor.rem_euclid(PITCH_BUF_LEN as isize) as usize;
        let i2 = (idx_floor + 1).rem_euclid(PITCH_BUF_LEN as isize) as usize;
        let i3 = (idx_floor + 2).rem_euclid(PITCH_BUF_LEN as isize) as usize;

        let y0 = self.buffer[i0];
        let y1 = self.buffer[i1];
        let y2 = self.buffer[i2];
        let y3 = self.buffer[i3];

        let c0 = y1;
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);

        ((c3 * frac + c2) * frac + c1) * frac + c0
    }

    #[inline]
    fn process(&mut self, x: f32, semitones: f32, mix: f32) -> f32 {
        self.buffer[self.write_pos] = x;

        self.smoothed_semitones += 0.002 * (semitones.clamp(-12.0, 12.0) - self.smoothed_semitones);
        let ratio = 2.0_f32.powf(self.smoothed_semitones / 12.0);
        let delta = (1.0 - ratio) / self.window_size;

        self.phase = (self.phase + delta).rem_euclid(1.0);
        let phase_a = self.phase;
        let phase_b = (self.phase + 0.5).rem_euclid(1.0);

        let delay_a = phase_a * self.window_size + 2.0;
        let delay_b = phase_b * self.window_size + 2.0;

        let win_a = 0.5 * (1.0 - (TAU * phase_a).cos());
        let win_b = 0.5 * (1.0 - (TAU * phase_b).cos());

        let wet = self.read_cubic(delay_a) * win_a + self.read_cubic(delay_b) * win_b;
        self.write_pos = (self.write_pos + 1) & PITCH_BUF_MASK;

        let mix = mix.clamp(0.0, 1.0);
        x * (1.0 - mix) + wet * mix
    }
}

struct RingModulator {
    sample_rate: f32,
    phase: f32,
    smoothed_freq: f32,
}

impl RingModulator {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            smoothed_freq: 90.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, freq_hz: f32, mix: f32) -> f32 {
        self.smoothed_freq += 0.005 * (freq_hz.clamp(20.0, 500.0) - self.smoothed_freq);
        let inc = TAU * self.smoothed_freq / self.sample_rate;
        self.phase += inc;
        if self.phase >= TAU {
            self.phase -= TAU;
        }

        let carrier = self.phase.sin();
        let wet = x * carrier;
        let mix = mix.clamp(0.0, 1.0);
        x * (1.0 - mix) + wet * mix
    }
}

struct RadioFilter {
    sample_rate: f32,
    hp_pre: Biquad,
    lp_pre: Biquad,
    hp_post: Biquad,
    lp_post: Biquad,
}

impl RadioFilter {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            hp_pre: Biquad::new(),
            lp_pre: Biquad::new(),
            hp_post: Biquad::new(),
            lp_post: Biquad::new(),
        }
    }

    #[inline]
    fn process(&mut self, x: f32, low_hz: f32, high_hz: f32, drive: f32, mix: f32) -> f32 {
        let low = low_hz.clamp(80.0, 1200.0);
        let high = high_hz.clamp(low + 200.0, 7000.0);

        self.hp_pre.set_highpass(self.sample_rate, low, 0.8);
        self.lp_pre.set_lowpass(self.sample_rate, high, 0.8);
        self.hp_post.set_highpass(self.sample_rate, low, 0.707);
        self.lp_post.set_lowpass(self.sample_rate, high, 0.707);

        let band = self.lp_pre.process(self.hp_pre.process(x));
        let drive = drive.clamp(1.0, 15.0);
        let norm = drive.tanh().max(0.1);
        let saturated = (band * drive).tanh() / norm;
        let wet = self.lp_post.process(self.hp_post.process(saturated));

        let mix = mix.clamp(0.0, 1.0);
        x * (1.0 - mix) + wet * mix
    }
}

struct Bitcrusher {
    phase: f32,
    held: f32,
}

impl Bitcrusher {
    fn new() -> Self {
        Self {
            phase: 0.0,
            held: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, bits: f32, downsample: f32, mix: f32) -> f32 {
        let step = 1.0 / downsample.clamp(1.0, 32.0);
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let levels = 2.0_f32.powf(bits.clamp(2.0, 16.0) - 1.0);
            self.held = (x * levels).round() / levels;
        }

        let mix = mix.clamp(0.0, 1.0);
        x * (1.0 - mix) + self.held * mix
    }
}

struct CombFilter {
    buffer: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(len: usize) -> Self {
        Self {
            buffer: vec![0.0; len.max(16)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = self.buffer[self.idx];
        self.filter_store =
            flush_denormal(output * (1.0 - damp) + self.filter_store * damp);
        self.buffer[self.idx] = flush_denormal(input + self.filter_store * feedback);
        self.idx += 1;
        if self.idx >= self.buffer.len() {
            self.idx = 0;
        }
        output
    }
}

struct AllpassFilter {
    buffer: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self {
            buffer: vec![0.0; len.max(16)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = self.buffer[self.idx];
        let output = -input + buf_out;
        self.buffer[self.idx] = flush_denormal(input + buf_out * 0.5);
        self.idx += 1;
        if self.idx >= self.buffer.len() {
            self.idx = 0;
        }
        output
    }
}

struct SchroederReverb {
    combs: [CombFilter; 4],
    allpasses: [AllpassFilter; 2],
}

impl SchroederReverb {
    fn new(sample_rate: f32) -> Self {
        let scale = sample_rate / 44100.0;
        let scaled = |n: usize| ((n as f32) * scale).round().max(32.0) as usize;
        Self {
            combs: [
                CombFilter::new(scaled(1116)),
                CombFilter::new(scaled(1188)),
                CombFilter::new(scaled(1277)),
                CombFilter::new(scaled(1356)),
            ],
            allpasses: [
                AllpassFilter::new(scaled(225)),
                AllpassFilter::new(scaled(556)),
            ],
        }
    }

    #[inline]
    fn process(&mut self, x: f32, room_size: f32, damping: f32, mix: f32) -> f32 {
        let feedback = 0.45 + room_size.clamp(0.1, 0.95) * 0.50;
        let damp = damping.clamp(0.0, 0.9);
        let scaled_in = x * 0.25;

        let mut acc = 0.0;
        for comb in &mut self.combs {
            acc += comb.process(scaled_in, feedback, damp);
        }

        let mut wet = acc;
        for ap in &mut self.allpasses {
            wet = ap.process(wet);
        }

        let mix = mix.clamp(0.0, 1.0);
        x * (1.0 - mix) + wet * mix
    }
}

pub struct DspChain {
    gate: NoiseGate,
    pitch: PitchShifter,
    robot: RingModulator,
    radio: RadioFilter,
    crusher: Bitcrusher,
    reverb: SchroederReverb,
    bypass_blend: f32,
    smoothed_out_gain: f32,
    bypass_step: f32,
}

impl DspChain {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            gate: NoiseGate::new(sr),
            pitch: PitchShifter::new(sr),
            robot: RingModulator::new(sr),
            radio: RadioFilter::new(sr),
            crusher: Bitcrusher::new(),
            reverb: SchroederReverb::new(sr),
            bypass_blend: 0.0,
            smoothed_out_gain: 1.0,
            bypass_step: 1.0 / (0.005 * sr),
        }
    }

    #[inline]
    pub fn process_sample(&mut self, dry: f32, params: &SharedParams) -> f32 {
        let bypass_target = if params.bypass.load(Ordering::Relaxed) {
            1.0
        } else {
            0.0
        };
        if self.bypass_blend < bypass_target {
            self.bypass_blend = (self.bypass_blend + self.bypass_step).min(1.0);
        } else if self.bypass_blend > bypass_target {
            self.bypass_blend = (self.bypass_blend - self.bypass_step).max(0.0);
        }

        let mut wet = dry;

        if self.bypass_blend < 1.0 {
            if params.gate_enabled.load(Ordering::Relaxed) {
                wet = self.gate.process(
                    wet,
                    params.gate_threshold_db.load(),
                    params.gate_attack_ms.load(),
                    params.gate_release_ms.load(),
                );
            }

            if params.pitch_enabled.load(Ordering::Relaxed) {
                wet = self.pitch.process(
                    wet,
                    params.pitch_semitones.load(),
                    params.pitch_mix.load(),
                );
            }

            if params.robot_enabled.load(Ordering::Relaxed) {
                wet = self.robot.process(
                    wet,
                    params.robot_freq_hz.load(),
                    params.robot_mix.load(),
                );
            }

            if params.radio_enabled.load(Ordering::Relaxed) {
                wet = self.radio.process(
                    wet,
                    params.radio_low_hz.load(),
                    params.radio_high_hz.load(),
                    params.radio_drive.load(),
                    params.radio_mix.load(),
                );
            }

            if params.crush_enabled.load(Ordering::Relaxed) {
                wet = self.crusher.process(
                    wet,
                    params.crush_bits.load(),
                    params.crush_downsample.load(),
                    params.crush_mix.load(),
                );
            }

            if params.reverb_enabled.load(Ordering::Relaxed) {
                wet = self.reverb.process(
                    wet,
                    params.reverb_room_size.load(),
                    params.reverb_damping.load(),
                    params.reverb_mix.load(),
                );
            }
        }

        let mixed = wet * (1.0 - self.bypass_blend) + dry * self.bypass_blend;

        let target_gain = db_to_linear(params.output_gain_db.load().clamp(-24.0, 24.0));
        self.smoothed_out_gain += 0.005 * (target_gain - self.smoothed_out_gain);

        soft_limit(mixed * self.smoothed_out_gain)
    }
}
