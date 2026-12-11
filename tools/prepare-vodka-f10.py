"""Reproduce argenlarp.exe from pinned VODKA plus the authorized F10/identity patch.

The official checkout is read-only. Cargo emits argenlarp.exe directly from the
derived VODKA workspace; the root ArgenLARP gameplay runtime is never built.
"""
from pathlib import Path
import argparse
import difflib
import hashlib
import json
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PIN = "901ec6ca149c3440dbd732abfc98f64d00438ffe"
INTEGRATION = ROOT / "argenlarp-integration/f10-integration"
MODIFIED = ("apps/larp/Cargo.toml", "apps/larp/build.rs", "apps/larp/src/main.rs", "crates/larp-hle/src/settings/menu.rs", "crates/larp-hle/src/settings.rs", "crates/larp-hle/src/modules/lifecycle.rs", "crates/larp-gpu/src/overlay.rs", "crates/larp-gpu/src/overlay/perf.rs", "crates/larp-gpu/src/pipeline.rs", "crates/larp-gpu/src/pipeline/make.rs")
MODIFIED += ("crates/larp-ultrawide/src/patches.rs",)
MODIFIED += ("crates/larp-gpu/src/pipeline/host.rs",)
UI = ("appearance.rs", "settings_surface.rs", "compositor.rs", "bridge.rs", "window.rs", "tokens.rs", "motion.rs", "layout.rs")
GPU_UI = ("appearance.rs", "settings_surface.rs", "dashboard.rs", "progress_motion.rs", "tokens.rs", "motion.rs", "panels.rs", "compilation.rs")
ADDED = tuple("crates/larp-hle/src/settings/argenlarp/" + name for name in UI) + tuple("crates/larp-gpu/src/overlay/argenlarp/" + name for name in GPU_UI)


class Source(str):
    """Fail closed when a pinned integration anchor disappears."""
    def replace(self, old, new, count=-1):
        assert old in self, f"Integration anchor missing: {old!r}"
        return Source(super().replace(old, new, count))

    def __add__(self, other):
        return Source(super().__add__(other))


def between(text, start, end):
    return text[text.index(start):text.index(end, text.index(start))]


def prepare(worktree, refresh=False, extract_painter=False):
    reference = ROOT / "upstream/vodka"
    git = lambda root, *args: subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()
    assert git(reference, "rev-parse", "HEAD") == PIN
    assert not git(reference, "status", "--porcelain=v1", "--untracked-files=all")
    assert worktree.resolve() != reference.resolve()
    assert git(worktree, "rev-parse", "HEAD") == PIN
    status = git(worktree, "status", "--porcelain=v1", "--untracked-files=all")
    if status:
        assert refresh, "Choose a clean separate build worktree; existing edits are never overwritten"
        for line in status.splitlines():
            changed = line.strip().split(" ", 1)[1].strip()
            assert changed in MODIFIED + ADDED or changed == "crates/larp-hle/src/settings/argenlarp/", "Unrelated worktree edits must be preserved"
        assert "mod argenlarp;" in (worktree / "crates/larp-hle/src/settings/menu.rs").read_text(encoding="utf-8")
    integration = INTEGRATION
    source = ROOT / "crates/larp-hle/src/settings/look.rs"
    original = source.read_text(encoding="utf-8") if extract_painter else ""
    if extract_painter:
        extract_appearance(original, integration)
    generated = (integration / "appearance.rs").read_text(encoding="utf-8")
    originals = {name: subprocess.check_output(["git", "-C", str(worktree), "show", "HEAD:" + name]).decode("utf-8").replace("\r\n", "\n") for name in MODIFIED}
    files = {name: Source(text) for name, text in originals.items()}
    assert files[MODIFIED[0]].count('name = "vodka"') == 1
    files[MODIFIED[0]] = files[MODIFIED[0]].replace('name = "vodka"', 'name = "argenlarp"')
    files[MODIFIED[1]] = files[MODIFIED[1]].replace("    build_id();", '''    build_id();
    println!("cargo:rerun-if-env-changed=ARGENLARP_PATCH_SHA256");
    let patch = std::env::var("ARGENLARP_PATCH_SHA256").expect("Use tools/build-argenlarp-runtime.ps1");
    assert!(patch.len() == 64 && patch.bytes().all(|b| b.is_ascii_hexdigit()), "Invalid integration patch digest");
    println!("cargo:rustc-env=ARGENLARP_PATCH_SHA256={patch}");''')
    files[MODIFIED[2]] = files[MODIFIED[2]].replace('name = "vodka",\n    version,', 'name = "argenlarp",\n    version = "0.5.4+argenlarp.f10",')
    files[MODIFIED[2]] = files[MODIFIED[2]].replace('about = "VODKA — Run an Xbox Series title natively on Windows"', 'about = "ArgenLARP — VODKA v0.5.4 runtime with original ArgenLARP F10"')
    files[MODIFIED[2]] = files[MODIFIED[2]].replace('#[derive(Parser)]', '#[used]\nstatic INTEGRATION_ID: &str = concat!("ARGENLARP-INTEGRATION:", env!("ARGENLARP_PATCH_SHA256"), ";");\n\n#[derive(Parser)]', 1)
    files[MODIFIED[2]] = files[MODIFIED[2]].replace('    tracing::info!(build = std::hint::black_box(BUILD_ID), "vodka build");', '    tracing::info!(build = std::hint::black_box(BUILD_ID), "vodka build");\n    tracing::info!(integration = std::hint::black_box(INTEGRATION_ID), "ArgenLARP F10 integration");')
    text = files[MODIFIED[3]]
    module = "argenlarp/bridge.rs"
    text = text.replace("use super::{Pick, QUEUED, State, file, save, state};", f'use super::{{Pick, QUEUED, State, file, save, state}};\n#[path = "{module}"]\nmod argenlarp;')
    text = text.replace("    open: bool,", "    open: bool,\n    center: argenlarp::Center,", 1)
    text = text.replace("            close(s);\n        } else {\n            s.menu.open = true;", "            if argenlarp::can_close(s) { close(s); } else { show(s); }\n        } else {\n            s.menu.open = true;", 1)
    text = text.replace("            s.menu.open = true;", "            s.menu.open = true;\n            argenlarp::opened(s);", 1)
    text = text.replace("    if !s.menu.open {", "    if s.menu.open && argenlarp::raw_input(s, raw_vks) { show(s); return true; }\n    if !s.menu.open {", 1)
    text = text.replace("        act_on(s, act);", "        argenlarp::act_on(s, act);", 1)
    text = text.replace("fn close(s: &mut State) {", "fn close(s: &mut State) {\n    argenlarp::close(s);", 1)
    text = text.replace("fn show(s: &State) {", "fn show_native(s: &State) {", 1)
    text = text.replace("/// The panel for the menu as it stands, shown from the next present.", "fn show(s: &State) {\n    if !argenlarp::show(s) { show_native(s); }\n}\n\n/// The upstream text fallback for the same menu/input owner.", 1)
    assert text.count("mod argenlarp;") == 1 and text.count("fn show_native(") == 1
    files[MODIFIED[3]] = text
    apply_ui(files)
    for name in ADDED:
        files[name] = (integration / Path(name).name).read_text(encoding="utf-8")
    patch = ""
    for name, text in files.items():
        patch += f"diff --git a/{name} b/{name}\n"
        if name not in originals:
            patch += "new file mode 100644\n"
        patch += "".join(difflib.unified_diff(originals.get(name, "").splitlines(keepends=True), text.splitlines(keepends=True), fromfile="a/" + name if name in originals else "/dev/null", tofile="b/" + name))
    patch_bytes = patch.encode("utf-8")
    (integration / "argenlarp-runtime.patch").write_bytes(patch_bytes)
    for name, text in files.items():
        destination = worktree / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text, encoding="utf-8", newline="\n")
    previous = json.loads((integration / "port-provenance.json").read_text(encoding="utf-8"))
    record = {
        "architecture": "VODKA v0.5.4 engine with original ArgenLARP F10 and native executable identity",
        "upstream_reference_unchanged": True, "upstream_commit": PIN,
        "upstream_modified_files": list(MODIFIED), "integration_sources": list(ADDED),
        "original_painter_source": "crates/larp-hle/src/settings/look.rs",
        "original_painter_sha256": hashlib.sha256(source.read_bytes()).hexdigest() if extract_painter else previous["original_painter_sha256"],
        "extracted_painter_sha256": hashlib.sha256(generated.encode()).hexdigest(),
        "patch": "argenlarp-runtime.patch", "patch_sha256": hashlib.sha256(patch_bytes).hexdigest(),
        "runtime_executable": "argenlarp.exe", "package_path": "runtime/argenlarp.exe",
        "cli_version": "argenlarp 0.5.4+argenlarp.f10",
        "runtime_binary_is_pristine": False, "injection": False, "second_F10_owner": False,
        "source_files": {name: hashlib.sha256(text.encode()).hexdigest() for name, text in files.items()},
    }
    (integration / "port-provenance.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    assert not git(reference, "status", "--porcelain=v1", "--untracked-files=all")
    print(json.dumps(record, indent=2))


def apply_ui(files):
    """Focused UI adaptations over exact upstream functions; engine algorithms stay intact."""
    menu = MODIFIED[3]
    # Process the main action latch even when raw keys changed tabs/search.
    files[menu] = files[menu].replace("if s.menu.open && argenlarp::raw_input(s, raw_vks) { show(s); return true; }", "if s.menu.open && argenlarp::raw_input(s, raw_vks) { s.menu.held = held; show(s); return true; }")
    files[menu] += '''
pub fn pointer_message(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    argenlarp::pointer_message(hwnd, message, wparam, lparam)
}
pub fn shutdown_ui() { argenlarp::window::shutdown(); }
'''
    settings = "crates/larp-hle/src/settings.rs"
    files[settings] = files[settings].replace("    input_with_keys,", "    input_with_keys, pointer_message, shutdown_ui,")
    # The upstream test navigates its old single-page menu and commits on Enter.
    # Exercise the same real RR setter through the integrated draft + F5 owner.
    files[settings] = files[settings].replace("        press(TOGGLE);\n        press(CONFIRM);\n        press(RIGHT);\n        press(CONFIRM);", "        press(TOGGLE);\n        assert!(input_with_keys(0, true, &[0x45])); // Graphics tab\n        input_with_keys(0, false, &[]);\n        press(DOWN); press(DOWN); // past Apply/Cancel to RR\n        press(RIGHT);\n        assert!(!larp_gpu::rr::asked(), \"draft must not apply early\");\n        assert!(input_with_keys(0, true, &[0x74]));\n        input_with_keys(0, false, &[]);")
    files[settings] = files[settings].replace("        press(CONFIRM);\n        press(LEFT);\n        press(CONFIRM);\n        assert!(!larp_gpu::rr::asked());", "        press(LEFT);\n        assert!(larp_gpu::rr::asked(), \"draft must not apply early\");\n        assert!(input_with_keys(0, true, &[0x74]));\n        input_with_keys(0, false, &[]);\n        assert!(!larp_gpu::rr::asked());")
    portable_test = "crates/larp-ultrawide/src/patches.rs"
    files[portable_test] = files[portable_test].replace('        std::fs::write("/tmp/out_patch.bin", &new).unwrap();', '        let path=std::env::temp_dir().join(format!("argenlarp-output-patch-{}.bin",std::process::id()));\n        std::fs::write(&path,&new).unwrap();\n        assert_eq!(std::fs::read(&path).unwrap(),new);\n        std::fs::remove_file(path).unwrap();')
    # Cargo unit binaries do not export the product's Agility selectors. Select
    # the same SDK explicitly for this test; no production serializer changes.
    host_test = "crates/larp-gpu/src/pipeline/host.rs"
    files[host_test] = files[host_test].replace("        let res = unsafe { D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) };", '''        let res = if let Ok(path)=std::env::var("ARGENLARP_TEST_AGILITY") {
            use windows::core::{Interface,PCSTR};
            let path=std::ffi::CString::new(path).unwrap();
            unsafe {
                let mut sdk:Option<ID3D12SDKConfiguration1>=None;
                D3D12GetInterface(&CLSID_D3D12SDKConfiguration,&mut sdk).unwrap();
                let sdk=sdk.unwrap();
                let factory:ID3D12DeviceFactory=sdk.CreateDeviceFactory(620,PCSTR(path.as_ptr().cast())).unwrap();
                let config:ID3D12DeviceConfiguration=factory.cast().unwrap();
                config.SerializeVersionedRootSignature(&desc,&mut blob,Some(&mut error))
            }
        } else { unsafe { D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) } };''')
    life="crates/larp-hle/src/modules/lifecycle.rs"
    files[life]=files[life].replace("    // Mouse and keyboard (`gameinput::mnk`): buttons, the wheel, the cursor.", "    if let Some(handled) = crate::settings::pointer_message(hwnd, message, wparam, lparam) { return handled; }\n    // Mouse and keyboard (`gameinput::mnk`): buttons, the wheel, the cursor.")
    files[life]=files[life].replace("    super::gameinput::shutdown();", "    crate::settings::shutdown_ui();\n    larp_gpu::overlay::shutdown_ui();\n    super::gameinput::shutdown();")
    files[life]=files[life].replace("    if message == wm::WM_SYSCOMMAND && wparam & 0xFFF0 == wm::SC_CLOSE as usize {", "    if message == wm::WM_CLOSE || (message == wm::WM_SYSCOMMAND && wparam & 0xFFF0 == wm::SC_CLOSE as usize) {")
    overlay="crates/larp-gpu/src/overlay.rs"
    files[overlay]=files[overlay].replace("pub mod perf;", '#[path="overlay/argenlarp/panels.rs"]\nmod argenlarp;\n#[path="overlay/argenlarp/compilation.rs"]\npub mod compilation;\npub mod perf;')
    files[overlay]=files[overlay].replace("        let look = Look::corner(corner_scale(height));", "        let mut look = Look::corner(corner_scale(height));\n        let (base_w,base_h)=size(panel,&Look::corner(1.0));\n        look.scale=look.scale.min(width as f32/(base_w+2*CORNER_INSET) as f32).min(height as f32/(base_h+2*CORNER_INSET) as f32);")
    files[overlay]=files[overlay].replace("    slot.shown.store(true, Ordering::Release);", "    argenlarp::slide(place as usize, Some(true));\n    slot.shown.store(true, Ordering::Release);")
    files[overlay]=files[overlay].replace("    SLOTS[place as usize].shown.store(false, Ordering::Release);", "    argenlarp::slide(place as usize, Some(false));\n    if argenlarp::slide(place as usize, None) == 0.0 { SLOTS[place as usize].shown.store(false, Ordering::Release); }")
    files[overlay]=files[overlay].replace("        let (x, y) = match place {", "        let visibility = super::argenlarp::slide(place as usize, None);\n        if visibility <= 0.0 { SLOTS[place as usize].shown.store(false, std::sync::atomic::Ordering::Release); return None; }\n        let (x, y) = match place {")
    files[overlay]=files[overlay].replace("unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, None) };", '''let visible_width=(f.Width as f32*visibility).round().clamp(1.0,f.Width as f32) as u32;
        let clip=D3D12_BOX{left:0,top:0,front:0,right:visible_width,bottom:f.Height,back:1};
        unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, Some(&clip)) };''')
    files[overlay]=files[overlay].replace("fn raster(panel: &Panel, look: Look) -> Picture {", "fn raster(panel: &Panel, look: Look) -> Picture {\n    if let Some(picture) = argenlarp::raster(panel, look) { return picture; }\n    raster_fallback(panel, look)\n}\nfn raster_fallback(panel: &Panel, look: Look) -> Picture {")
    files[overlay]=files[overlay].replace("fn size(panel: &Panel, look: &Look) -> (u32, u32) {", "fn size(panel: &Panel, look: &Look) -> (u32, u32) {\n    if let Some(size)=argenlarp::dimensions(panel) {return size;}" )
    files[overlay]=files[overlay].replace("    put(Place::Top, panel);", "    argenlarp::prepare_top(&panel);\n    mark_shown(Place::Top);")
    files[overlay]=files[overlay].replace("        if place == Place::Corner && perf::off_present() {", "        if place == Place::Top { let ready=super::argenlarp::top_drawn((width,height,format))?; return record_prepared(list,back,width,height,place,&ready); }\n        if place == Place::Corner && perf::off_present() {")
    files[overlay]=files[overlay].replace(".unwrap_or(OverlayPalette::EMBER)", ".unwrap_or_else(|| OverlayPalette { bg: argenlarp::tokens::array(argenlarp::tokens::BACKGROUND), bg_elevated: argenlarp::tokens::array(argenlarp::tokens::SURFACE), surface: argenlarp::tokens::array(argenlarp::tokens::RAISED), surface_hover: argenlarp::tokens::array(argenlarp::tokens::RAISED), border: argenlarp::tokens::array(argenlarp::tokens::BORDER), border_strong: argenlarp::tokens::array(argenlarp::tokens::BORDER), fg: argenlarp::tokens::array(argenlarp::tokens::TEXT), fg_muted: argenlarp::tokens::array(argenlarp::tokens::MUTED), fg_subtle: argenlarp::tokens::array(argenlarp::tokens::MUTED), accent: argenlarp::tokens::array(argenlarp::tokens::ACCENT), ok: argenlarp::tokens::array(argenlarp::tokens::SUCCESS), warn: argenlarp::tokens::array(argenlarp::tokens::WARNING), danger: argenlarp::tokens::array(argenlarp::tokens::ERROR) })")
    files[overlay] += '''
static ENDING_UI: AtomicBool = AtomicBool::new(false);
pub fn shutdown_ui() { ENDING_UI.store(true, Ordering::Release); compilation::wake_progress(); hide(); hide_corner(); hide_top(); perf::shutdown_ui(); argenlarp::clear_top(); }
pub(crate) fn ui_ending() -> bool { ENDING_UI.load(Ordering::Acquire) }
fn finish_hidden(place: Place) {
    let _changing=CHANGING.lock().unwrap_or_else(|e|e.into_inner());
    if argenlarp::slide(place as usize,None) > 0.0 { return; }
    SLOTS[place as usize].shown.store(false,Ordering::Release);
    SHOWN.store(SLOTS.iter().any(|s|s.shown.load(Ordering::Acquire)),Ordering::Release);
    if place==Place::Corner { perf::release_hidden(); }
    if place==Place::Top { argenlarp::clear_top(); }
}
'''
    files[overlay]=files[overlay].replace("SLOTS[place as usize].shown.store(false, std::sync::atomic::Ordering::Release); return None;", "super::finish_hidden(place); return None;")
    files[overlay]=files[overlay].replace("        if place == Place::Top { let ready=", "        if super::argenlarp::slide(place as usize,None)<=0.0 { super::finish_hidden(place); return None; }\n        if place == Place::Top { let ready=")
    # A progress glint is copied from the actual accent strip in the retained upload.
    # Only root/UI copy commands change: no game PSOs, shaders or descriptors.
    files[overlay]=files[overlay].replace("        Some(buffer.clone())\n    }\n}", '''        if place==Place::Top {
            if let Some((phase,progress))=super::compilation::animation() {
                if let Some(([sx,sy,sw,sh],[dx,dy]))=super::argenlarp::progress_motion::glint(f.Width,visible_width,phase,progress) {
                    let src=D3D12_BOX{left:sx,top:sy,front:0,right:sx+sw,bottom:sy+sh,back:1};
                    unsafe{list.CopyTextureRegion(&to,x+dx,y+dy,0,&from,Some(&src));}
                }
            }
            if let Some(progress)=super::compilation::completion() {
                let k=f.Width as f32/600.0;
                let len=(556.0*k*progress).min(visible_width.saturating_sub((22.0*k) as u32) as f32).round() as u32;
                let segment=(60.0*k).round().max(1.0) as u32;
                let start=(22.0*k) as u32;
                let sy=(3.0*k) as u32;
                for along in (0..len).step_by(segment as usize) {
                    let n=segment.min(len-along);
                    let src=D3D12_BOX{left:start,top:sy,front:0,right:start+n,bottom:((6.0*k) as u32).max(sy+1),back:1};
                    unsafe{list.CopyTextureRegion(&to,x+start+along,y+(83.0*k) as u32,0,&from,Some(&src));}
                }
            }
        }
        Some(buffer.clone())
    }
}''',1)
    perf="crates/larp-gpu/src/overlay/perf.rs"
    files[perf]=files[perf].replace("const COLUMNS: u16 = 30;", "const COLUMNS: u16 = 42;")
    files[perf]=files[perf].replace("let mut work = WAKE.wait_while(work, |work| !work.changed)", "let mut work = WAKE.wait_while(work, |work| !work.changed && !super::super::ui_ending())")
    files[perf]=files[perf].replace("                work.changed = false;", "                if super::super::ui_ending() { return; }\n                work.changed = false;")
    files[perf]=files[perf].replace("        if Size::of(toggles()) == Size::Off {", "        if super::super::ui_ending() || Size::of(toggles()) == Size::Off {")
    files[perf]=files[perf].replace("let mut rows = vec![Row { band: Band::Head, spans: head }];", '''let mut rows = vec![Row { band: Band::Title, spans: vec![span(0, "ARGENLARP  /  RUNTIME", Tone::Heading)] }, Row { band: Band::Head, spans: head }];''')
    files[perf]=files[perf].replace("            // The frames' times, a bar each", '            rows.push(Row { band: Band::Title, spans: vec![span(0, "FRAME PACING / LAST MINUTE", Tone::Dim)] });\n            // The frames\' times, a bar each')
    files[perf]=files[perf].replace('            rows.push(line("RAM",', '            rows.push(Row { band: Band::Title, spans: vec![span(0, "MEMORY / RESIDENT ALLOCATIONS", Tone::Dim)] });\n            rows.push(line("RAM",')
    files[perf]=files[perf].replace('            let [made, loaded, making, waiting] = crate::pipeline::host_counts();', '''            rows.push(Row { band: Band::Title, spans: vec![span(0, "SHADERS / PIPELINES", Tone::Dim)] });
            let (hits,misses) = crate::shader_cache::stats();
            rows.push(line("Shader cache hits", hits.to_string(), Tone::Text));
            rows.push(line("Translation misses", misses.to_string(), Tone::Text));
            let [made, loaded, making, waiting] = crate::pipeline::host_counts();
            rows.push(line("New PSO creations", made.to_string(), Tone::Text));
            rows.push(line("PSO loads from cache", loaded.to_string(), Tone::Text));''')
    files[perf]=files[perf].replace('            Panel { columns: COLUMNS, rows }\n', '            rows.push(line("F9", "Compact / Details / Hidden", Tone::Dim));\n            Panel { columns: COLUMNS, rows }\n')
    files[perf]=files[perf].replace('            rows.push(line("pipelines", format!("{}", made + loaded), Tone::Value));', '''            rows.push(line("pipelines", format!("{}", made + loaded), Tone::Value));
            if let Some(s)=super::super::compilation::snapshot() {
                rows.push(line("Pending / active",format!("{} / {}",s.pending,s.active),Tone::Text));
                if s.failed>0 {rows.push(line("Failed attempts",s.failed.to_string(),Tone::Fixed));}
            }''')
    files[perf] += '''
pub fn shutdown_ui() { sampler::clear(); sampler::wake_shutdown(); }
pub(super) fn release_hidden() { sampler::release_hidden(); }
'''
    files[perf]=files[perf].replace("    fn start_worker() -> bool {", "    pub(super) fn wake_shutdown() { WAKE.notify_all(); }\n    fn start_worker() -> bool {")
    files[perf]=files[perf].replace("    static WORKER: OnceLock<bool> = OnceLock::new();", "    static WORKER: OnceLock<bool> = OnceLock::new();\n    static WORKER_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);")
    files[perf]=files[perf].replace("                Ok(_) => true,", "                Ok(thread) => { *WORKER_THREAD.lock().unwrap_or_else(|e|e.into_inner())=Some(thread); true },")
    files[perf]=files[perf].replace("    pub(super) fn wake_shutdown() { WAKE.notify_all(); }", "    pub(super) fn wake_shutdown() {\n        { let mut work=WORK.lock().unwrap_or_else(|e|e.into_inner()); work.changed=true; WAKE.notify_all(); }\n        let thread=WORKER_THREAD.lock().unwrap_or_else(|e|e.into_inner()).take();\n        if let Some(thread)=thread { let _=thread.join(); }\n    }")
    # Session generations must never return to zero while a previous worker is in flight.
    files[perf]=files[perf].replace("            std::mem::take(&mut *work)", "            let session=work.session.wrapping_add(1);\n            let previous=std::mem::take(&mut *work);\n            work.session=session;\n            previous")
    files[perf]=files[perf].replace("            let previous=std::mem::take(&mut *work);", "            let mut previous=std::mem::take(&mut *work);\n            if !super::super::ui_ending() { work.drawn=previous.drawn.take(); work.output=previous.output; }")
    files[perf]=files[perf].replace("                    && work.spare.is_none()", "                    && work.spare.is_none() && work.session == session")
    files[perf]=files[perf].replace("    pub(super) fn clear() {", "    pub(super) fn release_hidden() {\n        let previous={let mut work=WORK.lock().unwrap_or_else(|e|e.into_inner()); work.output=None; work.drawn.take()};\n        drop(previous);\n    }\n    pub(super) fn clear() {")
    # Hold the final cached picture during exit; in-flight lists retain COM clones.
    files[perf]=files[perf].replace("        if Size::of(work.session) == Size::Off {\n            return None;\n        }", "        if super::super::ui_ending() { return None; }")
    files[perf] += '''
#[cfg(test)]
mod argenlarp_lifecycle_tests {
    use super::*;
    #[test]
    fn f9_toggle_1000_cycles_releases_the_sampler_and_never_reopens() {
        TOGGLES.store(Size::Off as u32, Ordering::Release);
        for _ in 0..1000 {
            toggle(); assert_eq!(Size::of(toggles()), Size::Simple);
            sampler::frame();
            toggle(); assert_eq!(Size::of(toggles()), Size::Full);
            sampler::frame();
            toggle(); assert_eq!(Size::of(toggles()), Size::Off);
            assert!(sampler::lock().is_none());
            sampler::frame();
            assert!(sampler::lock().is_none());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        super::super::finish_hidden(super::super::Place::Corner);
        assert!(!super::super::SLOTS[super::super::Place::Corner as usize].shown.load(Ordering::Acquire));
        assert!(!super::super::shown(), "closed before the first upload must also retire global visibility");
        super::super::ENDING_UI.store(true,Ordering::Release);
        shutdown_ui();
        super::super::ENDING_UI.store(false,Ordering::Release);
    }
}
'''
    pipeline="crates/larp-gpu/src/pipeline.rs"
    files[pipeline] += '''
pub(crate) fn compilation_observation() -> (bool,bool,bool) { make::compilation_observation() }
'''
    make="crates/larp-gpu/src/pipeline/make.rs"
    files[make]=files[make].replace("    fn make(&self) {", "    fn make(&self) {\n        let mut ui_attempt = crate::overlay::compilation::TELEMETRY.attempt();")
    files[make]=files[make].replace("        let compute = made.is_some() && self.computes();", "        ui_attempt.failed = made.is_none();\n        let compute = made.is_some() && self.computes();")
    files[make]=files[make].replace("static FINISHED: AtomicU64 = AtomicU64::new(0);", "static FINISHED: AtomicU64 = AtomicU64::new(0);\npub(crate) fn compilation_observation() -> (bool,bool,bool) { (HOLD.load(Ordering::Relaxed), AT_PHASES.load(Ordering::Relaxed), LISTED_QUEUED.load(Ordering::Relaxed)) }")
    files[make]=files[make].replace("            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);", "            crate::overlay::compilation::TELEMETRY.queued();\n            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);")
    files[make]=files[make].replace("        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {\n            p.make();", "        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {\n            crate::overlay::compilation::TELEMETRY.queued();\n            p.make();")
    files[make]=files[make].replace('        let mut shown: Option<(u64, u64)> = None;', '''        let mut shown: Option<(u64, u64)> = None;
        let mut ui_batch = crate::overlay::compilation::Batch::new(Instant::now());
        let ui_started = Instant::now();
        let _=crate::overlay::compilation::PROGRESS_THREAD.set(std::thread::current());''')
    files[make]=files[make].replace("            std::thread::sleep(Duration::from_millis(250));", "            if WAITING.load(Ordering::Relaxed)==0 && !HOLD.load(Ordering::Relaxed) && !ui_batch.banner(Instant::now()) { std::thread::park(); } else { std::thread::park_timeout(Duration::from_millis(250)); }")
    files[make]=files[make].replace("            let waiting = WAITING.load(Ordering::Relaxed);", '''            if crate::overlay::ui_ending() { break; }
            let ui_now=Instant::now();
            if let Some(ui_snapshot)=crate::overlay::compilation::snapshot() {
                ui_batch.update(ui_snapshot,ui_now);
                if ui_batch.banner(ui_now) {crate::overlay::show_at_top(crate::overlay::compilation::panel(&ui_batch,ui_snapshot,ui_started.elapsed().as_secs_f32().fract()));} else {crate::overlay::hide_top();}
            }
            let waiting = WAITING.load(Ordering::Relaxed);''',1)
    files[make]=files[make].replace("                        crate::overlay::hide_top();", "                        // Completion card expires through the UI batch state.")
    files[make]=files[make].replace("                crate::overlay::show_at_top(progress_panel(made, of));", "                // UI is updated above from an atomic telemetry snapshot.")
    # Lazy pipeline mode never starts listed(), so reuse its same progress owner.
    files[make]=files[make].replace("pub(crate) fn created(p: Pending) -> Arc<Pending> {", "pub(crate) fn created(p: Pending) -> Arc<Pending> {\n    if lazy_pipelines() { static UI: std::sync::Once = std::sync::Once::new(); UI.call_once(progress); }")


def extract_appearance(original, integration):
    view = "#[derive(Clone, Copy)]\n" + between(original, "enum Control {", "/// The sizes of the new look's text")
    view = view.replace("enum Control {", "pub(super) enum Control {").replace("enum Line {", "pub(super) enum Line {")
    view = view.replace("struct View {", "pub(super) struct View {").replace("struct Words {", "pub(super) struct Words {")
    view = re.sub(r"(?m)^    motion: larp_gpu::overlay::motion::Policy,\n", "", view)
    view = re.sub(r"(?m)^    (\w+):", r"    pub(super) \1:", view)
    painting = original[original.index("type Rgb ="):original.index("\n#[cfg(test)]\nmod tests {", original.index("type Rgb ="))]
    motion = between(painting, "fn motion_target(v:", "/// The reference's measures scaled")
    painting = painting.replace(motion, "")
    painting = painting.replace("larp_core::i18n::char_width(c)", "char_width(c)")
    painting = painting.replace('(t("menu.choice.on"), t("menu.choice.off"))', '("ON", "OFF")')
    painting = painting.replace("fn paint(v:", "pub(super) fn paint(v:")
    header = "//! Original ArgenLARP F10 GDI painter extracted from settings/look.rs (GPL-3.0-or-later).\n//! Generated by tools/prepare-vodka-f10.py. Native window transport replaces GPU coupling.\n#![allow(dead_code)]\nuse std::{collections::HashMap, ffi::c_void};\nfn char_width(ch: char) -> usize { if (ch as u32) >= 0x2E80 { 2 } else { 1 } }\n"
    generated = header + view + painting
    (integration / "appearance.rs").write_text(generated, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("worktree", type=Path)
    parser.add_argument("--refresh", action="store_true")
    parser.add_argument("--extract-painter", action="store_true", help="Explicitly regenerate the bundled painter from the original ArgenLARP UI")
    args = parser.parse_args()
    prepare(args.worktree, args.refresh, args.extract_painter)
