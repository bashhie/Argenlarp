//! Controlled Windows process for release lifecycle tests; never loads a game.
use std::{env, ffi::c_void, ptr, time::Duration};
#[repr(C)]
struct WindowClass {
    style: u32,
    procedure: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
struct Message {
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        parameter: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(message: *mut Message, window: *mut c_void, min: u32, max: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostQuitMessage(code: i32);
}
unsafe extern "system" fn procedure(
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == 0x10 {
        // Exceeds the old launcher's six-second close deadline.
        std::thread::sleep(Duration::from_secs(8));
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
fn main() {
    let args: Vec<_> = env::args().collect();
    if args.iter().any(|arg| arg == "--version") {
        println!("larp 2.0.0-release-fixture");
        return;
    }
    if args.iter().any(|arg| arg == "fixture-crash") {
        std::process::exit(7);
    }
    if !args.iter().any(|arg| arg == "fixture-timeout") {
        for phase in [
            "INITIALIZATION_STARTED",
            "CONFIGURATION_LOADED",
            "PROFILE_RESOLVED",
            "ENGINE_INITIALIZED",
        ] {
            eprintln!("ARGENLARP_STATUS 1 {phase}");
        }
        if args.iter().any(|arg| arg == "fixture-adapter-fail") {
            eprintln!("ARGENLARP_STATUS 1 ADAPTER_FAILED");
            std::process::exit(8);
        }
        eprintln!("ARGENLARP_STATUS 1 ADAPTER_INITIALIZED");
        eprintln!("ARGENLARP_STATUS 1 RUNTIME_INITIALIZED");
    }
    let name: Vec<_> = "ArgenLARP release lifecycle fixture\0"
        .encode_utf16()
        .collect();
    unsafe {
        let class = WindowClass {
            style: 0,
            procedure,
            class_extra: 0,
            window_extra: 0,
            instance: ptr::null_mut(),
            icon: ptr::null_mut(),
            cursor: ptr::null_mut(),
            background: ptr::null_mut(),
            menu: ptr::null(),
            name: name.as_ptr(),
        };
        assert_ne!(RegisterClassW(&class), 0);
        assert!(
            !CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                0,
                0,
                0,
                1,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut()
            )
            .is_null()
        );
        let mut message: Message = std::mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
    eprintln!("ARGENLARP_STATUS 1 SHUTDOWN_COMPLETED");
}
