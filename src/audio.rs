use std::sync::Arc;
use std::sync::atomic::Ordering;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Device, FromSample, Sample, SampleFormat, SampleRate, SizedSample, Stream,
    StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::dsp::{DspChain, db_to_linear};
use crate::state::SharedParams;

#[derive(Debug, Clone)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct StreamInfo {
    pub input_rate: u32,
    pub output_rate: u32,
    pub input_channels: u16,
    pub output_channels: u16,
    pub buffer_frames: u32,
    pub resampled: bool,
}

pub struct AudioEngine {
    active: Option<ActiveStreams>,
}

struct ActiveStreams {
    _input: Stream,
    _output: Stream,
    info: StreamInfo,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self { active: None }
    }

    pub fn is_running(&self) -> bool {
        self.active.is_some()
    }

    pub fn stream_info(&self) -> Option<&StreamInfo> {
        self.active.as_ref().map(|a| &a.info)
    }

    pub fn list_input_devices() -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host.default_input_device().and_then(|d| d.name().ok());

        let mut list = Vec::new();
        if let Ok(devices) = host.input_devices() {
            for dev in devices {
                if let Ok(name) = dev.name() {
                    let is_default = default_name.as_deref() == Some(name.as_str());
                    list.push(AudioDeviceInfo { name, is_default });
                }
            }
        }
        list.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
        list
    }

    pub fn list_output_devices() -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host.default_output_device().and_then(|d| d.name().ok());

        let mut list = Vec::new();
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(name) = dev.name() {
                    let is_default = default_name.as_deref() == Some(name.as_str());
                    list.push(AudioDeviceInfo { name, is_default });
                }
            }
        }
        list.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
        list
    }

    pub fn start(
        &mut self,
        input_device_name: &str,
        output_device_name: &str,
        requested_buffer: u32,
        params: Arc<SharedParams>,
    ) -> Result<StreamInfo, String> {
        self.stop(&params);
        params.reset_telemetry();

        let host = cpal::default_host();

        let input_dev = find_input_device(&host, input_device_name)
            .ok_or_else(|| format!("Input device not found: {input_device_name}"))?;
        let output_dev = find_output_device(&host, output_device_name)
            .ok_or_else(|| format!("Output device not found: {output_device_name}"))?;

        let (in_supported, out_supported) = select_device_configs(&input_dev, &output_dev)?;

        let in_fixed = make_stream_config(&in_supported, Some(requested_buffer));
        let out_fixed = make_stream_config(&out_supported, Some(requested_buffer));

        let (input_stream, output_stream) = match build_stream_pair(
            &input_dev,
            in_supported.sample_format(),
            &in_fixed,
            &output_dev,
            out_supported.sample_format(),
            &out_fixed,
            requested_buffer,
            Arc::clone(&params),
        ) {
            Ok(pair) => pair,
            Err(first_err) => {
                let in_default = make_stream_config(&in_supported, None);
                let out_default = make_stream_config(&out_supported, None);
                build_stream_pair(
                    &input_dev,
                    in_supported.sample_format(),
                    &in_default,
                    &output_dev,
                    out_supported.sample_format(),
                    &out_default,
                    requested_buffer,
                    Arc::clone(&params),
                )
                .map_err(|fallback_err| {
                    format!("{first_err} (default buffer fallback also failed: {fallback_err})")
                })?
            }
        };

        input_stream
            .play()
            .map_err(|e| format!("Failed to start input stream: {e}"))?;
        output_stream
            .play()
            .map_err(|e| format!("Failed to start output stream: {e}"))?;

        let input_rate = in_supported.sample_rate().0;
        let output_rate = out_supported.sample_rate().0;
        let info = StreamInfo {
            input_rate,
            output_rate,
            input_channels: in_supported.channels(),
            output_channels: out_supported.channels(),
            buffer_frames: requested_buffer,
            resampled: input_rate != output_rate,
        };

        self.active = Some(ActiveStreams {
            _input: input_stream,
            _output: output_stream,
            info: info.clone(),
        });

        Ok(info)
    }

    pub fn stop(&mut self, params: &SharedParams) {
        self.active = None;
        params.input_rms.store(0.0);
        params.input_peak.store(0.0);
        params.output_rms.store(0.0);
        params.output_peak.store(0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_stream_pair(
    input_dev: &Device,
    in_format: SampleFormat,
    in_config: &StreamConfig,
    output_dev: &Device,
    out_format: SampleFormat,
    out_config: &StreamConfig,
    requested_buffer: u32,
    params: Arc<SharedParams>,
) -> Result<(Stream, Stream), String> {
    let input_rate = in_config.sample_rate.0;
    let output_rate = out_config.sample_rate.0;

    let target_latency_samples = (requested_buffer as usize).saturating_mul(2).max(256);
    let rb_capacity = (target_latency_samples * 4).max(2048);

    let rb = HeapRb::<f32>::new(rb_capacity);
    let (prod, cons) = rb.split();

    let dsp = DspChain::new(output_rate as f32);

    let input_stream =
        dispatch_input_stream(input_dev, in_format, in_config, prod, Arc::clone(&params))?;

    let output_stream = dispatch_output_stream(
        output_dev,
        out_format,
        out_config,
        cons,
        dsp,
        params,
        input_rate,
        output_rate,
        target_latency_samples,
    )?;

    Ok((input_stream, output_stream))
}

fn find_input_device(host: &cpal::Host, name: &str) -> Option<Device> {
    host.input_devices()
        .ok()?
        .find(|d| d.name().map(|n| n == name).unwrap_or(false))
}

fn find_output_device(host: &cpal::Host, name: &str) -> Option<Device> {
    host.output_devices()
        .ok()?
        .find(|d| d.name().map(|n| n == name).unwrap_or(false))
}

fn select_device_configs(
    input_dev: &Device,
    output_dev: &Device,
) -> Result<(SupportedStreamConfig, SupportedStreamConfig), String> {
    let default_in = input_dev
        .default_input_config()
        .map_err(|e| format!("Could not query input config: {e}"))?;
    let default_out = output_dev
        .default_output_config()
        .map_err(|e| format!("Could not query output config: {e}"))?;

    if default_in.sample_rate() == default_out.sample_rate() {
        return Ok((default_in, default_out));
    }

    let preferred_rates = [
        48_000_u32,
        44_100,
        default_in.sample_rate().0,
        default_out.sample_rate().0,
    ];

    for rate in preferred_rates {
        let sr = SampleRate(rate);
        if let (Some(in_cfg), Some(out_cfg)) = (
            find_config_for_rate(input_dev, true, sr),
            find_config_for_rate(output_dev, false, sr),
        ) {
            return Ok((in_cfg, out_cfg));
        }
    }

    Ok((default_in, default_out))
}

fn find_config_for_rate(
    device: &Device,
    is_input: bool,
    rate: SampleRate,
) -> Option<SupportedStreamConfig> {
    let ranges: Vec<_> = if is_input {
        device.supported_input_configs().ok()?.collect()
    } else {
        device.supported_output_configs().ok()?.collect()
    };

    let mut best: Option<SupportedStreamConfig> = None;
    for range in ranges {
        if let Some(cfg) = range.try_with_sample_rate(rate) {
            let prefer = match &best {
                None => true,
                Some(curr) => {
                    let new_f32 = cfg.sample_format() == SampleFormat::F32;
                    let curr_f32 = curr.sample_format() == SampleFormat::F32;
                    new_f32 && !curr_f32
                }
            };
            if prefer {
                best = Some(cfg);
            }
        }
    }
    best
}

fn make_stream_config(
    supported: &SupportedStreamConfig,
    requested_buffer: Option<u32>,
) -> StreamConfig {
    let buffer_size = match (requested_buffer, supported.buffer_size()) {
        (Some(req), SupportedBufferSize::Range { min, max }) => {
            BufferSize::Fixed(req.clamp(*min, *max))
        }
        _ => BufferSize::Default,
    };

    StreamConfig {
        channels: supported.channels(),
        sample_rate: supported.sample_rate(),
        buffer_size,
    }
}

fn dispatch_input_stream(
    device: &Device,
    format: SampleFormat,
    config: &StreamConfig,
    prod: HeapProd<f32>,
    params: Arc<SharedParams>,
) -> Result<Stream, String> {
    match format {
        SampleFormat::F32 => build_typed_input::<f32>(device, config, prod, params),
        SampleFormat::I16 => build_typed_input::<i16>(device, config, prod, params),
        SampleFormat::U16 => build_typed_input::<u16>(device, config, prod, params),
        SampleFormat::I32 => build_typed_input::<i32>(device, config, prod, params),
        SampleFormat::F64 => build_typed_input::<f64>(device, config, prod, params),
        other => Err(format!("Unsupported input sample format: {other:?}")),
    }
}

fn build_typed_input<T>(
    device: &Device,
    config: &StreamConfig,
    mut prod: HeapProd<f32>,
    params: Arc<SharedParams>,
) -> Result<Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = (config.channels as usize).max(1);
    let inv_channels = 1.0 / channels as f32;
    let err_params = Arc::clone(&params);

    let mut smoothed_gain = db_to_linear(params.input_gain_db.load().clamp(-24.0, 24.0));

    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let target_gain = db_to_linear(params.input_gain_db.load().clamp(-24.0, 24.0));
                let mut sum_sq = 0.0_f32;
                let mut peak = 0.0_f32;
                let mut frames = 0_u32;

                for frame in data.chunks_exact(channels) {
                    let mut mono = 0.0_f32;
                    for &s in frame {
                        mono += f32::from_sample(s);
                    }
                    mono *= inv_channels;

                    smoothed_gain += 0.005 * (target_gain - smoothed_gain);
                    let sample = (mono * smoothed_gain).clamp(-4.0, 4.0);

                    sum_sq += sample * sample;
                    let abs = sample.abs();
                    if abs > peak {
                        peak = abs;
                    }
                    frames += 1;

                    if prod.try_push(sample).is_err() {
                        params.overruns.fetch_add(1, Ordering::Relaxed);
                    }
                }

                if frames > 0 {
                    let rms = (sum_sq / frames as f32).sqrt();
                    params.input_rms.store(rms);
                    params.input_peak.store(peak);
                }
            },
            move |_| {
                err_params.stream_error.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| format!("Failed to open input stream: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn dispatch_output_stream(
    device: &Device,
    format: SampleFormat,
    config: &StreamConfig,
    cons: HeapCons<f32>,
    dsp: DspChain,
    params: Arc<SharedParams>,
    input_rate: u32,
    output_rate: u32,
    target_latency: usize,
) -> Result<Stream, String> {
    match format {
        SampleFormat::F32 => build_typed_output::<f32>(
            device,
            config,
            cons,
            dsp,
            params,
            input_rate,
            output_rate,
            target_latency,
        ),
        SampleFormat::I16 => build_typed_output::<i16>(
            device,
            config,
            cons,
            dsp,
            params,
            input_rate,
            output_rate,
            target_latency,
        ),
        SampleFormat::U16 => build_typed_output::<u16>(
            device,
            config,
            cons,
            dsp,
            params,
            input_rate,
            output_rate,
            target_latency,
        ),
        SampleFormat::I32 => build_typed_output::<i32>(
            device,
            config,
            cons,
            dsp,
            params,
            input_rate,
            output_rate,
            target_latency,
        ),
        SampleFormat::F64 => build_typed_output::<f64>(
            device,
            config,
            cons,
            dsp,
            params,
            input_rate,
            output_rate,
            target_latency,
        ),
        other => Err(format!("Unsupported output sample format: {other:?}")),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_typed_output<T>(
    device: &Device,
    config: &StreamConfig,
    mut cons: HeapCons<f32>,
    mut dsp: DspChain,
    params: Arc<SharedParams>,
    input_rate: u32,
    output_rate: u32,
    target_latency: usize,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = (config.channels as usize).max(1);
    let ratio = (input_rate as f64) / (output_rate as f64);
    let same_rate = input_rate == output_rate;
    let high_water = target_latency.saturating_mul(3);

    let err_params = Arc::clone(&params);

    let mut frac_pos: f64 = 0.0;
    let mut prev_in: f32 = 0.0;
    let mut curr_in: f32 = 0.0;
    let mut last_valid: f32 = 0.0;

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let occ = cons.occupied_len();
                if occ > high_water {
                    let drop_count = occ - target_latency;
                    for _ in 0..drop_count {
                        if let Some(s) = cons.try_pop() {
                            prev_in = curr_in;
                            curr_in = s;
                        } else {
                            break;
                        }
                    }
                }

                let mut sum_sq = 0.0_f32;
                let mut peak = 0.0_f32;
                let mut frames = 0_u32;

                for frame in data.chunks_exact_mut(channels) {
                    let raw_sample = if same_rate {
                        match cons.try_pop() {
                            Some(s) => {
                                last_valid = s;
                                s
                            }
                            None => {
                                params.underruns.fetch_add(1, Ordering::Relaxed);
                                last_valid *= 0.95;
                                last_valid
                            }
                        }
                    } else {
                        frac_pos += ratio;
                        while frac_pos >= 1.0 {
                            frac_pos -= 1.0;
                            prev_in = curr_in;
                            match cons.try_pop() {
                                Some(s) => {
                                    curr_in = s;
                                    last_valid = s;
                                }
                                None => {
                                    params.underruns.fetch_add(1, Ordering::Relaxed);
                                    curr_in *= 0.95;
                                    last_valid = curr_in;
                                    break;
                                }
                            }
                        }
                        let t = frac_pos as f32;
                        prev_in + (curr_in - prev_in) * t
                    };

                    let processed = dsp.process_sample(raw_sample, &params);

                    sum_sq += processed * processed;
                    let abs = processed.abs();
                    if abs > peak {
                        peak = abs;
                    }
                    frames += 1;

                    let out_sample = T::from_sample(processed);
                    for slot in frame.iter_mut() {
                        *slot = out_sample;
                    }
                }

                if frames > 0 {
                    let rms = (sum_sq / frames as f32).sqrt();
                    params.output_rms.store(rms);
                    params.output_peak.store(peak);
                }
            },
            move |_| {
                err_params.stream_error.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| format!("Failed to open output stream: {e}"))
}
