//! Isolated process: measures the real public menu input path, including its
//! allocator calls. Painter-worker allocations and GPU execution are separate.
use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::hint::black_box;
use std::time::{Duration, Instant};

struct Counted;
thread_local! { static COUNTS: Cell<Option<(u64, u64)>> = const { Cell::new(None) }; }
fn allocation(bytes: usize) {
    let _ = COUNTS.try_with(|c| {
        if let Some((count, size)) = c.get() {
            c.set(Some((count + 1, size + bytes as u64)));
        }
    });
}
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        allocation(layout.size());
        unsafe { mimalloc::MiMalloc.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        allocation(layout.size());
        unsafe { mimalloc::MiMalloc.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { mimalloc::MiMalloc.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        allocation(size);
        unsafe { mimalloc::MiMalloc.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: Counted = Counted;

fn measure(name: &str, n: usize, mut run: impl FnMut()) -> (u64, u64) {
    COUNTS.with(|c| c.set(Some((0, 0))));
    let start = Instant::now();
    for _ in 0..n {
        run();
    }
    let elapsed = start.elapsed();
    let counts = COUNTS.with(|c| c.replace(None)).unwrap();
    println!(
        "MENU_MEASURE {name}: n={n} ns/op={:.1} allocations={} requested_bytes={}",
        elapsed.as_nanos() as f64 / n as f64,
        counts.0,
        counts.1
    );
    counts
}

#[test]
fn actual_menu_input_opens_closes_navigates_and_has_no_idle_poll_allocations() {
    use larp_hle::settings as menu;
    let root = std::env::temp_dir().join(format!("argenlarp-menu-measure-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    menu::load(root.join("settings.ini"));
    let poll = |actions, keys: &[u8]| menu::input_with_state(actions, 0, keys);
    assert!(!poll(0, b"W"));
    let closed = measure("closed movement polls", 200_000, || {
        assert!(!black_box(poll(0, b"W")));
    });
    assert_eq!(closed, (0, 0));
    assert!(poll(menu::TOGGLE, &[0x79]));
    assert!(menu::is_open());
    for _ in 0..40 {
        poll(0, &[]);
        std::thread::sleep(Duration::from_millis(2));
    }
    let opened = measure("open idle polls", 100_000, || {
        assert!(black_box(poll(0, &[])));
    });
    assert_eq!(opened, (0, 0));
    measure("navigation presses and release", 100, || {
        poll(menu::DOWN, &[0x28]);
        poll(0, &[]);
    });
    for _ in 0..100 {
        poll(menu::TOGGLE, &[0x79]);
    }
    assert!(!menu::is_open(), "held F10 closes exactly once");
    poll(0, &[]);
    assert!(!poll(0, b"W"));
    let after = measure("closed after navigation", 200_000, || {
        black_box(poll(0, b"W"));
    });
    assert_eq!(after, (0, 0));
    std::fs::remove_file(root.join("settings.ini")).unwrap();
    std::fs::remove_dir(root).unwrap();
}
