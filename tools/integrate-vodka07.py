"""Build a reviewable ArgenLARP patch over the exact official VODKA 0.7 source.

Only an empty, clean derived worktree is accepted. The reference and all previous
runtime checkouts stay read-only. Runtime algorithms come from the reviewed pin;
the ArgenLARP launcher and native painter remain separate product sources.
"""
from pathlib import Path
import argparse
import difflib
import hashlib
import json
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PIN = "ad61e45734ef790fe2de3f16e425eb566e48fc2d"
PORT = ROOT / "argenlarp-integration/f10-integration"


def replace(text, before, after, count=1):
    if before not in text:
        raise ValueError(f"Upstream integration anchor missing: {before[:120]!r}")
    return text.replace(before, after, count)


def integrate(runtime, refresh=False):
    git = lambda *args: subprocess.check_output(["git", "-C", str(runtime), *args])
    if git("rev-parse", "HEAD").decode().strip() != PIN:
        raise ValueError("Use a new clean derived worktree at the exact 0.7.0 release commit")
    if git("status", "--porcelain", "--untracked-files=all") and not refresh:
        raise ValueError("Use a clean derived worktree; --refresh only accepts previously generated files")
    if refresh:
        previous=json.loads((ROOT/"argenlarp-integration/vodka07/provenance.json").read_text())
        allowed=set(previous["files"])|{"Cargo.lock"}
        changed=git("diff","--name-only").decode().splitlines()+git("ls-files","--others","--exclude-standard").decode().splitlines()
        if set(changed)-allowed: raise ValueError(f"Unrelated changes: {set(changed)-allowed}")
    tracked=set(git("ls-tree","-r","--name-only","HEAD").decode().splitlines())
    originals={}
    def original(member):
        if member not in originals: originals[member]=git("show","HEAD:"+member).decode().replace("\r\n","\n") if member in tracked else ""
        return originals[member]
    changes = {}
    def edit(member, before, after, count=1):
        changes[member] = replace(changes.get(member, original(member)), before, after, count)

    edit("apps/larp/Cargo.toml", 'name = "vodka"', 'name = "argenlarp"')
    edit("apps/larp/build.rs", "    build_id();", '''    build_id();
    println!("cargo:rerun-if-env-changed=ARGENLARP_PATCH_SHA256");
    let patch = std::env::var("ARGENLARP_PATCH_SHA256").expect("Build with the ArgenLARP integration identity");
    assert!(patch.len() == 64 && patch.bytes().all(|b| b.is_ascii_hexdigit()));
    println!("cargo:rustc-env=ARGENLARP_PATCH_SHA256={patch}");''')
    main = "apps/larp/src/main.rs"
    edit(main, 'name = "vodka",', 'name = "argenlarp",')
    edit(main, '    version,\n', '    version = "2.0.0-rc.2+vodka.0.7.0",\n')
    edit(main, 'about = "VODKA — Run an Xbox Series title natively on Windows"', 'about = "ArgenLARP — native Windows runtime based on VODKA 0.7.0"')
    edit(main, '        /// Arguments for the title, after `--`', '''        /// Write native source-frame intervals, separate from generated presents.
        #[arg(long)]
        performance_output: Option<PathBuf>,
        /// Arguments for the title, after `--`''')
    edit(main, '            card_budget,\n            title_args,', '            card_budget,\n            performance_output,\n            title_args,')
    edit(main, '            // Mods load before', '''            if let Some(directory)=performance_output {
                larp_core::ensure_outside_repo(&directory)?;
                larp_gpu::measurement::enable(&directory)?;
            }
            // Mods load before''')
    edit(main, '#[derive(Parser)]', '''#[used]
static ARGENLARP_ID: &str = concat!("ARGENLARP-INTEGRATION:", env!("ARGENLARP_PATCH_SHA256"), ";");
#[derive(Parser)]''')
    edit(main, '    tracing::info!(build = std::hint::black_box(BUILD_ID), "vodka build");',
         '    tracing::info!(build = std::hint::black_box(BUILD_ID), "ArgenLARP runtime (VODKA 0.7.0)");\n    tracing::info!(integration = std::hint::black_box(ARGENLARP_ID), "ArgenLARP F10 integration");')
    edit("apps/larp/tests/shader_output.rs", 'env!("CARGO_BIN_EXE_vodka")', 'env!("CARGO_BIN_EXE_argenlarp")')
    menu = "crates/larp-hle/src/settings/menu.rs"
    edit(menu, "mod fov;", 'mod fov;\n#[path = "argenlarp/bridge.rs"]\nmod argenlarp;')
    edit(menu, "    open: bool,", "    open: bool,\n    center: argenlarp::Center,")
    edit(menu, "            s.menu.open = true;", "            s.menu.open = true;\n            argenlarp::opened(s);")
    edit(menu, "    if !s.menu.open {", "    if s.menu.open && argenlarp::raw_input(s, raw_vks) { s.menu.held = held; show(s); return true; }\n    if !s.menu.open {")
    edit(menu, "        act_on(s, act);", "        if argenlarp::owns_fov(s, act) { act_on(s, act); } else { argenlarp::act_on(s, act); }")
    edit(menu, "fn close(s: &mut State) {", "fn close(s: &mut State) {\n    argenlarp::close(s);")
    fov = "crates/larp-hle/src/settings/menu/fov.rs"
    edit(fov, '''pub(super) fn cancel(s: &mut State) {
    if let Some(slider) = &mut s.menu.slider
        && s.menu.edit.take().is_some()
    {
        slider.dragging = false;
        let opt = &s.opts[slider.option];
        ours(opt.def.target, opt.written());
    }
}''', '''pub(super) fn cancel(s: &mut State, option: usize) {
    if s.menu.edit.take().is_some() {
        if let Some(slider) = &mut s.menu.slider { slider.dragging = false; }
        let opt = &s.opts[option];
        ours(opt.def.target, opt.written());
    }
}

pub(super) fn cancel_current(s: &mut State) {
    let option = super::on_page(s, s.menu.page).get(s.menu.cursor[s.menu.page]).copied();
    if let Some(option) = option { cancel(s, option); }
}''')
    edit(fov, "        cancel(s);", "        cancel(s, o);")
    edit(fov, "            cancel(s);", "            let option = slider.option;\n            cancel(s, option);")
    edit(fov, "        assert!(!drag(&mut s, 3.0, true));", "        // The ArgenLARP compositor owns pointer hit-testing; this isolated helper test supplies its native slider state.\n        s.menu.slider = Some(Slider::new(0, 0));\n        assert!(!drag(&mut s, 3.0, true));")
    edit(menu, "    fov::cancel(s);", "    fov::cancel_current(s);")
    edit(menu, "fn show(s: &mut State) {", "fn show(s: &mut State) { argenlarp::show(s); }\n\n#[allow(dead_code)]\nfn show_native(s: &mut State) {")
    changes[menu] += '''
pub fn pointer_message(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    argenlarp::pointer_message(hwnd, message, wparam, lparam)
}
pub fn shutdown_ui() { argenlarp::window::shutdown(); }
'''
    settings = "crates/larp-hle/src/settings.rs"
    edit(settings, "    input_with_keys,", "    input_with_keys, pointer_message, shutdown_ui,")
    edit("crates/larp-hle/Cargo.toml", "tracing.workspace = true", 'tracing.workspace = true\nserde_json = "1.0"')
    edit("crates/larp-gpu/Cargo.toml", '    "Win32_Graphics_Gdi",', '    "Win32_Graphics_Gdi",\n    "Win32_Devices_Display",')
    edit(settings, "static FIRST_PERSON_FOV: AtomicU8 = AtomicU8::new(0);", '''static FIRST_PERSON_FOV: AtomicU8 = AtomicU8::new(0);
static FIRST_PERSON_FOV_SUPPORTED: AtomicBool = AtomicBool::new(false);
pub fn first_person_fov_supported() -> bool { FIRST_PERSON_FOV_SUPPORTED.load(Ordering::Relaxed) }
pub fn set_first_person_fov_supported() { FIRST_PERSON_FOV_SUPPORTED.store(true, Ordering::Relaxed); }''')
    edit("apps/larp/src/first_person_fov.rs", "            BASE.store(base, Ordering::Release);", "            BASE.store(base, Ordering::Release);\n            larp_hle::settings::set_first_person_fov_supported();")
    edit(settings, "    let text = match read_settings(&path) {", "    menu::argenlarp::graphics::load(&path);\n    let text = match read_settings(&path) {")
    # This module is visible to settings.rs only for startup UI preferences.
    edit(menu, "mod argenlarp;", "pub(super) mod argenlarp;")
    life = "crates/larp-hle/src/modules/lifecycle.rs"
    edit(life, "    // Mouse and keyboard (`gameinput::mnk`): buttons, the wheel, the cursor.",
         "    if let Some(handled) = crate::settings::pointer_message(hwnd, message, wparam, lparam) { return handled; }\n    // Mouse and keyboard (`gameinput::mnk`): buttons, the wheel, the cursor.")
    edit(life, "    super::gameinput::shutdown();", "    crate::settings::shutdown_ui();\n    super::gameinput::shutdown();")
    for name in ("appearance.rs", "settings_surface.rs", "compositor.rs", "bridge.rs", "window.rs", "tokens.rs", "motion.rs", "layout.rs", "graphics.rs"):
        changes["crates/larp-hle/src/settings/argenlarp/" + name] = (PORT / name).read_text(encoding="utf-8")
    for name in ("center.rs", "visibility.rs", "scope.rs", "measurement.rs"):
        changes["crates/larp-gpu/src/" + name] = (ROOT / "argenlarp-integration/vodka07" / name).read_text(encoding="utf-8")
    changes["Cargo.lock"] = (ROOT / "argenlarp-integration/vodka07/Cargo.lock").read_text(encoding="utf-8")
    edit("crates/larp-gpu/src/lib.rs", "pub mod overlay;", "pub mod overlay;\npub mod center;\npub mod visibility;\nmod scope;\npub mod measurement;")
    edit("crates/larp-gpu/src/dlss.rs", "fn ready(upscaler: u32) -> bool {", "pub fn ready(upscaler: u32) -> bool {")
    edit("crates/larp-gpu/src/dlss.rs", "pub(crate) fn dispatch_sizes()", "pub fn dispatch_sizes()")
    edit("crates/larp-hle/src/modules/gameinput/ps5_trigger.rs", "(5..10).map(|z| 2u32 << (3 * z)).sum()", "(5..10).map(|z| 2u32 << (3 * z)).sum::<u32>()")
    edit("crates/larp-gpu/src/dlssfg.rs", "fn offered_by(generator: Generator)", "pub fn offered_by(generator: Generator)")
    edit("crates/larp-gpu/src/host.rs", '        tracing::info!(\n            name,\n            vendor =', '''        crate::center::set_adapter(name, desc.VendorId, desc.DeviceId,
             selected.CheckInterfaceSupport(&IDXGIDevice::IID).ok().map(|v| v as u64));
        crate::scope::initialize(&selected);
        tracing::info!(
            name,
            vendor =''')
    edit("crates/larp-gpu/src/pipeline/make.rs", "let visible = !hide_banner &&", "let visible = crate::visibility::pipelines() && !hide_banner &&")
    edit("crates/larp-gpu/src/host.rs", "        crate::overlay::perf::frame();", "        crate::measurement::frame();\n        crate::overlay::perf::frame();")
    edit("crates/larp-gpu/src/overlay/perf.rs", "    PRESENTS.fetch_add(1, Ordering::Relaxed);", "    PRESENTS.fetch_add(1, Ordering::Relaxed);\n    crate::measurement::presented(1);")
    edit("crates/larp-gpu/src/overlay/perf.rs", "    PRESENTS.fetch_add(n, Ordering::Relaxed);", "    PRESENTS.fetch_add(n, Ordering::Relaxed);\n    crate::measurement::presented(n);")
    edit("crates/larp-gpu/src/overlay/perf.rs", "if let Some(shown) = shown {", "if let Some(shown) = shown.filter(|_| crate::visibility::generation()) {")
    edit("crates/larp-gpu/src/overlay/perf.rs", "if Size::of(toggles()) == Size::Off {", "if Size::of(toggles()) == Size::Off && !crate::center::is_open() {")
    edit("crates/larp-gpu/src/overlay/perf.rs", "if Size::of(t) == Size::Off {", "if Size::of(t) == Size::Off && !crate::center::is_open() {")
    edit("crates/larp-gpu/src/overlay/perf.rs", "        if start_worker() {", "        if Size::of(t) == Size::Off { return; }\n        if start_worker() {")
    changes["crates/larp-gpu/src/overlay/perf.rs"] += '''
pub fn center_summary() -> Vec<(String,String)> {
    let held=sampler::lock();
    let Some(s)=held.as_ref() else { return vec![("Native frame statistics".into(),"Collecting while F10 or F9 is open".into())]; };
    sampler::summary(s)
}
'''
    edit("crates/larp-gpu/src/overlay/perf.rs", "    static SAMPLER: Mutex<Option<Sampler>>", '''    pub(super) fn summary(s:&Sampler)->Vec<(String,String)> {
        let mut count=0;let mut total=0.0;
        for ms in s.minute.iter().rev(){if total>=1000.0{break;}total+=ms;count+=1;}
        let mut rows=Vec::new();
        if count>0 {rows.push(("Native rendered FPS / frame time".into(),format!("{:.1} / {:.2} ms",count as f32*1000.0/total,total/count as f32)));}
        if let Some([one,tenth,longest])=super::frame_lows(s.minute.iter().copied()) {
            rows.push(("1% low / 0.1% low".into(),format!("{:.1} / {:.1} FPS",1000.0/one,1000.0/tenth)));
            rows.push(("Longest source frame".into(),format!("{longest:.2} ms")));
        }
        rows
    }
    static SAMPLER: Mutex<Option<Sampler>>''')
    edit("crates/larp-gpu/src/overlay/perf.rs", "            // Reflex 2 Frame Warp metrics", "            // Reflex 2 Frame Warp metrics")
    edit(settings, '        press(TOGGLE);\n        for _ in 0..row {', '        press(TOGGLE);\n        input_with_keys(0, true, &[0x45]); input_with_keys(0, false, &[]);\n        input_with_keys(0, true, &[0x45]); input_with_keys(0, false, &[]);\n        input_with_keys(0, true, &[0x45]); input_with_keys(0, false, &[]);\n        input_with_keys(0, true, &[0x45]); input_with_keys(0, false, &[]);\n        let row = menu::argenlarp::test_option_row(&state(), Target::PanelScale);\n        for _ in 0..row {')
    edit(settings, '        press(TOGGLE);\n        press(CONFIRM);\n        press(RIGHT);\n        press(CONFIRM);\n        assert!(larp_gpu::rr::asked());', '        larp_gpu::center::set_adapter("NVIDIA test capability", 0x10de, 0x2d04, Some(1));\n        press(TOGGLE);\n        input_with_keys(0, true, &[0x45]); input_with_keys(0, false, &[]);\n        press(CONFIRM);\n        press(RIGHT);\n        press(CONFIRM);\n        assert!(larp_gpu::rr::asked());')
    # Keep native Windows caches scoped; never fall back to the unscoped legacy directory.
    blobs = "crates/larp-gpu/src/pipeline/blobs.rs"
    edit(blobs, '                } else {\n                    dir.join("blobs")\n                }',
         '                } else {\n                    dir.join(crate::scope::name().expect("scope checked before initialization"))\n                }')
    edit(blobs, "    let dir = DIR.get()?;\n    Some(", "    let dir = DIR.get()?;\n    if !crate::host::on_wine() && crate::scope::name().is_none() { return None; }\n    Some(")
    edit(blobs, '                    dir.join("blobs-pix")', '                    dir.join(if crate::host::on_wine() { "blobs-pix" } else { crate::scope::name().expect("scope checked before initialization") })')
    edit(blobs, '    let Some(dir) = entries() else { return Found::Absent };', '    let Some(dir) = entries() else { return crate::scope::memory_get(name).map_or(Found::Absent, |b| Found::Blob(Arc::from(b))); };')
    edit(blobs, 'fn queue(name: &str, blob: Arc<[u8]>, replace: bool) {', 'fn queue(name: &str, blob: Arc<[u8]>, replace: bool) {\n    if !crate::host::on_wine() && crate::scope::name().is_none() { crate::scope::memory_put(name, &blob); return; }')
    edit(blobs, 'entries().expect("pipeline cache has an entries directory")', '{ crate::scope::test_identity(); entries().expect("pipeline cache has an entries directory") }')
    edit("crates/larp-gpu/src/pipeline/host.rs", '        let res = unsafe { D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) };', '''        let res = if let Ok(path)=std::env::var("ARGENLARP_TEST_AGILITY") {
            use windows::core::{Interface,PCSTR};
            let path=std::ffi::CString::new(path).unwrap();
            unsafe {
                let mut sdk:Option<ID3D12SDKConfiguration1>=None;
                D3D12GetInterface(&CLSID_D3D12SDKConfiguration,&mut sdk).unwrap();
                let factory:ID3D12DeviceFactory=sdk.unwrap().CreateDeviceFactory(620,PCSTR(path.as_ptr().cast())).unwrap();
                let config:ID3D12DeviceConfiguration=factory.cast().unwrap();
                config.SerializeVersionedRootSignature(&desc,&mut blob,Some(&mut error))
            }
        } else { unsafe { D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) } };''')
    patch = []
    for member, text in changes.items():
        source = runtime / member
        before = original(member)
        patch.append(f"diff --git a/{member} b/{member}\n")
        if member not in tracked:
            patch.append("new file mode 100644\n")
        patch.extend(difflib.unified_diff(before.splitlines(True), text.splitlines(True), fromfile="a/" + member if member in tracked else "/dev/null", tofile="b/" + member))
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text(text, encoding="utf-8", newline="\n")
    output = ROOT / "argenlarp-integration/vodka07"
    data = "".join(patch).encode()
    (output / "runtime.patch").write_bytes(data)
    (output / "provenance.json").write_text(json.dumps(dict(upstream_commit=PIN, upstream_version="0.7.0",
        patch_sha256=hashlib.sha256(data).hexdigest(), license="GPL-3.0-or-later", runtime_executable="argenlarp.exe",
        files={p: hashlib.sha256(t.encode()).hexdigest() for p,t in changes.items()}), indent=2) + "\n", encoding="utf-8")
    print(json.dumps(dict(files=len(changes), patch_sha256=hashlib.sha256(data).hexdigest())))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("--refresh", action="store_true")
    args=parser.parse_args()
    integrate(args.runtime.resolve(),args.refresh)
