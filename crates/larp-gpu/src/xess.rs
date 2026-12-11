//! XeSS SR, adapted from VODKA v0.5.2 `crates/larp-gpu/src/xess.rs`
//! (skuza-oss/vodka, 9ce1d887, GPL-3.0-or-later). ABI: Intel XeSS SDK
//! 3.0.2 `xess.h` / `xess_d3d12.h`. No Intel binaries are included.
//!
//! Explicitly selected through the existing upscaler setting. Load only from
//! xess/ beside the executable, preserve the library for live contexts, and
//! keep each context until its final GPU reader completes. Experimental build
//! feature `xess`; it does not change the default upscaler selection.

use crate::object::This;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::Interface;

type Handle = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}
#[repr(C)]
struct InitParams {
    output: [u32; 2],
    quality: i32,
    flags: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
}
#[repr(C)]
struct ExecuteParams {
    color: *mut c_void,
    velocity: *mut c_void,
    depth: *mut c_void,
    exposure_scale: *mut c_void,
    responsive_mask: *mut c_void,
    output: *mut c_void,
    jitter: [f32; 2],
    exposure: f32,
    reset_history: u32,
    input: [u32; 2],
    color_base: [u32; 2],
    velocity_base: [u32; 2],
    depth_base: [u32; 2],
    responsive_mask_base: [u32; 2],
    reserved0: [u32; 2],
    output_base: [u32; 2],
    descriptor_heap: *mut c_void,
    descriptor_heap_offset: u32,
}
const _: () = {
    assert!(size_of::<Version>() == 8);
    assert!(size_of::<InitParams>() == 64);
    assert!(std::mem::offset_of!(InitParams, temp_buffer_heap) == 24);
    assert!(size_of::<ExecuteParams>() == 136);
    assert!(std::mem::offset_of!(ExecuteParams, jitter) == 48);
    assert!(std::mem::offset_of!(ExecuteParams, input) == 64);
    assert!(std::mem::offset_of!(ExecuteParams, descriptor_heap) == 120);
};
type Create = unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32;
type Build = unsafe extern "C" fn(Handle, *mut c_void, bool, u32) -> i32;
type Init = unsafe extern "C" fn(Handle, *const InitParams) -> i32;
type Execute = unsafe extern "C" fn(Handle, *mut c_void, *const ExecuteParams) -> i32;
type Destroy = unsafe extern "C" fn(Handle) -> i32;
type Pair = unsafe extern "C" fn(Handle, f32, f32) -> i32;
type One = unsafe extern "C" fn(Handle, f32) -> i32;

struct Module(usize);
impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: this is the loader reference acquired in load().
        unsafe { windows_sys::Win32::Foundation::FreeLibrary(self.0 as _) };
    }
}
struct Api {
    create: Create,
    build: Build,
    init: Init,
    execute: Execute,
    destroy: Destroy,
    velocity: Pair,
    exposure: One,
    version: String,
    _module: Module,
}
static API: OnceLock<Result<Api, String>> = OnceLock::new();
static SUPPORTED: AtomicBool = AtomicBool::new(false);

fn api() -> Result<&'static Api, String> {
    if !cfg!(feature = "xess") {
        return Err("XeSS requires a build with --features xess".into());
    }
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}
fn load() -> Result<Api, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        LoadLibraryExW,
    };
    let path = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("executable has no parent")?
        .join("xess")
        .join("libxess.dll");
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: absolute terminated path; dependencies restricted to its folder
    // and System32. Failed symbol resolution drops the module reference.
    let module = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if module.is_null() {
        return Err(format!(
            "{}: {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    let module = Module(module as usize);
    let export = |name: &std::ffi::CStr| -> Result<usize, String> {
        // SAFETY: live library, terminated export name.
        unsafe { GetProcAddress(module.0 as _, name.as_ptr().cast()) }
            .map(|p| p as usize)
            .ok_or_else(|| format!("XeSS export missing: {}", name.to_string_lossy()))
    };
    // SAFETY: exact C signatures from the public XeSS SDK headers above.
    let result = unsafe {
        let get: unsafe extern "C" fn(*mut Version) -> i32 =
            std::mem::transmute(export(c"xessGetVersion")?);
        let mut version = Version::default();
        check("get version", get(&mut version))?;
        Api {
            create: std::mem::transmute::<usize, Create>(export(c"xessD3D12CreateContext")?),
            build: std::mem::transmute::<usize, Build>(export(c"xessD3D12BuildPipelines")?),
            init: std::mem::transmute::<usize, Init>(export(c"xessD3D12Init")?),
            execute: std::mem::transmute::<usize, Execute>(export(c"xessD3D12Execute")?),
            destroy: std::mem::transmute::<usize, Destroy>(export(c"xessDestroyContext")?),
            velocity: std::mem::transmute::<usize, Pair>(export(c"xessSetVelocityScale")?),
            exposure: std::mem::transmute::<usize, One>(export(c"xessSetExposureMultiplier")?),
            version: format!("{}.{}.{}", version.major, version.minor, version.patch),
            _module: module,
        }
    };
    Ok(result)
}
fn check(operation: &str, result: i32) -> Result<(), String> {
    if result < 0 {
        Err(format!("XeSS {operation} failed ({result})"))
    } else {
        Ok(())
    }
}
pub fn ready() -> bool {
    SUPPORTED.load(Ordering::Acquire)
}
pub fn prepare() -> Result<String, String> {
    let api = api()?;
    let probe = runtime(api)?;
    drop(probe);
    SUPPORTED.store(true, Ordering::Release);
    Ok(format!("XeSS {} (SR; experimental)", api.version))
}
fn runtime(api: &'static Api) -> Result<Arc<Runtime>, String> {
    let host = crate::host::host().ok_or("no host D3D12 device")?;
    let mut handle = std::ptr::null_mut();
    // SAFETY: device lives for the process; output is writable.
    let result = unsafe { (api.create)(host.device.as_raw(), &mut handle) };
    if result < 0 || handle.is_null() {
        if !handle.is_null() {
            // SAFETY: release a partial context even on a failed creation.
            unsafe { (api.destroy)(handle) };
        }
        return Err(format!("XeSS context refused on this device ({result})"));
    }
    Ok(Arc::new(Runtime {
        handle,
        api,
        state: Mutex::default(),
    }))
}

const EXPOSURE_TEXTURE: u32 = 1 << 2;
const AUTO_EXPOSURE: u32 = 1 << 8;
fn init_flags(flags: u32, exposure: bool) -> u32 {
    let mut xess = 0;
    if flags & 1 == 0 {
        xess |= 1 << 6;
    } // LDR
    if flags & 2 != 0 {
        xess |= 1;
    } // high-resolution motion vectors
    if flags & 4 != 0 {
        xess |= 1 << 7;
    } // jittered motion vectors
    if flags & 8 != 0 {
        xess |= 2;
    } // inverted depth
    xess | if exposure && flags & (1 << 5) == 0 {
        EXPOSURE_TEXTURE
    } else {
        AUTO_EXPOSURE
    }
}
fn preset(ratio: f32) -> i32 {
    match ratio {
        r if r <= 1.01 => 106,
        r if r <= 1.51 => 104,
        r if r <= 1.71 => 103,
        r if r <= 2.01 => 102,
        r if r <= 2.31 => 101,
        _ => 100,
    }
}
fn exposure_multiplier(exposure: f32) -> f32 {
    let inverse = exposure.recip();
    if exposure > 0.0 && exposure.is_finite() && inverse.is_finite() && inverse > 0.0 {
        inverse
    } else {
        1.0
    }
}
#[derive(Default)]
struct State {
    flags: Option<u32>,
    built_flags: Option<u32>,
    velocity: Option<[f32; 2]>,
    exposure: Option<f32>,
    evaluated: bool,
}
struct Runtime {
    handle: Handle,
    api: &'static Api,
    state: Mutex<State>,
}
// SAFETY: each context's CPU calls are serialized by state; GPU lifetime is
// pinned through HostList::hold, as for the existing DLSS/FSR contexts.
unsafe impl Send for Runtime {}
unsafe impl Sync for Runtime {}
impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: last owner, including every command list that references it.
        let result = unsafe { (self.api.destroy)(self.handle) };
        if result < 0 {
            tracing::warn!(result, "XeSS context destruction failed");
        }
    }
}
pub(crate) struct Context {
    runtime: Arc<Runtime>,
    flags: u32,
    max_render: [u32; 2],
    output: [u32; 2],
    quality: i32,
}
pub(crate) fn create(
    flags: u32,
    max_render: [u32; 2],
    output: [u32; 2],
) -> Result<Context, String> {
    if max_render.contains(&0) || output.contains(&0) {
        return Err("XeSS sizes must be nonzero".into());
    }
    let runtime = runtime(api()?)?;
    let quality = preset(
        (output[0] as f32 / max_render[0] as f32).max(output[1] as f32 / max_render[1] as f32),
    );
    let predicted = init_flags(flags, flags & (1 << 5) == 0);
    // SAFETY: private newly created context; pipeline building completes here.
    check("build pipelines", unsafe {
        (runtime.api.build)(runtime.handle, std::ptr::null_mut(), true, predicted)
    })?;
    runtime
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .built_flags = Some(predicted);
    tracing::info!(?max_render, ?output, quality, "XeSS SR pipelines prepared");
    Ok(Context {
        runtime,
        flags,
        max_render,
        output,
        quality,
    })
}
pub(crate) struct Dispatch<'a> {
    pub color: This,
    pub exposure: This,
    pub output: This,
    pub pre_exposure: f32,
    pub frame: &'a crate::dlssfg::Dispatched,
}
pub(crate) fn dispatch(
    ctx: &Context,
    list: &crate::host::HostList,
    state: &mut crate::draw::State,
    d: &Dispatch<'_>,
) -> Result<(), String> {
    let f = d.frame;
    if f.upscale != ctx.output
        || f.render.contains(&0)
        || (0..2).any(|i| f.render[i] > ctx.max_render[i])
        || f.jitter.iter().any(|v| !v.is_finite() || v.abs() > 0.5)
    {
        return Err("XeSS dispatch sizes or jitter are invalid for this context".into());
    }
    let (Some(color), Some(depth), Some(vectors), Some(output)) = (
        crate::dlss::input_resource(list, d.color),
        crate::dlss::input_resource(list, f.depth),
        crate::dlss::input_resource(list, f.vectors),
        crate::dlss::output_resource(list, d.output),
    ) else {
        return Err("XeSS dispatch has no host copy for a required resource".into());
    };
    let exposure = crate::dlss::input_resource(list, d.exposure);
    let runtime = &ctx.runtime;
    let api = runtime.api;
    let mut s = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
    if s.flags.is_none() {
        let flags = init_flags(ctx.flags, exposure.is_some());
        if s.built_flags != Some(flags) {
            // The first dispatch may provide a different exposure source from
            // the prediction at creation. Build for its actual init flags.
            // SAFETY: this context has not been initialized or executed yet.
            check("build actual pipelines", unsafe {
                (api.build)(runtime.handle, std::ptr::null_mut(), true, flags)
            })?;
            s.built_flags = Some(flags);
        }
        let params = InitParams {
            output: ctx.output,
            quality: ctx.quality,
            flags,
            creation_node_mask: 1,
            visible_node_mask: 1,
            temp_buffer_heap: std::ptr::null_mut(),
            buffer_heap_offset: 0,
            temp_texture_heap: std::ptr::null_mut(),
            texture_heap_offset: 0,
            pipeline_library: std::ptr::null_mut(),
        };
        // SAFETY: serialized context and the public SDK layout asserted above.
        check("initialize", unsafe { (api.init)(runtime.handle, &params) })?;
        s.flags = Some(flags);
    }
    let exposure_texture = if s.flags.unwrap() & EXPOSURE_TEXTURE != 0 {
        exposure
            .ok_or("XeSS exposure texture disappeared after initialization")?
            .as_raw()
    } else {
        std::ptr::null_mut()
    };
    let velocity = f
        .vectors_scale
        .map(|v| if v.is_finite() && v != 0.0 { v } else { 1.0 });
    let multiplier = exposure_multiplier(d.pre_exposure);
    if s.velocity != Some(velocity) {
        // SAFETY: initialized context, under its lock.
        check("velocity scale", unsafe {
            (api.velocity)(runtime.handle, velocity[0], velocity[1])
        })?;
        s.velocity = Some(velocity);
    }
    if s.exposure != Some(multiplier) {
        // SAFETY: as above.
        check("exposure multiplier", unsafe {
            (api.exposure)(runtime.handle, multiplier)
        })?;
        s.exposure = Some(multiplier);
    }
    let params = ExecuteParams {
        color: color.as_raw(),
        velocity: vectors.as_raw(),
        depth: depth.as_raw(),
        exposure_scale: exposure_texture,
        responsive_mask: std::ptr::null_mut(),
        output: output.as_raw(),
        jitter: f.jitter,
        exposure: 1.0,
        reset_history: u32::from(f.reset || !s.evaluated),
        input: f.render,
        color_base: [0; 2],
        velocity_base: [0; 2],
        depth_base: [0; 2],
        responsive_mask_base: [0; 2],
        reserved0: [0; 2],
        output_base: [0; 2],
        descriptor_heap: std::ptr::null_mut(),
        descriptor_heap_offset: 0,
    };
    crate::cardzones::own(list, "layer: XeSS SR");
    // SAFETY: open list, live resources in input/UAV states, serialized context.
    let result = unsafe { (api.execute)(runtime.handle, list.list.as_raw(), &params) };
    s.evaluated = result >= 0;
    drop(s);
    state.after_foreign(list);
    list.hold(Box::new(runtime.clone()));
    check("execute", result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quality_and_exposure_flags_match_the_title_modes() {
        for (ratio, expected) in [
            (1.0, 106),
            (1.5, 104),
            (1.0 / 0.58, 102),
            (2.0, 102),
            (3.0, 100),
        ] {
            assert_eq!(preset(ratio), expected);
        }
        assert_eq!(init_flags(0x29, false), 2 | AUTO_EXPOSURE);
        assert_eq!(init_flags(0x29, true), 2 | AUTO_EXPOSURE);
        assert_eq!(init_flags(8, true), (1 << 6) | 2 | EXPOSURE_TEXTURE);
        assert_eq!(init_flags(1 | 2 | 4, false), 1 | (1 << 7) | AUTO_EXPOSURE);
    }
    #[test]
    fn reciprocal_pre_exposure_is_always_finite_and_positive() {
        for value in [
            0.0,
            -0.0,
            -3.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::from_bits(1),
        ] {
            assert_eq!(exposure_multiplier(value), 1.0);
        }
        assert_eq!(exposure_multiplier(0.25), 4.0);
        assert_eq!(exposure_multiplier(4.0), 0.25);
        assert!(exposure_multiplier(f32::MAX) > 0.0);
    }
    #[test]
    fn warnings_are_accepted_but_failures_retain_the_operation() {
        for code in [0, 1, 2] {
            assert!(check("execute", code).is_ok());
        }
        assert_eq!(
            check("initialize", -5).unwrap_err(),
            "XeSS initialize failed (-5)"
        );
    }

    #[test]
    #[ignore = "requires Intel XeSS runtime in xess/ beside the test executable"]
    fn installed_runtime_exports_match_the_adapter_abi() {
        let api = load().expect("load the installed runtime and every required SR export");
        println!("XeSS SR runtime version: {}", api.version);
        assert!(!api.version.starts_with("0."));
        drop(api); // This probe loads and unloads; it creates no D3D12 device.
    }
}
