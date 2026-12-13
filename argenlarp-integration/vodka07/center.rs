//! Read-only runtime facts for the ArgenLARP F10 Graphics Center.
use std::sync::{OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};

pub struct Adapter {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub driver: Option<u64>,
}
static ADAPTER: OnceLock<Adapter> = OnceLock::new();
static SCOPE: OnceLock<Option<String>> = OnceLock::new();
static OPEN: AtomicBool = AtomicBool::new(false);
pub fn set_open(open: bool) { OPEN.store(open, Relaxed); }
pub fn is_open() -> bool { OPEN.load(Relaxed) }
pub fn adapter() -> Option<&'static Adapter> { ADAPTER.get() }
pub fn set_adapter(name: &str, vendor: u32, device: u32, driver: Option<u64>) {
    let _ = ADAPTER.set(Adapter { name: name.into(), vendor, device, driver });
}
pub fn native_blob_scope() -> Option<&'static str> {
    SCOPE.get_or_init(|| {
        let a = adapter()?;
        Some(format!("blobs-argenlarp-windows-v1-{:04x}-{:04x}-{:016x}", a.vendor, a.device, a.driver?))
    }).as_deref()
}
pub fn architecture(vendor: u32, device: u32, name: &str) -> &'static str {
    if vendor == 0x10de {
        if name.contains("RTX 50") { "NVIDIA Blackwell" }
        else if name.contains("RTX 40") { "NVIDIA Ada" }
        else if name.contains("RTX 30") { "NVIDIA Ampere" }
        else { "NVIDIA; architecture not identified" }
    } else if vendor == 0x1002 {
        if larp_shader::emit::rdna2_device(device) { "AMD RDNA 2 (experimental)" }
        else if name.contains("RX 9") { "AMD RDNA 4 (experimental; name match)" }
        else if name.contains("RX 7") { "AMD RDNA 3 (experimental; name match)" }
        else { "AMD; architecture unverified" }
    } else { "UNVERIFIED vendor" }
}
pub fn rows() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(a) = adapter() {
        rows.push(("GPU".into(), a.name.clone()));
        rows.push(("Architecture".into(), architecture(a.vendor, a.device, &a.name).into()));
        rows.push(("Driver identity".into(), a.driver.map_or("Unavailable".into(), |v| format!("{:04x}.{:04x}.{:04x}.{:04x}", v >> 48, v >> 32 & 65535, v >> 16 & 65535, v & 65535))));
    }
    if let Some(g) = crate::host::host().and_then(|h| h.video_memory_groups()) {
        rows.push(("VRAM used / DXGI budget".into(), format!("{} / {} MiB", g[0][1] >> 20, g[0][0] >> 20)));
    }
    if let Some([rw,rh,ow,oh]) = crate::dlss::dispatch_sizes() {
        rows.push(("Internal / output resolution".into(), format!("{rw}x{rh} / {ow}x{oh}")));
    }
    rows.push(("Upscaler status".into(), crate::dlss::status()));
    rows.push(("Frame Generation status".into(), match crate::dlssfg::status() { s if s.is_empty() => "OFF".into(), s => s }));
    let [made,loaded,making,waiting] = crate::pipeline::host_counts();
    rows.push(("Pipelines made / loaded".into(), format!("{made} / {loaded}")));
    rows.push(("Preparation pending".into(), format!("{waiting} pending; {making} executing")));
    rows.push(("Preparation complete".into(), if waiting == 0 && !crate::pipeline::holding_input() { "YES" } else { "NO" }.into()));
    let (hits,misses) = crate::shader_cache::stats();
    rows.push(("Shader translations reused / missed".into(), format!("{hits} / {misses}")));
    rows.push(("Process RAM".into(), format!("{} MiB", crate::host::private_resident() >> 20)));
    rows.extend(crate::overlay::perf::center_summary());
    rows.push(("Generated/display FPS".into(), "Measured by F9 when the presenter reports a count; never inferred from multiplier".into()));
    rows.push(("FG latency".into(), "Unavailable: no calibrated end-to-end latency source".into()));
    rows
}

#[cfg(test)]
mod tests {
    #[test]
    fn vendors_never_share_architecture_defaults() {
        assert_eq!(super::architecture(0x10de, 0x2d04, "NVIDIA GeForce RTX 5060 Ti"), "NVIDIA Blackwell");
        assert_eq!(super::architecture(0x8086, 0, "Intel Arc"), "UNVERIFIED vendor");
        assert!(super::architecture(0x1002, 0xffff, "Unknown").contains("unverified"));
    }
}
