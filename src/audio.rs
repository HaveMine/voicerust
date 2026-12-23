use std::sync::Arc;
use std::sync::atomic::Ordering;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Device, FromSample, Sample, SampleFormat, SampleRate, SizedSample, Stream,
    StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::dsp::{DspChain, db_to_linear, soft_limit};
use crate::state::SharedParams;

#[derive(Debug, Clone)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub label: String,
    pub is_default: bool,
}

pub fn is_virtual_output_device(dev: &AudioDeviceInfo) -> bool {
    let id = dev.id.to_ascii_lowercase();
    let label = dev.label.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "cable input",
        "vb-audio",
        "vb-cable",
        "voicemeeter",
        "virtual cable",
        "virtual audio",
        "blackhole",
        "soundflower",
        "loopback",
        "null-sink",
        "null_sink",
        "voicerust",
        "virtual_mic",
        "virtual-mic",
        "virtual mic",
        "virtual_sink",
        "virtual-sink",
        "virtual sink",
    ];
    PATTERNS.iter().any(|p| id.contains(p) || label.contains(p))
}

pub fn is_virtual_loopback_input(dev: &AudioDeviceInfo) -> bool {
    let id = dev.id.to_ascii_lowercase();
    let label = dev.label.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "voicerust_mic",
        "voicerust_virtual_mic",
        "voicerust virtual mic",
        "cable output",
        "vb-audio",
        "vb-cable",
        "voicemeeter out",
        "blackhole",
        "soundflower",
        "virtual_mic",
        "virtual-mic",
    ];
    PATTERNS.iter().any(|p| id.contains(p) || label.contains(p))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorState {
    Disabled,
    SameAsOutput,
    Active {
        rate: u32,
        channels: u16,
        resampled: bool,
    },
    Failed,
}

#[derive(Debug, Clone)]
pub struct StreamInfo {
    pub input_rate: u32,
    pub output_rate: u32,
    pub input_channels: u16,
    pub output_channels: u16,
    pub buffer_frames: u32,
    pub resampled: bool,
    pub monitor: MonitorState,
    pub monitor_warning: Option<String>,
}

pub struct AudioEngine {
    active: Option<ActiveBackend>,
    #[cfg(target_os = "linux")]
    use_pulse: bool,
    #[cfg(target_os = "linux")]
    virtual_mic: Option<crate::pulse::VirtualMicHandle>,
}

enum ActiveBackend {
    Cpal(ActiveStreams),
    #[cfg(target_os = "linux")]
    Pulse(crate::pulse::PulseActiveStreams),
}

struct ActiveStreams {
    _input: Stream,
    _output: Option<Stream>,
    _monitor: Option<Stream>,
    info: StreamInfo,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            active: None,
            #[cfg(target_os = "linux")]
            use_pulse: false,
            #[cfg(target_os = "linux")]
            virtual_mic: None,
        }
    }

    pub fn ensure_virtual_mic(&mut self) -> Result<bool, String> {
        #[cfg(target_os = "linux")]
        {
            match crate::pulse::VirtualMicHandle::ensure() {
                Ok(handle) => {
                    if let Some(existing) = &mut self.virtual_mic {
                        existing.merge_from(handle);
                    } else {
                        self.virtual_mic = Some(handle);
                    }
                    Ok(true)
                }
                Err(err) => Err(err),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(false)
        }
    }

    pub fn shutdown(&mut self, params: &SharedParams) {
        self.stop(params);
        #[cfg(target_os = "linux")]
        {
            self.virtual_mic = None;
        }
    }

    pub fn is_running(&self) -> bool {
        self.active.is_some()
    }

    pub fn stream_info(&self) -> Option<&StreamInfo> {
        self.active.as_ref().map(|a| match a {
            ActiveBackend::Cpal(s) => &s.info,
            #[cfg(target_os = "linux")]
            ActiveBackend::Pulse(s) => &s.info,
        })
    }

    pub fn list_devices(&mut self) -> (Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>) {
        #[cfg(target_os = "linux")]
        {
            if let Some(devices) = crate::pulse::list_devices() {
                self.use_pulse = true;
                return devices;
            }
            self.use_pulse = false;
        }

        (list_cpal_input_devices(), list_cpal_output_devices())
    }

    pub fn start(
        &mut self,
        input_device_id: &str,
        output_device_id: Option<&str>,
        monitor_device_id: Option<&str>,
        requested_buffer: u32,
        params: Arc<SharedParams>,
    ) -> Result<StreamInfo, String> {
        self.stop(&params);
        params.reset_telemetry();

        let output_device_id = output_device_id.filter(|s| !s.is_empty());
        let monitor_device_id = monitor_device_id.filter(|s| !s.is_empty());

        if output_device_id.is_none() && monitor_device_id.is_none() {
            return Err("Select an Output Device or a Monitor Output Device first.".to_string());
        }

        #[cfg(target_os = "linux")]
        if self.use_pulse {
            let pulse_active = crate::pulse::start_streams(
                input_device_id,
                output_device_id,
                monitor_device_id,
                requested_buffer,
                params,
            )?;
            let info = pulse_active.info.clone();
            self.active = Some(ActiveBackend::Pulse(pulse_active));
            return Ok(info);
        }

        let host = cpal::default_host();

        let input_dev = find_input_device(&host, input_device_id)
            .ok_or_else(|| format!("Input device not found: {input_device_id}"))?;

        let Some(out_id) = output_device_id else {
            let mon_id = monitor_device_id.ok_or_else(|| {
                "Select an Output Device or a Monitor Output Device first.".to_string()
            })?;
            let monitor_dev = find_output_device(&host, mon_id)
                .ok_or_else(|| format!("Monitor output device not found: {mon_id}"))?;
            let (in_supported, mon_supported) = select_device_configs(&input_dev, &monitor_dev)?;
            let input_rate = in_supported.sample_rate().0;
            let mon_rate = mon_supported.sample_rate().0;

            let (input_stream, monitor_stream) = match build_monitor_only_pair(
                &input_dev,
                &in_supported,
                &monitor_dev,
                &mon_supported,
                Some(requested_buffer),
                requested_buffer,
                Arc::clone(&params),
            ) {
                Ok(pair) => pair,
                Err(first_err) => build_monitor_only_pair(
                    &input_dev,
                    &in_supported,
                    &monitor_dev,
                    &mon_supported,
                    None,
                    requested_buffer,
                    Arc::clone(&params),
                )
                .map_err(|fallback_err| {
                    format!("{first_err} (default buffer fallback also failed: {fallback_err})")
                })?,
            };

            input_stream
                .play()
                .map_err(|e| format!("Failed to start input stream: {e}"))?;
            monitor_stream
                .play()
                .map_err(|e| format!("Failed to start monitor stream: {e}"))?;

            let info = StreamInfo {
                input_rate,
                output_rate: mon_rate,
                input_channels: in_supported.channels(),
                output_channels: mon_supported.channels(),
                buffer_frames: requested_buffer,
                resampled: input_rate != mon_rate,
                monitor: MonitorState::Active {
                    rate: mon_rate,
                    channels: mon_supported.channels(),
                    resampled: input_rate != mon_rate,
                },
                monitor_warning: None,
            };

            self.active = Some(ActiveBackend::Cpal(ActiveStreams {
                _input: input_stream,
                _output: None,
                _monitor: Some(monitor_stream),
                info: info.clone(),
            }));

            return Ok(info);
        };

        let output_dev = find_output_device(&host, out_id)
            .ok_or_else(|| format!("Output device not found: {out_id}"))?;

        let (in_supported, out_supported) = select_device_configs(&input_dev, &output_dev)?;
        let input_rate = in_supported.sample_rate().0;
        let output_rate = out_supported.sample_rate().0;

        let monitor_target = match monitor_device_id {
            Some(name) if name == out_id => MonitorTarget::SameAsOutput,
            Some(name) => MonitorTarget::Device(name),
            None => MonitorTarget::Disabled,
        };

        let (
            input_stream,
            output_stream,
            mut monitor_stream,
            mut monitor_state,
            mut monitor_warning,
        ) = match build_all_streams(
            &host,
            &input_dev,
            &in_supported,
            &output_dev,
            &out_supported,
            monitor_target,
            Some(requested_buffer),
            requested_buffer,
            Arc::clone(&params),
        ) {
            Ok(bundle) => bundle,
            Err(first_err) => build_all_streams(
                &host,
                &input_dev,
                &in_supported,
                &output_dev,
                &out_supported,
                monitor_target,
                None,
                requested_buffer,
                Arc::clone(&params),
            )
            .map_err(|fallback_err| {
                format!("{first_err} (default buffer fallback also failed: {fallback_err})")
            })?,
        };

        input_stream
            .play()
            .map_err(|e| format!("Failed to start input stream: {e}"))?;
        output_stream
            .play()
            .map_err(|e| format!("Failed to start output stream: {e}"))?;

        if let Some(ref mon_stream) = monitor_stream
            && let Err(err) = mon_stream.play()
        {
            monitor_stream = None;
            monitor_state = MonitorState::Failed;
            monitor_warning = Some(format!("Monitor stream failed to start: {err}"));
        }

        let info = StreamInfo {
            input_rate,
            output_rate,
            input_channels: in_supported.channels(),
            output_channels: out_supported.channels(),
            buffer_frames: requested_buffer,
            resampled: input_rate != output_rate,
            monitor: monitor_state,
            monitor_warning,
        };

        self.active = Some(ActiveBackend::Cpal(ActiveStreams {
            _input: input_stream,
            _output: Some(output_stream),
            _monitor: monitor_stream,
            info: info.clone(),
        }));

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

#[cfg(target_os = "linux")]
fn is_alsa_virtual_noise(name: &str) -> bool {
    matches!(
        name,
        "null" | "lavrate" | "samplerate" | "speexrate" | "speex" | "upmix" | "vdownmix" | "oss"
    ) || name.starts_with("usbstream:")
        || name.starts_with("surround")
        || name.starts_with("iec958:")
        || name.starts_with("front:")
        || name.starts_with("dmix:")
        || name.starts_with("dsnoop:")
}

#[cfg(not(target_os = "linux"))]
fn is_alsa_virtual_noise(_name: &str) -> bool {
    false
}

fn list_cpal_input_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());

    let mut list = Vec::new();
    if let Ok(devices) = host.input_devices() {
        for dev in devices {
            if let Ok(name) = dev.name() {
                if is_alsa_virtual_noise(&name) {
                    continue;
                }
                let is_default = default_name.as_deref() == Some(name.as_str());
                let info = AudioDeviceInfo {
                    id: name.clone(),
                    label: name,
                    is_default,
                };
                if is_virtual_loopback_input(&info) {
                    continue;
                }
                list.push(info);
            }
        }
    }
    list.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.label.cmp(&b.label))
    });
    list
}

fn list_cpal_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_output_device().and_then(|d| d.name().ok());

    let mut list = Vec::new();
    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            if let Ok(name) = dev.name() {
                if is_alsa_virtual_noise(&name) {
                    continue;
                }
                let is_default = default_name.as_deref() == Some(name.as_str());
                let info = AudioDeviceInfo {
                    id: name.clone(),
                    label: name,
                    is_default,
                };
                if is_virtual_loopback_input(&info) {
                    continue;
                }
                list.push(info);
            }
        }
    }
    list.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.label.cmp(&b.label))
    });
    list
}

#[derive(Clone, Copy)]
enum MonitorTarget<'a> {
    Disabled,
    SameAsOutput,
    Device(&'a str),
}

type StreamBundle = (
    Stream,
    Stream,
    Option<Stream>,
    MonitorState,
    Option<String>,
);

#[allow(clippy::too_many_arguments)]
fn build_all_streams(
    host: &cpal::Host,
    input_dev: &Device,
    in_supported: &SupportedStreamConfig,
    output_dev: &Device,
    out_supported: &SupportedStreamConfig,
    monitor_target: MonitorTarget<'_>,
    fixed_buffer: Option<u32>,
    requested_buffer: u32,
    params: Arc<SharedParams>,
) -> Result<StreamBundle, String> {
    let in_config = make_stream_config(in_supported, fixed_buffer);
    let out_config = make_stream_config(out_supported, fixed_buffer);
    let output_rate = out_config.sample_rate.0;

    let (monitor_stream, monitor_prod, monitor_state, monitor_warning) = match monitor_target {
        MonitorTarget::Disabled => (None, None, MonitorState::Disabled, None),
        MonitorTarget::SameAsOutput => (None, None, MonitorState::SameAsOutput, None),
        MonitorTarget::Device(mon_name) => {
            match open_monitor_stream(
                host,
                mon_name,
                output_rate,
                fixed_buffer,
                requested_buffer,
                Arc::clone(&params),
            ) {
                Ok((stream, prod, state)) => (Some(stream), Some(prod), state, None),
                Err(err) => (None, None, MonitorState::Failed, Some(err)),
            }
        }
    };

    let (input_stream, output_stream) = build_stream_pair(
        input_dev,
        in_supported.sample_format(),
        &in_config,
        output_dev,
        out_supported.sample_format(),
        &out_config,
        requested_buffer,
        monitor_prod,
        params,
    )?;

    Ok((
        input_stream,
        output_stream,
        monitor_stream,
        monitor_state,
        monitor_warning,
    ))
}

fn open_monitor_stream(
    host: &cpal::Host,
    monitor_device_name: &str,
    source_rate: u32,
    fixed_buffer: Option<u32>,
    requested_buffer: u32,
    params: Arc<SharedParams>,
) -> Result<(Stream, HeapProd<f32>, MonitorState), String> {
    let monitor_dev = find_output_device(host, monitor_device_name)
        .ok_or_else(|| format!("Monitor output device not found: {monitor_device_name}"))?;
    let mon_supported = select_monitor_config(&monitor_dev, source_rate)?;
    let mon_rate = mon_supported.sample_rate().0;
    let mon_channels = mon_supported.channels();

    let target_latency = (requested_buffer as usize).saturating_mul(2).max(256);
    let rb_capacity = (target_latency * 4).max(2048);

    let try_build = |buf_opt: Option<u32>| -> Result<(Stream, HeapProd<f32>), String> {
        let mon_config = make_stream_config(&mon_supported, buf_opt);
        let rb = HeapRb::<f32>::new(rb_capacity);
        let (prod, cons) = rb.split();
        let stream = dispatch_monitor_stream(
            &monitor_dev,
            mon_supported.sample_format(),
            &mon_config,
            cons,
            None,
            Arc::clone(&params),
            source_rate,
            mon_rate,
            target_latency,
        )?;
        Ok((stream, prod))
    };

    let (stream, prod) = match try_build(fixed_buffer) {
        Ok(res) => res,
        Err(_) if fixed_buffer.is_some() => try_build(None)?,
        Err(err) => return Err(err),
    };

    let state = MonitorState::Active {
        rate: mon_rate,
        channels: mon_channels,
        resampled: source_rate != mon_rate,
    };

    Ok((stream, prod, state))
}

#[allow(clippy::too_many_arguments)]
fn build_monitor_only_pair(
    input_dev: &Device,
    in_supported: &SupportedStreamConfig,
    monitor_dev: &Device,
    mon_supported: &SupportedStreamConfig,
    fixed_buffer: Option<u32>,
    requested_buffer: u32,
    params: Arc<SharedParams>,
) -> Result<(Stream, Stream), String> {
    let in_config = make_stream_config(in_supported, fixed_buffer);
    let mon_config = make_stream_config(mon_supported, fixed_buffer);
    let input_rate = in_config.sample_rate.0;
    let mon_rate = mon_config.sample_rate.0;

    let target_latency = (requested_buffer as usize).saturating_mul(2).max(256);
    let rb_capacity = (target_latency * 4).max(2048);

    let rb = HeapRb::<f32>::new(rb_capacity);
    let (prod, cons) = rb.split();

    let input_stream = dispatch_input_stream(
        input_dev,
        in_supported.sample_format(),
        &in_config,
        prod,
        Arc::clone(&params),
    )?;

    let monitor_stream = dispatch_monitor_stream(
        monitor_dev,
        mon_supported.sample_format(),
        &mon_config,
        cons,
        Some(DspChain::new(mon_rate as f32)),
        params,
        input_rate,
        mon_rate,
        target_latency,
    )?;

    Ok((input_stream, monitor_stream))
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
    monitor_prod: Option<HeapProd<f32>>,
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
        monitor_prod,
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

fn select_monitor_config(
    monitor_dev: &Device,
    preferred_rate: u32,
) -> Result<SupportedStreamConfig, String> {
    if let Some(cfg) = find_config_for_rate(monitor_dev, false, SampleRate(preferred_rate)) {
        return Ok(cfg);
    }
    monitor_dev
        .default_output_config()
        .map_err(|e| format!("Could not query monitor output config: {e}"))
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
    monitor_prod: Option<HeapProd<f32>>,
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
            monitor_prod,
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
            monitor_prod,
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
            monitor_prod,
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
            monitor_prod,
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
            monitor_prod,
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
    mut monitor_prod: Option<HeapProd<f32>>,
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

                    if let Some(ref mut mon_prod) = monitor_prod {
                        let _ = mon_prod.try_push(processed);
                    }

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

#[allow(clippy::too_many_arguments)]
fn dispatch_monitor_stream(
    device: &Device,
    format: SampleFormat,
    config: &StreamConfig,
    cons: HeapCons<f32>,
    dsp: Option<DspChain>,
    params: Arc<SharedParams>,
    source_rate: u32,
    monitor_rate: u32,
    target_latency: usize,
) -> Result<Stream, String> {
    match format {
        SampleFormat::F32 => build_typed_monitor::<f32>(
            device,
            config,
            cons,
            dsp,
            params,
            source_rate,
            monitor_rate,
            target_latency,
        ),
        SampleFormat::I16 => build_typed_monitor::<i16>(
            device,
            config,
            cons,
            dsp,
            params,
            source_rate,
            monitor_rate,
            target_latency,
        ),
        SampleFormat::U16 => build_typed_monitor::<u16>(
            device,
            config,
            cons,
            dsp,
            params,
            source_rate,
            monitor_rate,
            target_latency,
        ),
        SampleFormat::I32 => build_typed_monitor::<i32>(
            device,
            config,
            cons,
            dsp,
            params,
            source_rate,
            monitor_rate,
            target_latency,
        ),
        SampleFormat::F64 => build_typed_monitor::<f64>(
            device,
            config,
            cons,
            dsp,
            params,
            source_rate,
            monitor_rate,
            target_latency,
        ),
        other => Err(format!("Unsupported monitor sample format: {other:?}")),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_typed_monitor<T>(
    device: &Device,
    config: &StreamConfig,
    mut cons: HeapCons<f32>,
    mut dsp: Option<DspChain>,
    params: Arc<SharedParams>,
    source_rate: u32,
    monitor_rate: u32,
    target_latency: usize,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = (config.channels as usize).max(1);
    let ratio = (source_rate as f64) / (monitor_rate as f64);
    let same_rate = source_rate == monitor_rate;
    let high_water = target_latency.saturating_mul(3);
    let fade_step = 1.0 / (monitor_rate as f32 * 0.005).max(1.0);
    let is_primary_dsp = dsp.is_some();

    let err_params = Arc::clone(&params);

    let mut frac_pos: f64 = 0.0;
    let mut prev_in: f32 = 0.0;
    let mut curr_in: f32 = 0.0;
    let mut last_valid: f32 = 0.0;
    let mut monitor_fade: f32 = if params.monitor_enabled.load(Ordering::Relaxed) {
        1.0
    } else {
        0.0
    };
    let mut smoothed_gain = db_to_linear(params.monitor_gain_db.load().clamp(-36.0, 12.0));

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

                let enabled = params.monitor_enabled.load(Ordering::Relaxed);
                let target_gain = db_to_linear(params.monitor_gain_db.load().clamp(-36.0, 12.0));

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
                                if is_primary_dsp {
                                    params.underruns.fetch_add(1, Ordering::Relaxed);
                                }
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
                                    if is_primary_dsp {
                                        params.underruns.fetch_add(1, Ordering::Relaxed);
                                    }
                                    curr_in *= 0.95;
                                    last_valid = curr_in;
                                    break;
                                }
                            }
                        }
                        let t = frac_pos as f32;
                        prev_in + (curr_in - prev_in) * t
                    };

                    let processed = if let Some(ref mut chain) = dsp {
                        let p = chain.process_sample(raw_sample, &params);
                        sum_sq += p * p;
                        let abs = p.abs();
                        if abs > peak {
                            peak = abs;
                        }
                        frames += 1;
                        p
                    } else {
                        raw_sample
                    };

                    if enabled {
                        monitor_fade = (monitor_fade + fade_step).min(1.0);
                    } else {
                        monitor_fade = (monitor_fade - fade_step).max(0.0);
                    }

                    smoothed_gain += 0.005 * (target_gain - smoothed_gain);
                    let mon_sample = if monitor_fade > 0.0 {
                        soft_limit(processed * smoothed_gain) * monitor_fade
                    } else {
                        0.0
                    };

                    let out_sample = T::from_sample(mon_sample);
                    for slot in frame.iter_mut() {
                        *slot = out_sample;
                    }
                }

                if is_primary_dsp && frames > 0 {
                    let rms = (sum_sq / frames as f32).sqrt();
                    params.output_rms.store(rms);
                    params.output_peak.store(peak);
                }
            },
            move |_| {
                if is_primary_dsp {
                    err_params.stream_error.store(true, Ordering::Relaxed);
                } else {
                    err_params
                        .monitor_stream_error
                        .store(true, Ordering::Relaxed);
                }
            },
            None,
        )
        .map_err(|e| format!("Failed to open monitor output stream: {e}"))
}
