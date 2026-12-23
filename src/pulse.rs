#![cfg(target_os = "linux")]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{self, null, null_mut};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::audio::{AudioDeviceInfo, MonitorState, StreamInfo, is_virtual_loopback_input};
use crate::dsp::{DspChain, db_to_linear, soft_limit};
use crate::state::SharedParams;

pub const VIRTUAL_SINK_ID: &str = "VoiceRust_Sink";
pub const VIRTUAL_MIC_ID: &str = "VoiceRust_Mic";

const PA_CHANNELS_MAX: usize = 32;
const PA_INVALID_INDEX: u32 = u32::MAX;

#[cfg(target_endian = "little")]
const PA_SAMPLE_FLOAT32NE: c_int = 5;
#[cfg(target_endian = "big")]
const PA_SAMPLE_FLOAT32NE: c_int = 6;

const PA_CONTEXT_NOAUTOSPAWN: u32 = 0x0001;

const PA_CONTEXT_READY: c_int = 4;
const PA_CONTEXT_FAILED: c_int = 5;
const PA_CONTEXT_TERMINATED: c_int = 6;

const PA_STREAM_READY: c_int = 2;
const PA_STREAM_FAILED: c_int = 3;
const PA_STREAM_TERMINATED: c_int = 4;

const PA_OPERATION_RUNNING: c_int = 0;

const PA_STREAM_ADJUST_LATENCY: u32 = 0x2000;
const PA_SEEK_RELATIVE: c_int = 0;

#[repr(C)]
struct PaThreadedMainloop {
    _private: [u8; 0],
}

#[repr(C)]
struct PaMainloopApi {
    _private: [u8; 0],
}

#[repr(C)]
struct PaContext {
    _private: [u8; 0],
}

#[repr(C)]
struct PaStream {
    _private: [u8; 0],
}

#[repr(C)]
struct PaOperation {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PaSampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PaChannelMap {
    channels: u8,
    map: [c_int; PA_CHANNELS_MAX],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PaCVolume {
    channels: u8,
    values: [u32; PA_CHANNELS_MAX],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PaBufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

#[repr(C)]
struct PaSinkInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample_spec: PaSampleSpec,
}

#[repr(C)]
struct PaSourceInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample_spec: PaSampleSpec,
    channel_map: PaChannelMap,
    owner_module: u32,
    volume: PaCVolume,
    mute: c_int,
    monitor_of_sink: u32,
    monitor_of_sink_name: *const c_char,
}

#[repr(C)]
struct PaServerInfo {
    user_name: *const c_char,
    host_name: *const c_char,
    server_version: *const c_char,
    server_name: *const c_char,
    sample_spec: PaSampleSpec,
    default_sink_name: *const c_char,
    default_source_name: *const c_char,
    cookie: u32,
    channel_map: PaChannelMap,
}

type PaContextNotifyCb = Option<unsafe extern "C" fn(*mut PaContext, *mut c_void)>;
type PaStreamNotifyCb = Option<unsafe extern "C" fn(*mut PaStream, *mut c_void)>;
type PaStreamRequestCb = Option<unsafe extern "C" fn(*mut PaStream, usize, *mut c_void)>;
type PaFreeCb = Option<unsafe extern "C" fn(*mut c_void)>;
type PaSinkInfoCb =
    Option<unsafe extern "C" fn(*mut PaContext, *const PaSinkInfo, c_int, *mut c_void)>;
type PaSourceInfoCb =
    Option<unsafe extern "C" fn(*mut PaContext, *const PaSourceInfo, c_int, *mut c_void)>;
type PaServerInfoCb = Option<unsafe extern "C" fn(*mut PaContext, *const PaServerInfo, *mut c_void)>;
type PaContextIndexCb = Option<unsafe extern "C" fn(*mut PaContext, u32, *mut c_void)>;
type PaContextSuccessCb = Option<unsafe extern "C" fn(*mut PaContext, c_int, *mut c_void)>;

#[link(name = "pulse")]
unsafe extern "C" {
    fn pa_threaded_mainloop_new() -> *mut PaThreadedMainloop;
    fn pa_threaded_mainloop_free(m: *mut PaThreadedMainloop);
    fn pa_threaded_mainloop_start(m: *mut PaThreadedMainloop) -> c_int;
    fn pa_threaded_mainloop_stop(m: *mut PaThreadedMainloop);
    fn pa_threaded_mainloop_lock(m: *mut PaThreadedMainloop);
    fn pa_threaded_mainloop_unlock(m: *mut PaThreadedMainloop);
    fn pa_threaded_mainloop_wait(m: *mut PaThreadedMainloop);
    fn pa_threaded_mainloop_signal(m: *mut PaThreadedMainloop, wait_for_accept: c_int);
    fn pa_threaded_mainloop_get_api(m: *mut PaThreadedMainloop) -> *mut PaMainloopApi;

    fn pa_context_new(mainloop: *mut PaMainloopApi, name: *const c_char) -> *mut PaContext;
    fn pa_context_unref(c: *mut PaContext);
    fn pa_context_set_state_callback(
        c: *mut PaContext,
        cb: PaContextNotifyCb,
        userdata: *mut c_void,
    );
    fn pa_context_connect(
        c: *mut PaContext,
        server: *const c_char,
        flags: u32,
        api: *const c_void,
    ) -> c_int;
    fn pa_context_disconnect(c: *mut PaContext);
    fn pa_context_get_state(c: *const PaContext) -> c_int;
    fn pa_context_errno(c: *const PaContext) -> c_int;

    fn pa_context_get_server_info(
        c: *mut PaContext,
        cb: PaServerInfoCb,
        userdata: *mut c_void,
    ) -> *mut PaOperation;
    fn pa_context_get_source_info_list(
        c: *mut PaContext,
        cb: PaSourceInfoCb,
        userdata: *mut c_void,
    ) -> *mut PaOperation;
    fn pa_context_get_sink_info_list(
        c: *mut PaContext,
        cb: PaSinkInfoCb,
        userdata: *mut c_void,
    ) -> *mut PaOperation;
    fn pa_context_load_module(
        c: *mut PaContext,
        name: *const c_char,
        argument: *const c_char,
        cb: PaContextIndexCb,
        userdata: *mut c_void,
    ) -> *mut PaOperation;
    fn pa_context_unload_module(
        c: *mut PaContext,
        idx: u32,
        cb: PaContextSuccessCb,
        userdata: *mut c_void,
    ) -> *mut PaOperation;

    fn pa_operation_unref(o: *mut PaOperation);
    fn pa_operation_get_state(o: *const PaOperation) -> c_int;

    fn pa_stream_new(
        c: *mut PaContext,
        name: *const c_char,
        ss: *const PaSampleSpec,
        map: *const PaChannelMap,
    ) -> *mut PaStream;
    fn pa_stream_unref(s: *mut PaStream);
    fn pa_stream_get_state(p: *const PaStream) -> c_int;
    fn pa_stream_connect_playback(
        s: *mut PaStream,
        dev: *const c_char,
        attr: *const PaBufferAttr,
        flags: u32,
        volume: *const PaCVolume,
        sync_stream: *mut PaStream,
    ) -> c_int;
    fn pa_stream_connect_record(
        s: *mut PaStream,
        dev: *const c_char,
        attr: *const PaBufferAttr,
        flags: u32,
    ) -> c_int;
    fn pa_stream_disconnect(s: *mut PaStream) -> c_int;
    fn pa_stream_begin_write(
        p: *mut PaStream,
        data: *mut *mut c_void,
        nbytes: *mut usize,
    ) -> c_int;
    fn pa_stream_cancel_write(p: *mut PaStream) -> c_int;
    fn pa_stream_write(
        p: *mut PaStream,
        data: *const c_void,
        nbytes: usize,
        free_cb: PaFreeCb,
        offset: i64,
        seek: c_int,
    ) -> c_int;
    fn pa_stream_peek(p: *mut PaStream, data: *mut *const c_void, nbytes: *mut usize) -> c_int;
    fn pa_stream_drop(p: *mut PaStream) -> c_int;
    fn pa_stream_set_state_callback(
        s: *mut PaStream,
        cb: PaStreamNotifyCb,
        userdata: *mut c_void,
    );
    fn pa_stream_set_write_callback(
        p: *mut PaStream,
        cb: PaStreamRequestCb,
        userdata: *mut c_void,
    );
    fn pa_stream_set_read_callback(
        p: *mut PaStream,
        cb: PaStreamRequestCb,
        userdata: *mut c_void,
    );

    fn pa_strerror(error: c_int) -> *const c_char;
}

fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

fn pa_error_string(ctx: *const PaContext) -> String {
    let err = unsafe { pa_context_errno(ctx) };
    let msg = cstr_to_string(unsafe { pa_strerror(err) });
    if msg.is_empty() {
        format!("PulseAudio error code {err}")
    } else {
        msg
    }
}

unsafe extern "C" fn context_state_signal_cb(_c: *mut PaContext, userdata: *mut c_void) {
    if !userdata.is_null() {
        unsafe { pa_threaded_mainloop_signal(userdata as *mut PaThreadedMainloop, 0) };
    }
}

unsafe extern "C" fn stream_state_signal_cb(_s: *mut PaStream, userdata: *mut c_void) {
    if !userdata.is_null() {
        unsafe { pa_threaded_mainloop_signal(userdata as *mut PaThreadedMainloop, 0) };
    }
}

struct PulseSession {
    ml: *mut PaThreadedMainloop,
    ctx: *mut PaContext,
}

impl PulseSession {
    fn connect() -> Result<Self, String> {
        let ml = unsafe { pa_threaded_mainloop_new() };
        if ml.is_null() {
            return Err("Failed to allocate PulseAudio threaded mainloop".to_string());
        }

        let api = unsafe { pa_threaded_mainloop_get_api(ml) };
        let app_name = c"VoiceRust";
        let ctx = unsafe { pa_context_new(api, app_name.as_ptr()) };
        if ctx.is_null() {
            unsafe { pa_threaded_mainloop_free(ml) };
            return Err("Failed to allocate PulseAudio context".to_string());
        }

        unsafe {
            pa_context_set_state_callback(ctx, Some(context_state_signal_cb), ml as *mut c_void);
        }

        if unsafe { pa_threaded_mainloop_start(ml) } < 0 {
            unsafe {
                pa_context_set_state_callback(ctx, None, null_mut());
                pa_context_unref(ctx);
                pa_threaded_mainloop_free(ml);
            }
            return Err("Failed to start PulseAudio mainloop thread".to_string());
        }

        unsafe { pa_threaded_mainloop_lock(ml) };

        if unsafe { pa_context_connect(ctx, null(), PA_CONTEXT_NOAUTOSPAWN, null()) } < 0 {
            let err = pa_error_string(ctx);
            unsafe {
                pa_context_set_state_callback(ctx, None, null_mut());
                pa_context_unref(ctx);
                pa_threaded_mainloop_unlock(ml);
                pa_threaded_mainloop_stop(ml);
                pa_threaded_mainloop_free(ml);
            }
            return Err(format!("Could not connect to PipeWire/PulseAudio: {err}"));
        }

        loop {
            let state = unsafe { pa_context_get_state(ctx) };
            match state {
                PA_CONTEXT_READY => break,
                PA_CONTEXT_FAILED | PA_CONTEXT_TERMINATED => {
                    let err = pa_error_string(ctx);
                    unsafe {
                        pa_context_set_state_callback(ctx, None, null_mut());
                        pa_context_disconnect(ctx);
                        pa_context_unref(ctx);
                        pa_threaded_mainloop_unlock(ml);
                        pa_threaded_mainloop_stop(ml);
                        pa_threaded_mainloop_free(ml);
                    }
                    return Err(format!("PipeWire/PulseAudio connection failed: {err}"));
                }
                _ => unsafe { pa_threaded_mainloop_wait(ml) },
            }
        }

        unsafe { pa_threaded_mainloop_unlock(ml) };

        Ok(Self { ml, ctx })
    }

    fn wait_op(&self, op: *mut PaOperation) {
        if op.is_null() {
            return;
        }
        while unsafe { pa_operation_get_state(op) } == PA_OPERATION_RUNNING {
            unsafe { pa_threaded_mainloop_wait(self.ml) };
        }
        unsafe { pa_operation_unref(op) };
    }

    fn query_server_info(&self) -> ServerDefaults {
        struct QueryState {
            ml: *mut PaThreadedMainloop,
            defaults: ServerDefaults,
        }

        unsafe extern "C" fn cb(
            _c: *mut PaContext,
            info: *const PaServerInfo,
            userdata: *mut c_void,
        ) {
            let state = unsafe { &mut *(userdata as *mut QueryState) };
            if !info.is_null() {
                let info = unsafe { &*info };
                state.defaults.default_sink = cstr_to_string(info.default_sink_name);
                state.defaults.default_source = cstr_to_string(info.default_source_name);
                if info.sample_spec.rate > 0 {
                    state.defaults.sample_rate = info.sample_spec.rate;
                }
            }
            unsafe { pa_threaded_mainloop_signal(state.ml, 0) };
        }

        let mut state = QueryState {
            ml: self.ml,
            defaults: ServerDefaults {
                default_sink: String::new(),
                default_source: String::new(),
                sample_rate: 48_000,
            },
        };

        unsafe { pa_threaded_mainloop_lock(self.ml) };
        let op = unsafe {
            pa_context_get_server_info(self.ctx, Some(cb), &mut state as *mut QueryState as *mut _)
        };
        self.wait_op(op);
        unsafe { pa_threaded_mainloop_unlock(self.ml) };

        state.defaults
    }

    fn list_sources(&self, default_source: &str) -> Vec<AudioDeviceInfo> {
        struct ListState<'a> {
            ml: *mut PaThreadedMainloop,
            default_source: &'a str,
            items: Vec<AudioDeviceInfo>,
        }

        unsafe extern "C" fn cb(
            _c: *mut PaContext,
            info: *const PaSourceInfo,
            eol: c_int,
            userdata: *mut c_void,
        ) {
            let state = unsafe { &mut *(userdata as *mut ListState<'_>) };
            if eol != 0 || info.is_null() {
                unsafe { pa_threaded_mainloop_signal(state.ml, 0) };
                return;
            }
            let info = unsafe { &*info };
            if info.monitor_of_sink != PA_INVALID_INDEX {
                return;
            }
            let id = cstr_to_string(info.name);
            if id.is_empty() {
                return;
            }
            let desc = cstr_to_string(info.description);
            let label = if desc.is_empty() { id.clone() } else { desc };
            let is_default = id == state.default_source;
            state.items.push(AudioDeviceInfo {
                id,
                label,
                is_default,
            });
        }

        let mut state = ListState {
            ml: self.ml,
            default_source,
            items: Vec::new(),
        };

        unsafe { pa_threaded_mainloop_lock(self.ml) };
        let op = unsafe {
            pa_context_get_source_info_list(
                self.ctx,
                Some(cb),
                &mut state as *mut ListState<'_> as *mut _,
            )
        };
        self.wait_op(op);
        unsafe { pa_threaded_mainloop_unlock(self.ml) };

        state.items.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.label.cmp(&b.label))
        });
        state.items
    }

    fn list_sinks(&self, default_sink: &str) -> Vec<AudioDeviceInfo> {
        struct ListState<'a> {
            ml: *mut PaThreadedMainloop,
            default_sink: &'a str,
            items: Vec<AudioDeviceInfo>,
        }

        unsafe extern "C" fn cb(
            _c: *mut PaContext,
            info: *const PaSinkInfo,
            eol: c_int,
            userdata: *mut c_void,
        ) {
            let state = unsafe { &mut *(userdata as *mut ListState<'_>) };
            if eol != 0 || info.is_null() {
                unsafe { pa_threaded_mainloop_signal(state.ml, 0) };
                return;
            }
            let info = unsafe { &*info };
            let id = cstr_to_string(info.name);
            if id.is_empty() {
                return;
            }
            let desc = cstr_to_string(info.description);
            let label = if desc.is_empty() { id.clone() } else { desc };
            let is_default = id == state.default_sink;
            state.items.push(AudioDeviceInfo {
                id,
                label,
                is_default,
            });
        }

        let mut state = ListState {
            ml: self.ml,
            default_sink,
            items: Vec::new(),
        };

        unsafe { pa_threaded_mainloop_lock(self.ml) };
        let op = unsafe {
            pa_context_get_sink_info_list(
                self.ctx,
                Some(cb),
                &mut state as *mut ListState<'_> as *mut _,
            )
        };
        self.wait_op(op);
        unsafe { pa_threaded_mainloop_unlock(self.ml) };

        state.items.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.label.cmp(&b.label))
        });
        state.items
    }

    fn load_module(&self, name: &str, argument: &str) -> Result<u32, String> {
        struct LoadState {
            ml: *mut PaThreadedMainloop,
            idx: u32,
        }

        unsafe extern "C" fn cb(_c: *mut PaContext, idx: u32, userdata: *mut c_void) {
            let state = unsafe { &mut *(userdata as *mut LoadState) };
            state.idx = idx;
            unsafe { pa_threaded_mainloop_signal(state.ml, 0) };
        }

        let name_c = CString::new(name).map_err(|_| "Invalid module name".to_string())?;
        let arg_c = CString::new(argument).map_err(|_| "Invalid module argument".to_string())?;

        let mut state = LoadState {
            ml: self.ml,
            idx: PA_INVALID_INDEX,
        };

        unsafe { pa_threaded_mainloop_lock(self.ml) };
        let op = unsafe {
            pa_context_load_module(
                self.ctx,
                name_c.as_ptr(),
                arg_c.as_ptr(),
                Some(cb),
                &mut state as *mut LoadState as *mut _,
            )
        };
        self.wait_op(op);
        let err = if state.idx == PA_INVALID_INDEX {
            Some(pa_error_string(self.ctx))
        } else {
            None
        };
        unsafe { pa_threaded_mainloop_unlock(self.ml) };

        if let Some(msg) = err {
            Err(format!("Failed to load {name}: {msg}"))
        } else {
            Ok(state.idx)
        }
    }

    fn unload_module(&self, idx: u32) {
        struct UnloadState {
            ml: *mut PaThreadedMainloop,
        }

        unsafe extern "C" fn cb(_c: *mut PaContext, _success: c_int, userdata: *mut c_void) {
            let state = unsafe { &mut *(userdata as *mut UnloadState) };
            unsafe { pa_threaded_mainloop_signal(state.ml, 0) };
        }

        let mut state = UnloadState { ml: self.ml };

        unsafe { pa_threaded_mainloop_lock(self.ml) };
        let op = unsafe {
            pa_context_unload_module(
                self.ctx,
                idx,
                Some(cb),
                &mut state as *mut UnloadState as *mut _,
            )
        };
        self.wait_op(op);
        unsafe { pa_threaded_mainloop_unlock(self.ml) };
    }

    fn into_raw(self) -> (*mut PaThreadedMainloop, *mut PaContext) {
        let pair = (self.ml, self.ctx);
        std::mem::forget(self);
        pair
    }
}

impl Drop for PulseSession {
    fn drop(&mut self) {
        unsafe {
            pa_threaded_mainloop_lock(self.ml);
            pa_context_set_state_callback(self.ctx, None, null_mut());
            pa_context_disconnect(self.ctx);
            pa_context_unref(self.ctx);
            pa_threaded_mainloop_unlock(self.ml);
            pa_threaded_mainloop_stop(self.ml);
            pa_threaded_mainloop_free(self.ml);
        }
    }
}

struct ServerDefaults {
    default_sink: String,
    default_source: String,
    sample_rate: u32,
}

pub struct VirtualMicHandle {
    sink_module_idx: Option<u32>,
    source_module_idx: Option<u32>,
}

impl VirtualMicHandle {
    pub fn ensure() -> Result<Self, String> {
        let session = PulseSession::connect()?;
        let defaults = session.query_server_info();

        let existing_sinks = session.list_sinks(&defaults.default_sink);
        let has_sink = existing_sinks.iter().any(|s| s.id == VIRTUAL_SINK_ID);

        let sink_module_idx = if has_sink {
            None
        } else {
            let idx = session.load_module(
                "module-null-sink",
                "sink_name=VoiceRust_Sink sink_properties=device.description=VoiceRust_Virtual_Output",
            )?;
            for _ in 0..20 {
                if session
                    .list_sinks(&defaults.default_sink)
                    .iter()
                    .any(|s| s.id == VIRTUAL_SINK_ID)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Some(idx)
        };

        let existing_sources = session.list_sources(&defaults.default_source);
        let has_mic = existing_sources.iter().any(|s| s.id == VIRTUAL_MIC_ID);

        let source_module_idx = if has_mic {
            None
        } else {
            match session.load_module(
                "module-remap-source",
                "master=VoiceRust_Sink.monitor source_name=VoiceRust_Mic source_properties=device.description=VoiceRust_Virtual_Mic",
            ) {
                Ok(idx) => {
                    for _ in 0..20 {
                        if session
                            .list_sources(&defaults.default_source)
                            .iter()
                            .any(|s| s.id == VIRTUAL_MIC_ID)
                        {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(15));
                    }
                    Some(idx)
                }
                Err(err) => {
                    if let Some(s_idx) = sink_module_idx {
                        session.unload_module(s_idx);
                    }
                    return Err(err);
                }
            }
        };

        Ok(Self {
            sink_module_idx,
            source_module_idx,
        })
    }

    pub fn merge_from(&mut self, mut other: Self) {
        if let Some(idx) = other.sink_module_idx.take() {
            self.sink_module_idx = Some(idx);
        }
        if let Some(idx) = other.source_module_idx.take() {
            self.source_module_idx = Some(idx);
        }
    }

    pub fn unload(&mut self) {
        if self.source_module_idx.is_none() && self.sink_module_idx.is_none() {
            return;
        }
        if let Ok(session) = PulseSession::connect() {
            if let Some(idx) = self.source_module_idx.take() {
                session.unload_module(idx);
            }
            if let Some(idx) = self.sink_module_idx.take() {
                session.unload_module(idx);
            }
        } else {
            self.source_module_idx = None;
            self.sink_module_idx = None;
        }
    }
}

impl Drop for VirtualMicHandle {
    fn drop(&mut self) {
        self.unload();
    }
}

pub fn list_devices() -> Option<(Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>)> {
    let session = PulseSession::connect().ok()?;
    let defaults = session.query_server_info();
    let mut inputs = session.list_sources(&defaults.default_source);
    inputs.retain(|d| !is_virtual_loopback_input(d));
    let outputs = session.list_sinks(&defaults.default_sink);
    Some((inputs, outputs))
}

struct InputCallbackState {
    prod: HeapProd<f32>,
    params: Arc<SharedParams>,
    smoothed_gain: f32,
}

struct OutputCallbackState {
    cons: HeapCons<f32>,
    monitor_prod: Option<HeapProd<f32>>,
    dsp: DspChain,
    params: Arc<SharedParams>,
    target_latency: usize,
    high_water: usize,
    last_valid: f32,
}

struct MonitorCallbackState {
    cons: HeapCons<f32>,
    dsp: Option<DspChain>,
    params: Arc<SharedParams>,
    target_latency: usize,
    high_water: usize,
    last_valid: f32,
    monitor_fade: f32,
    fade_step: f32,
    smoothed_gain: f32,
}

unsafe extern "C" fn input_read_cb(
    stream: *mut PaStream,
    _nbytes: usize,
    userdata: *mut c_void,
) {
    let state = unsafe { &mut *(userdata as *mut InputCallbackState) };
    let target_gain = db_to_linear(state.params.input_gain_db.load().clamp(-24.0, 24.0));

    let mut sum_sq = 0.0_f32;
    let mut peak = 0.0_f32;
    let mut frames = 0_u32;

    loop {
        let mut data_ptr: *const c_void = null();
        let mut len: usize = 0;
        if unsafe { pa_stream_peek(stream, &mut data_ptr, &mut len) } < 0 {
            state.params.stream_error.store(true, Ordering::Relaxed);
            break;
        }
        if len == 0 {
            break;
        }
        if !data_ptr.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(data_ptr as *const u8, len) };
            for chunk in bytes.as_chunks::<4>().0 {
                let mono = f32::from_ne_bytes(*chunk);
                state.smoothed_gain += 0.005 * (target_gain - state.smoothed_gain);
                let sample = (mono * state.smoothed_gain).clamp(-4.0, 4.0);

                sum_sq += sample * sample;
                let abs = sample.abs();
                if abs > peak {
                    peak = abs;
                }
                frames += 1;

                if state.prod.try_push(sample).is_err() {
                    state.params.overruns.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        let _ = unsafe { pa_stream_drop(stream) };
    }

    if frames > 0 {
        let rms = (sum_sq / frames as f32).sqrt();
        state.params.input_rms.store(rms);
        state.params.input_peak.store(peak);
    }
}

unsafe extern "C" fn output_write_cb(
    stream: *mut PaStream,
    requested_bytes: usize,
    userdata: *mut c_void,
) {
    let state = unsafe { &mut *(userdata as *mut OutputCallbackState) };

    let occ = state.cons.occupied_len();
    if occ > state.high_water {
        let drop_count = occ - state.target_latency;
        for _ in 0..drop_count {
            if state.cons.try_pop().is_none() {
                break;
            }
        }
    }

    let mut remaining = requested_bytes;
    let mut sum_sq = 0.0_f32;
    let mut peak = 0.0_f32;
    let mut frames = 0_u32;

    while remaining >= 8 {
        let mut buf_ptr: *mut c_void = null_mut();
        let mut chunk_bytes = remaining;
        if unsafe { pa_stream_begin_write(stream, &mut buf_ptr, &mut chunk_bytes) } < 0
            || buf_ptr.is_null()
        {
            state.params.stream_error.store(true, Ordering::Relaxed);
            break;
        }
        let aligned_bytes = (chunk_bytes / 8) * 8;
        if aligned_bytes == 0 {
            let _ = unsafe { pa_stream_cancel_write(stream) };
            break;
        }

        let out_bytes =
            unsafe { std::slice::from_raw_parts_mut(buf_ptr as *mut u8, aligned_bytes) };
        for frame in out_bytes.as_chunks_mut::<8>().0 {
            let raw = match state.cons.try_pop() {
                Some(s) => {
                    state.last_valid = s;
                    s
                }
                None => {
                    state.params.underruns.fetch_add(1, Ordering::Relaxed);
                    state.last_valid *= 0.95;
                    state.last_valid
                }
            };

            let processed = state.dsp.process_sample(raw, &state.params);

            if let Some(ref mut mon_prod) = state.monitor_prod {
                let _ = mon_prod.try_push(processed);
            }

            sum_sq += processed * processed;
            let abs = processed.abs();
            if abs > peak {
                peak = abs;
            }
            frames += 1;

            let b = processed.to_ne_bytes();
            frame[0..4].copy_from_slice(&b);
            frame[4..8].copy_from_slice(&b);
        }

        if unsafe { pa_stream_write(stream, buf_ptr, aligned_bytes, None, 0, PA_SEEK_RELATIVE) }
            < 0
        {
            state.params.stream_error.store(true, Ordering::Relaxed);
            break;
        }

        remaining = remaining.saturating_sub(aligned_bytes);
    }

    if frames > 0 {
        let rms = (sum_sq / frames as f32).sqrt();
        state.params.output_rms.store(rms);
        state.params.output_peak.store(peak);
    }
}

unsafe extern "C" fn monitor_write_cb(
    stream: *mut PaStream,
    requested_bytes: usize,
    userdata: *mut c_void,
) {
    let state = unsafe { &mut *(userdata as *mut MonitorCallbackState) };

    let occ = state.cons.occupied_len();
    if occ > state.high_water {
        let drop_count = occ - state.target_latency;
        for _ in 0..drop_count {
            if state.cons.try_pop().is_none() {
                break;
            }
        }
    }

    let enabled = state.params.monitor_enabled.load(Ordering::Relaxed);
    let target_gain = db_to_linear(state.params.monitor_gain_db.load().clamp(-36.0, 12.0));
    let is_primary_dsp = state.dsp.is_some();

    let mut remaining = requested_bytes;
    let mut sum_sq = 0.0_f32;
    let mut peak = 0.0_f32;
    let mut frames = 0_u32;

    while remaining >= 8 {
        let mut buf_ptr: *mut c_void = null_mut();
        let mut chunk_bytes = remaining;
        if unsafe { pa_stream_begin_write(stream, &mut buf_ptr, &mut chunk_bytes) } < 0
            || buf_ptr.is_null()
        {
            if is_primary_dsp {
                state.params.stream_error.store(true, Ordering::Relaxed);
            } else {
                state
                    .params
                    .monitor_stream_error
                    .store(true, Ordering::Relaxed);
            }
            break;
        }
        let aligned_bytes = (chunk_bytes / 8) * 8;
        if aligned_bytes == 0 {
            let _ = unsafe { pa_stream_cancel_write(stream) };
            break;
        }

        let out_bytes =
            unsafe { std::slice::from_raw_parts_mut(buf_ptr as *mut u8, aligned_bytes) };
        for frame in out_bytes.as_chunks_mut::<8>().0 {
            let raw = match state.cons.try_pop() {
                Some(s) => {
                    state.last_valid = s;
                    s
                }
                None => {
                    if is_primary_dsp {
                        state.params.underruns.fetch_add(1, Ordering::Relaxed);
                    }
                    state.last_valid *= 0.95;
                    state.last_valid
                }
            };

            let processed = if let Some(ref mut dsp) = state.dsp {
                let p = dsp.process_sample(raw, &state.params);
                sum_sq += p * p;
                let abs = p.abs();
                if abs > peak {
                    peak = abs;
                }
                frames += 1;
                p
            } else {
                raw
            };

            if enabled {
                state.monitor_fade = (state.monitor_fade + state.fade_step).min(1.0);
            } else {
                state.monitor_fade = (state.monitor_fade - state.fade_step).max(0.0);
            }

            state.smoothed_gain += 0.005 * (target_gain - state.smoothed_gain);
            let mon_sample = if state.monitor_fade > 0.0 {
                soft_limit(processed * state.smoothed_gain) * state.monitor_fade
            } else {
                0.0
            };

            let b = mon_sample.to_ne_bytes();
            frame[0..4].copy_from_slice(&b);
            frame[4..8].copy_from_slice(&b);
        }

        if unsafe { pa_stream_write(stream, buf_ptr, aligned_bytes, None, 0, PA_SEEK_RELATIVE) }
            < 0
        {
            if is_primary_dsp {
                state.params.stream_error.store(true, Ordering::Relaxed);
            } else {
                state
                    .params
                    .monitor_stream_error
                    .store(true, Ordering::Relaxed);
            }
            break;
        }

        remaining = remaining.saturating_sub(aligned_bytes);
    }

    if is_primary_dsp && frames > 0 {
        let rms = (sum_sq / frames as f32).sqrt();
        state.params.output_rms.store(rms);
        state.params.output_peak.store(peak);
    }
}

unsafe extern "C" fn runtime_stream_error_cb(stream: *mut PaStream, userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let state = unsafe { pa_stream_get_state(stream) };
    if state == PA_STREAM_FAILED {
        let params = unsafe { &*(userdata as *const SharedParams) };
        params.stream_error.store(true, Ordering::Relaxed);
    }
}

unsafe extern "C" fn runtime_monitor_error_cb(stream: *mut PaStream, userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let state = unsafe { pa_stream_get_state(stream) };
    if state == PA_STREAM_FAILED {
        let params = unsafe { &*(userdata as *const SharedParams) };
        params.monitor_stream_error.store(true, Ordering::Relaxed);
    }
}

fn wait_stream_ready(
    ml: *mut PaThreadedMainloop,
    ctx: *mut PaContext,
    stream: *mut PaStream,
    label: &str,
) -> Result<(), String> {
    loop {
        let cs = unsafe { pa_context_get_state(ctx) };
        if cs == PA_CONTEXT_FAILED || cs == PA_CONTEXT_TERMINATED {
            let err = pa_error_string(ctx);
            return Err(format!("{label} stream aborted: {err}"));
        }
        let s = unsafe { pa_stream_get_state(stream) };
        match s {
            PA_STREAM_READY => return Ok(()),
            PA_STREAM_FAILED | PA_STREAM_TERMINATED => {
                let err = pa_error_string(ctx);
                return Err(format!("{label} stream failed: {err}"));
            }
            _ => unsafe { pa_threaded_mainloop_wait(ml) },
        }
    }
}

pub struct PulseActiveStreams {
    ml: *mut PaThreadedMainloop,
    ctx: *mut PaContext,
    input_stream: *mut PaStream,
    output_stream: *mut PaStream,
    monitor_stream: *mut PaStream,
    input_ctx: *mut InputCallbackState,
    output_ctx: *mut OutputCallbackState,
    monitor_ctx: *mut MonitorCallbackState,
    _params_keepalive: Arc<SharedParams>,
    pub info: StreamInfo,
}

impl Drop for PulseActiveStreams {
    fn drop(&mut self) {
        unsafe {
            pa_threaded_mainloop_lock(self.ml);

            for stream in [self.input_stream, self.output_stream, self.monitor_stream] {
                if !stream.is_null() {
                    pa_stream_set_read_callback(stream, None, null_mut());
                    pa_stream_set_write_callback(stream, None, null_mut());
                    pa_stream_set_state_callback(stream, None, null_mut());
                    let _ = pa_stream_disconnect(stream);
                    pa_stream_unref(stream);
                }
            }

            pa_context_set_state_callback(self.ctx, None, null_mut());
            pa_context_disconnect(self.ctx);
            pa_context_unref(self.ctx);

            pa_threaded_mainloop_unlock(self.ml);
            pa_threaded_mainloop_stop(self.ml);
            pa_threaded_mainloop_free(self.ml);

            if !self.input_ctx.is_null() {
                drop(Box::from_raw(self.input_ctx));
            }
            if !self.output_ctx.is_null() {
                drop(Box::from_raw(self.output_ctx));
            }
            if !self.monitor_ctx.is_null() {
                drop(Box::from_raw(self.monitor_ctx));
            }
        }
    }
}

pub fn start_streams(
    input_device_id: &str,
    output_device_id: Option<&str>,
    monitor_device_id: Option<&str>,
    requested_buffer: u32,
    params: Arc<SharedParams>,
) -> Result<PulseActiveStreams, String> {
    let output_device_id = output_device_id.filter(|s| !s.is_empty());
    let monitor_device_id = monitor_device_id.filter(|s| !s.is_empty());

    if output_device_id.is_none() && monitor_device_id.is_none() {
        return Err("Select an Output Device or a Monitor Output Device first.".to_string());
    }

    let session = PulseSession::connect()?;
    let defaults = session.query_server_info();
    let sample_rate = if defaults.sample_rate >= 16_000 {
        defaults.sample_rate
    } else {
        48_000
    };

    let (ml, ctx) = session.into_raw();

    let mut active = PulseActiveStreams {
        ml,
        ctx,
        input_stream: null_mut(),
        output_stream: null_mut(),
        monitor_stream: null_mut(),
        input_ctx: null_mut(),
        output_ctx: null_mut(),
        monitor_ctx: null_mut(),
        _params_keepalive: Arc::clone(&params),
        info: StreamInfo {
            input_rate: sample_rate,
            output_rate: sample_rate,
            input_channels: 1,
            output_channels: 2,
            buffer_frames: requested_buffer,
            resampled: false,
            monitor: MonitorState::Disabled,
            monitor_warning: None,
        },
    };

    let target_latency = (requested_buffer as usize).saturating_mul(2).max(256);
    let rb_capacity = (target_latency * 4).max(2048);

    let main_rb = HeapRb::<f32>::new(rb_capacity);
    let (main_prod, main_cons) = main_rb.split();

    let in_spec = PaSampleSpec {
        format: PA_SAMPLE_FLOAT32NE,
        rate: sample_rate,
        channels: 1,
    };
    let out_spec = PaSampleSpec {
        format: PA_SAMPLE_FLOAT32NE,
        rate: sample_rate,
        channels: 2,
    };

    let req = requested_buffer.max(64);
    let rec_attr = PaBufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: req.saturating_mul(4),
    };
    let play_attr = PaBufferAttr {
        maxlength: u32::MAX,
        tlength: req.saturating_mul(16),
        prebuf: u32::MAX,
        minreq: req.saturating_mul(8),
        fragsize: u32::MAX,
    };

    let in_dev_c = CString::new(input_device_id)
        .map_err(|_| "Invalid input device identifier".to_string())?;
    let fade_step = 1.0 / (sample_rate as f32 * 0.005).max(1.0);

    unsafe { pa_threaded_mainloop_lock(ml) };

    if let Some(out_id) = output_device_id {
        let out_dev_c = match CString::new(out_id) {
            Ok(c) => c,
            Err(_) => {
                unsafe { pa_threaded_mainloop_unlock(ml) };
                return Err("Invalid output device identifier".to_string());
            }
        };

        let mut monitor_prod: Option<HeapProd<f32>> = None;

        match monitor_device_id {
            Some(mon_id) if mon_id == out_id => {
                active.info.monitor = MonitorState::SameAsOutput;
            }
            Some(mon_id) => match CString::new(mon_id) {
                Ok(mon_dev_c) => {
                    let mon_rb = HeapRb::<f32>::new(rb_capacity);
                    let (m_prod, m_cons) = mon_rb.split();
                    let mon_stream = unsafe {
                        pa_stream_new(ctx, c"VoiceRust Monitor".as_ptr(), &out_spec, null())
                    };
                    if mon_stream.is_null() {
                        active.info.monitor = MonitorState::Failed;
                        active.info.monitor_warning = Some(format!(
                            "Failed to create monitor stream: {}",
                            pa_error_string(ctx)
                        ));
                    } else {
                        let mon_state = Box::into_raw(Box::new(MonitorCallbackState {
                            cons: m_cons,
                            dsp: None,
                            params: Arc::clone(&params),
                            target_latency,
                            high_water: target_latency.saturating_mul(3),
                            last_valid: 0.0,
                            monitor_fade: if params.monitor_enabled.load(Ordering::Relaxed) {
                                1.0
                            } else {
                                0.0
                            },
                            fade_step,
                            smoothed_gain: db_to_linear(
                                params.monitor_gain_db.load().clamp(-36.0, 12.0),
                            ),
                        }));
                        unsafe {
                            pa_stream_set_state_callback(
                                mon_stream,
                                Some(stream_state_signal_cb),
                                ml as *mut c_void,
                            );
                            pa_stream_set_write_callback(
                                mon_stream,
                                Some(monitor_write_cb),
                                mon_state as *mut c_void,
                            );
                        }
                        let rc = unsafe {
                            pa_stream_connect_playback(
                                mon_stream,
                                mon_dev_c.as_ptr(),
                                &play_attr,
                                PA_STREAM_ADJUST_LATENCY,
                                null(),
                                null_mut(),
                            )
                        };
                        let ready = if rc < 0 {
                            Err(format!(
                                "Could not connect monitor stream: {}",
                                pa_error_string(ctx)
                            ))
                        } else {
                            wait_stream_ready(ml, ctx, mon_stream, "Monitor")
                        };

                        match ready {
                            Ok(()) => {
                                unsafe {
                                    pa_stream_set_state_callback(
                                        mon_stream,
                                        Some(runtime_monitor_error_cb),
                                        Arc::as_ptr(&params) as *mut c_void,
                                    );
                                }
                                active.monitor_stream = mon_stream;
                                active.monitor_ctx = mon_state;
                                monitor_prod = Some(m_prod);
                                active.info.monitor = MonitorState::Active {
                                    rate: sample_rate,
                                    channels: 2,
                                    resampled: false,
                                };
                            }
                            Err(err) => {
                                unsafe {
                                    pa_stream_set_write_callback(mon_stream, None, null_mut());
                                    pa_stream_set_state_callback(mon_stream, None, null_mut());
                                    let _ = pa_stream_disconnect(mon_stream);
                                    pa_stream_unref(mon_stream);
                                    drop(Box::from_raw(mon_state));
                                }
                                active.info.monitor = MonitorState::Failed;
                                active.info.monitor_warning = Some(err);
                            }
                        }
                    }
                }
                Err(_) => {
                    active.info.monitor = MonitorState::Failed;
                    active.info.monitor_warning =
                        Some("Invalid monitor output device identifier".to_string());
                }
            },
            None => {
                active.info.monitor = MonitorState::Disabled;
            }
        }

        let out_stream =
            unsafe { pa_stream_new(ctx, c"VoiceRust Output".as_ptr(), &out_spec, null()) };
        if out_stream.is_null() {
            let err = pa_error_string(ctx);
            unsafe { pa_threaded_mainloop_unlock(ml) };
            return Err(format!("Failed to create output stream: {err}"));
        }
        let out_state = Box::into_raw(Box::new(OutputCallbackState {
            cons: main_cons,
            monitor_prod,
            dsp: DspChain::new(sample_rate as f32),
            params: Arc::clone(&params),
            target_latency,
            high_water: target_latency.saturating_mul(3),
            last_valid: 0.0,
        }));
        active.output_stream = out_stream;
        active.output_ctx = out_state;

        unsafe {
            pa_stream_set_state_callback(
                out_stream,
                Some(stream_state_signal_cb),
                ml as *mut c_void,
            );
            pa_stream_set_write_callback(
                out_stream,
                Some(output_write_cb),
                out_state as *mut c_void,
            );
        }
        if unsafe {
            pa_stream_connect_playback(
                out_stream,
                out_dev_c.as_ptr(),
                &play_attr,
                PA_STREAM_ADJUST_LATENCY,
                null(),
                null_mut(),
            )
        } < 0
        {
            let err = pa_error_string(ctx);
            unsafe { pa_threaded_mainloop_unlock(ml) };
            return Err(format!("Failed to connect output stream: {err}"));
        }
        if let Err(err) = wait_stream_ready(ml, ctx, out_stream, "Output") {
            unsafe { pa_threaded_mainloop_unlock(ml) };
            return Err(err);
        }
        unsafe {
            pa_stream_set_state_callback(
                out_stream,
                Some(runtime_stream_error_cb),
                Arc::as_ptr(&params) as *mut c_void,
            );
        }
    } else if let Some(mon_id) = monitor_device_id {
        let mon_dev_c = match CString::new(mon_id) {
            Ok(c) => c,
            Err(_) => {
                unsafe { pa_threaded_mainloop_unlock(ml) };
                return Err("Invalid monitor output device identifier".to_string());
            }
        };

        let mon_stream =
            unsafe { pa_stream_new(ctx, c"VoiceRust Monitor".as_ptr(), &out_spec, null()) };
        if mon_stream.is_null() {
            let err = pa_error_string(ctx);
            unsafe { pa_threaded_mainloop_unlock(ml) };
            return Err(format!("Failed to create monitor stream: {err}"));
        }
        let mon_state = Box::into_raw(Box::new(MonitorCallbackState {
            cons: main_cons,
            dsp: Some(DspChain::new(sample_rate as f32)),
            params: Arc::clone(&params),
            target_latency,
            high_water: target_latency.saturating_mul(3),
            last_valid: 0.0,
            monitor_fade: if params.monitor_enabled.load(Ordering::Relaxed) {
                1.0
            } else {
                0.0
            },
            fade_step,
            smoothed_gain: db_to_linear(params.monitor_gain_db.load().clamp(-36.0, 12.0)),
        }));
        active.monitor_stream = mon_stream;
        active.monitor_ctx = mon_state;

        unsafe {
            pa_stream_set_state_callback(
                mon_stream,
                Some(stream_state_signal_cb),
                ml as *mut c_void,
            );
            pa_stream_set_write_callback(
                mon_stream,
                Some(monitor_write_cb),
                mon_state as *mut c_void,
            );
        }
        if unsafe {
            pa_stream_connect_playback(
                mon_stream,
                mon_dev_c.as_ptr(),
                &play_attr,
                PA_STREAM_ADJUST_LATENCY,
                null(),
                null_mut(),
            )
        } < 0
        {
            let err = pa_error_string(ctx);
            unsafe { pa_threaded_mainloop_unlock(ml) };
            return Err(format!("Failed to connect monitor stream: {err}"));
        }
        if let Err(err) = wait_stream_ready(ml, ctx, mon_stream, "Monitor") {
            unsafe { pa_threaded_mainloop_unlock(ml) };
            return Err(err);
        }
        unsafe {
            pa_stream_set_state_callback(
                mon_stream,
                Some(runtime_stream_error_cb),
                Arc::as_ptr(&params) as *mut c_void,
            );
        }
        active.info.monitor = MonitorState::Active {
            rate: sample_rate,
            channels: 2,
            resampled: false,
        };
    }

    let in_stream = unsafe { pa_stream_new(ctx, c"VoiceRust Input".as_ptr(), &in_spec, null()) };
    if in_stream.is_null() {
        let err = pa_error_string(ctx);
        unsafe { pa_threaded_mainloop_unlock(ml) };
        return Err(format!("Failed to create input stream: {err}"));
    }
    let in_state = Box::into_raw(Box::new(InputCallbackState {
        prod: main_prod,
        params: Arc::clone(&params),
        smoothed_gain: db_to_linear(params.input_gain_db.load().clamp(-24.0, 24.0)),
    }));
    active.input_stream = in_stream;
    active.input_ctx = in_state;

    unsafe {
        pa_stream_set_state_callback(in_stream, Some(stream_state_signal_cb), ml as *mut c_void);
        pa_stream_set_read_callback(in_stream, Some(input_read_cb), in_state as *mut c_void);
    }
    if unsafe {
        pa_stream_connect_record(
            in_stream,
            in_dev_c.as_ptr(),
            &rec_attr,
            PA_STREAM_ADJUST_LATENCY,
        )
    } < 0
    {
        let err = pa_error_string(ctx);
        unsafe { pa_threaded_mainloop_unlock(ml) };
        return Err(format!("Failed to connect input stream: {err}"));
    }
    if let Err(err) = wait_stream_ready(ml, ctx, in_stream, "Input") {
        unsafe { pa_threaded_mainloop_unlock(ml) };
        return Err(err);
    }
    unsafe {
        pa_stream_set_state_callback(
            in_stream,
            Some(runtime_stream_error_cb),
            Arc::as_ptr(&params) as *mut c_void,
        );
    }

    unsafe { pa_threaded_mainloop_unlock(ml) };

    debug_assert!(!ptr::eq(active.input_stream, null_mut()));

    Ok(active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn pulse_struct_layouts_match_c_abi() {
        assert_eq!(size_of::<PaSampleSpec>(), 12);
        assert_eq!(align_of::<PaSampleSpec>(), 4);
        assert_eq!(size_of::<PaChannelMap>(), 132);
        assert_eq!(size_of::<PaCVolume>(), 132);
        assert_eq!(offset_of!(PaSinkInfo, name), 0);
        assert_eq!(offset_of!(PaSinkInfo, description), 16);
        assert_eq!(offset_of!(PaSinkInfo, sample_spec), 24);
        assert_eq!(offset_of!(PaSourceInfo, name), 0);
        assert_eq!(offset_of!(PaSourceInfo, description), 16);
        assert_eq!(offset_of!(PaSourceInfo, sample_spec), 24);
        assert_eq!(offset_of!(PaSourceInfo, monitor_of_sink), 308);
        assert_eq!(offset_of!(PaSourceInfo, monitor_of_sink_name), 312);
        assert_eq!(offset_of!(PaServerInfo, sample_spec), 32);
        assert_eq!(offset_of!(PaServerInfo, default_sink_name), 48);
        assert_eq!(offset_of!(PaServerInfo, default_source_name), 56);
    }
}
