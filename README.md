# VoiceRust

A cross-platform, low-latency, real-time voice changer desktop application written in pure Rust. Routes audio from a physical microphone through a lock-free DSP pipeline to a virtual audio device (such as VB-Cable on Windows, PipeWire/PulseAudio virtual sinks on Linux, or BlackHole on macOS).

## Features

- **Strict Real-Time Audio Safety**: Zero heap allocations, zero mutex locks, and zero blocking calls inside `cpal` audio callbacks.
- **Lock-Free Pipeline**:
  - `ringbuf` SPSC ring buffer between capture and playback callbacks with overrun, underrun, and clock-drift protection.
  - Atomic parameter sharing (`AtomicBool` / `AtomicU32`) for live slider updates without audio glitches.
  - Automatic channel count handling (mono/stereo/multi-channel), multi-sample-format support (`f32`, `i16`, `u16`, `i32`, `f64`), and sample-rate matching with lock-free linear resampling fallback.
- **Pure Rust DSP Effect Rack**:
  - **Noise Gate** — Threshold (dB), attack, release, and hysteresis.
  - **Pitch Shifter** — Time-domain dual overlapping Hann-windowed delay line with cubic Hermite interpolation (`-12` to `+12` semitones) and wet/dry mix.
  - **Robot / Ring Modulator** — Sine carrier (`20–500 Hz`) and wet/dry mix.
  - **Radio / Walkie-Talkie** — Cascaded biquad bandpass filter (`100–1000 Hz` low cut, `1500–6000 Hz` high cut) with gain-compensated `tanh` soft-clipping distortion.
  - **Bitcrusher** — Bit depth reduction (`2–16 bit`) and sample-rate decimation (`1x–32x`).
  - **Reverb / Echo** — Schroeder reverb (4 damped comb filters + 2 allpass filters) with room size, damping, and wet/dry mix.
- **Instant Voice Presets**: `Clean`, `Chipmunk`, `Demon`, `Robot`, `Walkie-Talkie`, `Cave`, `Retro 8-Bit`.
- **Native Dark-Mode UI (`eframe` / `egui`)**:
  - Input/Output device dropdowns and configurable buffer size (`128`–`1024` frames).
  - Real-time Input & Output RMS/Peak level meters.
  - Clickless Master Bypass toggle and Input Gain / Output Volume controls.

## Project Structure

```text
voicerust/
├── Cargo.toml
├── LICENSE
├── README.md
└── src/
    ├── main.rs    # Application entry point
    ├── state.rs   # Lock-free shared audio parameters, telemetry & presets
    ├── dsp.rs     # Pure Rust DSP effects & biquad filters
    ├── audio.rs   # cpal stream management & ringbuf pipeline
    └── ui.rs      # eframe/egui dark-mode interface
```

## Prerequisites

- **Rust** (latest stable, edition 2024)
- **Linux**: ALSA development libraries (`alsa-lib` on Arch, `libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora)
- **Windows / macOS**: No extra system libraries required

## Build & Run

```bash
# Development check
cargo check

# Optimized release build
cargo build --release

# Run the application
./target/release/voicerust
```

## Virtual Audio Device Setup

Select your physical microphone as **Input Device** and your virtual audio device as **Output Device**, then select the virtual device's microphone/monitor endpoint in Discord, OBS, Zoom, or games.

### Linux (PipeWire / PulseAudio)

Create a virtual sink (exposes a monitor source you can pick as your microphone in other apps):

```bash
pactl load-module module-null-sink \
  sink_name=VoiceRustSink \
  sink_properties=device.description=VoiceRust_Virtual_Mic
```

To remove it later:

```bash
pactl unload-module module-null-sink
```

### Windows

1. Install [VB-Cable](https://vb-audio.com/Cable/).
2. In VoiceRust, set **Output Device** to `CABLE Input (VB-Audio Virtual Cable)`.
3. In your target app (Discord, OBS, etc.), set the microphone input to `CABLE Output (VB-Audio Virtual Cable)`.

### macOS

1. Install [BlackHole 2ch](https://existential.audio/blackhole/).
2. In VoiceRust, set **Output Device** to `BlackHole 2ch`.
3. In your target app, set the microphone input to `BlackHole 2ch`.

## License

MIT — see [LICENSE](LICENSE).
