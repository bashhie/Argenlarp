"""Apply the functional continuation over the preserved Whiskey candidate.

The VODKA/F10 foundation and reference remain unchanged. Re-seal with
tools/whiskey/candidate.py after applying; this script never touches a cache.
"""
from pathlib import Path
import argparse
import shutil

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "argenlarp-integration/f10-integration"


def apply(runtime):
    def edit(name, before, after):
        p = runtime / name
        text = p.read_text(encoding="utf-8")
        if after in text:
            return
        if text.count(before) != 1:
            raise ValueError(f"Repair anchor is not unique: {name}: {before[:80]}")
        p.write_text(text.replace(before, after, 1), encoding="utf-8", newline="\n")

    for name in ("bridge.rs", "graphics.rs", "layout.rs", "compositor.rs", "window.rs", "appearance.rs", "settings_surface.rs"):
        shutil.copyfile(UI / name, runtime / "crates/larp-hle/src/settings/argenlarp" / name)
    edit("crates/larp-game/src/settings.rs", '            c("1664x936", size(1664, 936)),', '            c("1664x936", size(1664, 936)),\n            c("1600x900", size(1600, 900)),')
    edit("crates/larp-game/src/settings.rs", 'w * 10 == h * 16 || (w, h) == (3440, 1440)', 'w * 10 == h * 16 || (w, h) == (3440, 1440) || (w, h) == (1600, 900)')

    overlay = "crates/larp-gpu/src/overlay.rs"
    folder = runtime / "crates/larp-gpu/src/overlay/argenlarp"
    folder.mkdir(exist_ok=True)
    for name in ("appearance.rs", "settings_surface.rs", "dashboard.rs", "tokens.rs", "layout.rs"):
        shutil.copyfile(UI / name, folder / name)
    # Reuse the recovered ArgenLARP adapter and painter, retaining all runtime
    # sampler data and the existing D3D12 upload/fence lifetime owner.
    adapter = (UI / "panels.rs").read_text(encoding="utf-8")
    adapter = adapter[adapter.index("fn label("):adapter.index("pub(super) fn dimensions(")]
    adapter = adapter.replace("super::Row", "Row").replace("super::Tone", "Tone")
    (folder / "f9.rs").write_text('''//! Recovered native ArgenLARP F9 surface; no second input or sampler owner.
mod appearance;
mod dashboard;
mod layout;
mod tokens;
use super::{Band, Panel, Picture, Look, Row, Tone};
''' + adapter + '''
pub(super) fn dimensions(panel: &Panel) -> Option<(u32,u32)> {
    (panel.rows.first().map(label) == Some("ARGENLARP  /  RUNTIME"))
        .then(|| dashboard::diagnostic_size(&diagnostics(panel)))
}
pub(super) fn raster(panel: &Panel, look: Look) -> Option<Picture> {
    dimensions(panel)?;
    let (width,height,pixels)=dashboard::diagnostics(&diagnostics(panel),look.scale)?;
    Some(Picture{width,height,pixels:pixels.into_iter().map(|[r,g,b,_]|[r,g,b]).collect()})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovered_f9_preserves_native_and_presented_metrics() {
        use crate::overlay::Span;
        let span=|text:&str|Span{column:0,text:text.into(),tone:Tone::Text};
        let panel=Panel{columns:30,rows:vec![
            Row{band:Band::Title,spans:vec![span("ARGENLARP  /  RUNTIME")]},
            Row{band:Band::Head,spans:vec![span("30"),span("(60)"),span("33.3 ms")]},
        ]};
        let d=diagnostics(&panel);
        assert_eq!(d.fps,"30");assert_eq!(d.displayed.as_deref(),Some("60"));assert!(d.compact);
        let image=raster(&panel,Look::corner(1.0)).unwrap();
        assert_eq!((image.width,image.height),(568,214));
        assert_eq!(image.pixels.len(),568*214);
    }
}
''', encoding="utf-8", newline="\n")
    edit(overlay, "mod font;", '#[path="overlay/argenlarp/f9.rs"]\nmod argenlarp_f9;\nmod font;')
    edit(overlay, "fn size(panel: &Panel, look: &Look) -> (u32, u32) {", "fn size(panel: &Panel, look: &Look) -> (u32, u32) {\n    if let Some(size)=argenlarp_f9::dimensions(panel) { return size; }")
    edit(overlay, "fn raster(panel: &Panel, look: Look) -> Picture {", "fn raster(panel: &Panel, look: Look) -> Picture {\n    if let Some(picture)=argenlarp_f9::raster(panel,look) { return picture; }")
    perf = "crates/larp-gpu/src/overlay/perf.rs"
    edit("crates/larp-gpu/src/dlss.rs", '    said.join(" ")', '''    let count=EVALUATED.load(Relaxed);
    if count>0 { said.push(format!("{count} successful NGX evaluations since the diagnostic reset; input/output in Render / output.")); }
    else if asked==DLSS && ready(DLSS) { said.push("Provider initialized; no successful NGX evaluation yet.".into()); }
    said.join(" ")''')
    edit(perf, "let mut rows = vec![Row { band: Band::Head, spans: head }];", 'let mut rows = vec![Row { band: Band::Title, spans: vec![span(0,"ARGENLARP  /  RUNTIME",Tone::Heading)] }, Row { band: Band::Head, spans: head }];')
    edit(perf, '            rows.push(line("RAM",', '            rows.push(Row{band:Band::Title,spans:vec![span(0,"MEMORY / RESIDENT ALLOCATIONS",Tone::Dim)]});\n            rows.push(line("RAM",')
    edit(perf, '            let [made, loaded, making, waiting] = crate::pipeline::host_counts();', '            rows.push(Row{band:Band::Title,spans:vec![span(0,"SHADERS / PIPELINES",Tone::Dim)]});\n            let (hits,misses)=crate::shader_cache::stats();\n            rows.push(line("Shader cache hits",hits.to_string(),Tone::Text));\n            rows.push(line("Translation misses",misses.to_string(),Tone::Text));\n            let [made, loaded, making, waiting] = crate::pipeline::host_counts();')
    edit(perf, "            let head = &panel.rows[0].spans;", "            let head = &panel.rows.iter().find(|r|r.band==Band::Head).unwrap().spans;")
    edit(perf, '            assert_eq!(panel.rows[0].spans[0].text, "40");', '            assert_eq!(panel.rows.iter().find(|r|r.band==Band::Head).unwrap().spans[0].text, "40");')
    host = "crates/larp-gpu/src/host.rs"
    edit(host, "    if TEARING.load(Ordering::Relaxed) { DXGI_PRESENT_ALLOW_TEARING }", "    if TEARING.load(Ordering::Relaxed) && crate::center::allow_tearing() { DXGI_PRESENT_ALLOW_TEARING }")
    edit(host, "pub(crate) fn vsync_requested() -> bool {", "pub(crate) fn vsync_requested() -> bool {\n    if let Some(on)=crate::center::vsync_override() { return on; }")
    edit(host, "    if result.0 == 0 {\n        return;", "    if result.0 == 0 {\n        let size=SWAPCHAIN_SIZE.load(Ordering::Acquire);\n        if size!=0 { crate::center::output_presented((size>>32) as u32,size as u32); }\n        return;")
    center = runtime / "crates/larp-gpu/src/center.rs"
    text = center.read_text(encoding="utf-8")
    if "pub fn output_rows()" not in text:
        text += '''
static PRESENTED_OUTPUT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) fn output_presented(width:u32,height:u32) {
    let size=(u64::from(width)<<32)|u64::from(height);
    if PRESENTED_OUTPUT.load(Relaxed)!=size && PRESENTED_OUTPUT.swap(size,Relaxed)!=size {
        println!("ARGENLARP_OUTPUT_PRESENTED:{width}x{height}");
    }
}
pub fn output_rows()->Vec<(String,String)> {
    let size=PRESENTED_OUTPUT.load(Relaxed);
    if size==0 { return vec![("Presented output".into(),"Awaiting successful presentation".into())]; }
    let (w,h)=(size>>32,size&0xffff_ffff);
    let gcd=|mut a:u64,mut b:u64|{while b!=0{(a,b)=(b,a%b);}a};let d=gcd(w,h).max(1);
    vec![("Presented output".into(),format!("{w}x{h}")),("Output aspect ratio".into(),format!("{}:{}",w/d,h/d))]
}
'''
        text = text.replace("    let mut rows = Vec::new();", "    let mut rows = output_rows();", 1)
        center.write_text(text, encoding="utf-8", newline="\n")
    text = center.read_text(encoding="utf-8")
    if "pub fn set_presentation_policy" not in text:
        text += '''
static VSYNC_OVERRIDE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static ALLOW_TEARING: AtomicBool = AtomicBool::new(true);
pub fn set_presentation_policy(vsync:u8,tearing:bool) {
    VSYNC_OVERRIDE.store(vsync.min(2),Relaxed);ALLOW_TEARING.store(tearing,Relaxed);
}
pub fn vsync_override()->Option<bool> { match VSYNC_OVERRIDE.load(Relaxed) {1=>Some(false),2=>Some(true),_=>None} }
pub fn allow_tearing()->bool { ALLOW_TEARING.load(Relaxed) }
'''
        center.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("runtime", type=Path)
    apply(p.parse_args().runtime.resolve())
