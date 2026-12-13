//! One reusable runtime-owned HWND. No input hook, per-open thread, or GPU objects.
use super::{
    appearance::{View, paint},
    motion::{Visibility, reduced},
    tokens,
};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

#[derive(Default)]
struct Mailbox {
    open: bool,
    ending: bool,
    view: Option<Arc<View>>,
    revision: u64,
    signal: u64,
    unfocused: bool,
    pointer: Option<(f32, f32)>,
    pointer_down: bool,
}
struct Worker {
    shared: Arc<(Mutex<Mailbox>, Wake)>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}
static WORKER: OnceLock<Worker> = OnceLock::new();
static OWNER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static OFFSET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
#[cfg(test)]
static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
static PAINTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
static IDLE_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) fn input_offset() -> i32 {
    OFFSET.load(std::sync::atomic::Ordering::Acquire)
}
pub(super) fn pointer(point: Option<(f32, f32)>, down: bool) {
    if let Some(w) = WORKER.get() {
        let mut s = w.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        if s.pointer != point || s.pointer_down != down {
            s.pointer = point;
            s.pointer_down = down;
            s.signal = s.signal.wrapping_add(1);
            w.shared.1.notify_one();
        }
    }
}

/// Geometry/focus events come from the existing title window procedure. A
/// settled or closed painter sleeps until an event; it never polls the game.
pub(super) fn event(hwnd: HWND, message: u32) {
    if !matches!(
        message,
        WM_SIZE
            | WM_MOVE
            | WM_SETFOCUS
            | WM_KILLFOCUS
            | WM_ACTIVATE
            | WM_NCDESTROY
            | WM_SETTINGCHANGE
    ) {
        return;
    }
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != std::process::id() || GetAncestor(hwnd, GA_ROOT) != hwnd {
            return;
        }
        if message == WM_NCDESTROY {
            let _ = OWNER.compare_exchange(
                hwnd as isize,
                0,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            );
        } else if matches!(message, WM_SETFOCUS | WM_ACTIVATE) && GetForegroundWindow() == hwnd {
            OWNER.store(hwnd as isize, std::sync::atomic::Ordering::Release);
        }
    }
    if let Some(w) = WORKER.get() {
        let (lock, wake) = &*w.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        if message == WM_KILLFOCUS || message == WM_NCDESTROY {
            s.unfocused = true;
        }
        if message == WM_SETFOCUS {
            s.unfocused = false;
        }
        s.signal = s.signal.wrapping_add(1);
        wake.notify_one();
    }
}
#[derive(Clone)]
pub(super) struct Painter(Arc<(Mutex<Mailbox>, Wake)>);
#[derive(Default)]
struct Wake(std::sync::atomic::AtomicU32);
impl Wake {
    fn notify_one(&self) {
        let thread = self.0.load(std::sync::atomic::Ordering::Acquire);
        if thread != 0 {
            unsafe {
                PostThreadMessageW(thread, WM_APP, 0, 0);
            }
        }
    }
    fn notify_all(&self) {
        self.notify_one();
    }
}
impl Painter {
    pub(super) fn start(view: View) -> Self {
        let w = WORKER.get_or_init(|| {
            let shared = Arc::new((Mutex::new(Mailbox::default()), Wake::default()));
            let cloned = shared.clone();
            let thread = std::thread::Builder::new()
                .name("argenlarp-f10-painter".into())
                .spawn(move || run(cloned))
                .ok();
            Worker {
                shared,
                thread: Mutex::new(thread),
            }
        });
        let p = Self(w.shared.clone());
        p.publish(view);
        p
    }
    pub(super) fn publish(&self, view: View) {
        let (lock, wake) = &*self.0;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        if s.ending {
            return;
        }
        s.open = true;
        s.view = Some(Arc::new(view));
        s.revision = s.revision.wrapping_add(1);
        wake.notify_one();
    }
    pub(super) fn hide(&self) {
        let (lock, wake) = &*self.0;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        s.open = false;
        s.signal = s.signal.wrapping_add(1);
        wake.notify_one();
    }
}
pub fn shutdown() {
    if let Some(w) = WORKER.get() {
        let (lock, wake) = &*w.shared;
        {
            let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
            s.ending = true;
            s.open = false;
            s.view = None;
            wake.notify_all();
        }
        if let Some(t) = w.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = t.join();
        }
    }
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut std::ffi::c_void,
    w: i32,
    h: i32,
}
impl Surface {
    unsafe fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                old,
                bits,
                w,
                h,
            })
        }
    }
    unsafe fn pixels(&mut self, pixels: &[[u8; 4]]) {
        unsafe {
            let out = std::slice::from_raw_parts_mut(self.bits.cast::<u8>(), pixels.len() * 4);
            for (out, &[r, g, b, a]) in out.chunks_exact_mut(4).zip(pixels) {
                let pm = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
                out.copy_from_slice(&[pm(b), pm(g), pm(r), a]);
            }
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn run(shared: Arc<(Mutex<Mailbox>, Wake)>) {
    unsafe {
        // Create the message queue before publishing its thread ID. Mailbox
        // events and synchronous owner messages both wake the native wait.
        let mut seed = MSG::default();
        PeekMessageW(&mut seed, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        shared.1.0.store(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
            std::sync::atomic::Ordering::Release,
        );
        let class: Vec<u16> = "ArgenLARP-F10-Companion\0".encode_utf16().collect();
        let instance = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            tracing::error!("ArgenLARP F10: could not create UI window");
            return;
        }
        let mut surface: Option<Surface> = None;
        let mut compositor: Option<super::compositor::Compositor> = None;
        let mut revision = 0;
        let mut visibility = Visibility::default();
        let mut last = Instant::now();
        let mut was_foreground = false;
        let mut position = (0, 0);
        let mut alpha_before = 0;
        loop {
            #[cfg(test)]
            TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            #[cfg(test)]
            IDLE_CLOSED.store(false, std::sync::atomic::Ordering::Release);
            let (lock, _wake) = &*shared;
            let s = lock.lock().unwrap_or_else(|e| e.into_inner());
            if s.ending {
                break;
            }
            let open = s.open;
            let next = s.revision;
            let signal = s.signal;
            let unfocused = s.unfocused;
            let point = s.pointer;
            let pointer_down = s.pointer_down;
            let view = s.view.clone();
            drop(s);
            let now = Instant::now();
            let dt = now.duration_since(last).as_secs_f32();
            last = now;
            let reduced = reduced();
            visibility.value.advance(dt);
            visibility.set(open, reduced);
            let alpha = (visibility.value.get() * 255.0).round() as u8;
            let foreground = GetForegroundWindow();
            let mut target = OWNER.load(std::sync::atomic::Ordering::Acquire) as HWND;
            if target.is_null() {
                target = foreground;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(target, &mut pid);
            let focused = !target.is_null()
                && !unfocused
                && target != window
                && target == foreground
                && IsWindow(target) != 0
                && pid == std::process::id()
                && IsIconic(target) == 0;
            if !focused || !visibility.shown() {
                ShowWindow(window, SW_HIDE);
                was_foreground = false;
                if !open && !visibility.shown() {
                    surface = None;
                    compositor = None;
                    revision = 0;
                    super::appearance::clear_fonts();
                }
            } else if let Some(view) = view.as_ref() {
                let mut rect = RECT::default();
                let mut origin = POINT::default();
                GetClientRect(target, &mut rect);
                ClientToScreen(target, &mut origin);
                let (w, h) = (rect.right, rect.bottom);
                if w >= 64 && h >= 36 {
                    let resize = surface.as_ref().is_none_or(|s| s.w != w || s.h != h);
                    let content_changed = resize || revision != next;
                    if content_changed {
                        if let Some((_, _, pixels)) = paint(view, w as u32, h as u32) {
                            #[cfg(test)]
                            PAINTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if resize {
                                surface = Surface::new(w, h);
                                compositor =
                                    Some(super::compositor::Compositor::new(w as u32, h as u32));
                            }
                            if let Some(compositor) = compositor.as_mut() {
                                compositor.set(pixels, view, reduced);
                                revision = next;
                            }
                        }
                    }
                    let offset = if reduced {
                        0
                    } else {
                        ((1.0 - visibility.value.get()) * tokens::TRANSLATE).round() as i32
                    };
                    origin.y += offset;
                    OFFSET.store(offset, std::sync::atomic::Ordering::Release);
                    let mut animated = false;
                    if let (Some(surface), Some(compositor)) =
                        (surface.as_mut(), compositor.as_mut())
                    {
                        compositor.pointer(point, pointer_down, view, reduced);
                        animated = compositor.moving();
                        if content_changed || animated {
                            surface.pixels(
                                compositor.advance(if content_changed { 0.0 } else { dt }, reduced),
                            );
                        }
                    }
                    if let Some(surface) = surface.as_ref() {
                        if content_changed
                            || animated
                            || alpha_before != alpha
                            || position != (origin.x, origin.y)
                            || !was_foreground
                        {
                            // Alpha/translation reuse this cached DIB; no glyph rasterization per tick.
                            // Translation is clipped to the owner's client area.
                            let size = SIZE {
                                cx: w,
                                cy: h - offset,
                            };
                            let zero = POINT::default();
                            let blend = BLENDFUNCTION {
                                BlendOp: AC_SRC_OVER as u8,
                                SourceConstantAlpha: alpha,
                                AlphaFormat: AC_SRC_ALPHA as u8,
                                BlendFlags: 0,
                            };
                            SetWindowLongPtrW(window, GWLP_HWNDPARENT, target as isize);
                            UpdateLayeredWindow(
                                window,
                                std::ptr::null_mut(),
                                &origin,
                                &size,
                                surface.dc,
                                &zero,
                                0,
                                &blend,
                                ULW_ALPHA,
                            );
                            SetWindowPos(
                                window,
                                HWND_TOPMOST,
                                origin.x,
                                origin.y,
                                w,
                                h,
                                SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            );
                            position = (origin.x, origin.y);
                            alpha_before = alpha;
                        }
                    }
                    was_foreground = true;
                } else {
                    ShowWindow(window, SW_HIDE);
                    was_foreground = false;
                }
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let s = lock.lock().unwrap_or_else(|e| e.into_inner());
            if s.ending {
                break;
            }
            // Recheck the exact observed mailbox before waiting: a publish/hide
            // during rasterization must not lose its wakeup.
            if s.open != open || s.revision != next || s.signal != signal {
                continue;
            }
            if visibility.value.moving() || compositor.as_ref().is_some_and(|c| c.moving()) {
                drop(s);
                MsgWaitForMultipleObjectsEx(
                    0,
                    std::ptr::null(),
                    16,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
            } else {
                #[cfg(test)]
                IDLE_CLOSED.store(!s.open, std::sync::atomic::Ordering::Release);
                drop(s);
                MsgWaitForMultipleObjectsEx(
                    0,
                    std::ptr::null(),
                    u32::MAX,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
            }
        }
        ShowWindow(window, SW_HIDE);
        drop(surface);
        DestroyWindow(window);
        UnregisterClassW(class.as_ptr(), instance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    unsafe fn pump() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    fn until(mut predicate: impl FnMut() -> bool) {
        let began = Instant::now();
        while !predicate() {
            unsafe {
                pump();
            }
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "native UI deadline"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    #[ignore = "requires an exclusive interactive desktop; foreign foreground changes invalidate the focus observation"]
    fn native_window_resize_focus_minimize_shutdown_and_reopen() {
        // Settings tests can create their own process-wide painter and GDI
        // font cache. Measure this worker in a fresh process, as a runtime
        // restart does, so unrelated tests cannot invalidate the counters.
        const CHILD: &str = "ARGENLARP_NATIVE_WINDOW_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "settings::menu::argenlarp::window::tests::native_window_resize_focus_minimize_shutdown_and_reopen", "--ignored", "--nocapture", "--test-threads=1"])
                .env(CHILD, "1")
                .output().unwrap();
            assert!(result.status.success(), "native window child failed:\n{}\n{}",
                String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetGuiResources(process: HANDLE, flags: u32) -> u32;
        }
        let counts = || unsafe {
            (
                GetGuiResources(-1isize as HANDLE, 0),
                GetGuiResources(-1isize as HANDLE, 1),
            )
        };
        unsafe {
            let class: Vec<u16> = "ArgenLARP-UI-Test-Owner\0".encode_utf16().collect();
            let instance = GetModuleHandleW(std::ptr::null());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            let owner = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                50,
                50,
                660,
                420,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            assert!(!owner.is_null());
            ShowWindow(owner, SW_SHOW);
            let current = windows_sys::Win32::System::Threading::GetCurrentThreadId();
            let foreground = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
            if foreground != 0 && foreground != current {
                windows_sys::Win32::System::Threading::AttachThreadInput(current, foreground, 1);
            }
            BringWindowToTop(owner);
            SetForegroundWindow(owner);
            if foreground != 0 && foreground != current {
                windows_sys::Win32::System::Threading::AttachThreadInput(current, foreground, 0);
            }
            println!("native window: acquiring test owner focus");
            until(|| GetForegroundWindow() == owner);
            OWNER.store(owner as isize, std::sync::atomic::Ordering::Release);
            let baseline = counts();
            for generation in 0..2 {
                // Restore the test owner after minimizing or destroying an
                // owned popup. The companion is still forbidden to activate.
                let foreground = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
                if foreground != 0 && foreground != current {
                    windows_sys::Win32::System::Threading::AttachThreadInput(current, foreground, 1);
                }
                SetForegroundWindow(owner);
                if foreground != 0 && foreground != current {
                    windows_sys::Win32::System::Threading::AttachThreadInput(current, foreground, 0);
                }
                until(|| GetForegroundWindow() == owner);
                let shared = Arc::new((Mutex::new(Mailbox::default()), Wake::default()));
                let worker_shared = shared.clone();
                let thread = std::thread::spawn(move || run(worker_shared));
                let painter = Painter(shared.clone());
                let before = PAINTS.load(Relaxed);
                painter.publish(super::super::tests::sample_view());
                println!("native window generation {generation}: waiting for first paint");
                until(|| PAINTS.load(Relaxed) > before);
                std::thread::sleep(Duration::from_millis(250));
                assert_eq!(
                    GetForegroundWindow(),
                    owner,
                    "companion must not take focus"
                );
                for _ in 0..20 {
                    painter.hide();
                    painter.publish(super::super::tests::sample_view());
                }
                let painted = PAINTS.load(Relaxed);
                MoveWindow(owner, 80, 70, 820 + generation * 80, 500, 1);
                {
                    let (lock, wake) = &*shared;
                    lock.lock().unwrap().signal += 1;
                    wake.notify_one();
                }
                until(|| PAINTS.load(Relaxed) > painted);
                println!("native window generation {generation}: resized");
                ShowWindow(owner, SW_MINIMIZE);
                {
                    let (lock, wake) = &*shared;
                    lock.lock().unwrap().signal += 1;
                    wake.notify_one();
                }
                std::thread::sleep(Duration::from_millis(30));
                ShowWindow(owner, SW_RESTORE);
                SetForegroundWindow(owner);
                {
                    let (lock, wake) = &*shared;
                    lock.lock().unwrap().signal += 1;
                    wake.notify_one();
                }
                painter.hide();
                println!("native window generation {generation}: restored; waiting for idle close");
                until(|| IDLE_CLOSED.load(std::sync::atomic::Ordering::Acquire));
                let ticks = TICKS.load(Relaxed);
                std::thread::sleep(Duration::from_millis(100));
                assert_eq!(TICKS.load(Relaxed), ticks, "closed painter must not poll");
                // Stop with a new paint/entrance still pending, then recreate a
                // worker as a new runtime process would after shutdown.
                painter.publish(super::super::tests::sample_view());
                {
                    let (lock, wake) = &*shared;
                    lock.lock().unwrap().ending = true;
                    wake.notify_all();
                }
                until(|| thread.is_finished());
                thread.join().unwrap();
                let after = counts();
                println!(
                    "native generation {generation}: baseline GDI/USER {baseline:?}, after shutdown {after:?}, paint count {}",
                    PAINTS.load(Relaxed)
                );
                assert!(after.0 <= baseline.0 + 2, "GDI resources leaked");
                assert!(after.1 <= baseline.1 + 2, "USER resources leaked");
            }
            OWNER.store(0, std::sync::atomic::Ordering::Release);
            DestroyWindow(owner);
            UnregisterClassW(class.as_ptr(), instance);
        }
    }
}
