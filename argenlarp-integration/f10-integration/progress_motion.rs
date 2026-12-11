//! Copy geometry shared by the real D3D12 present path and native visual harness.
/// (source x/y/width/height, destination x/y), all inside the retained upload.
pub fn glint(
    width: u32,
    visible: u32,
    phase: f32,
    progress: Option<f32>,
) -> Option<([u32; 4], [u32; 2])> {
    let k = width as f32 / 600.0;
    let track = 556.0 * k;
    let start = (22.0 * k) as u32;
    let available =
        (track * progress.unwrap_or(1.0).clamp(0.0, 1.0)).min(visible.saturating_sub(start) as f32);
    let len = (60.0 * k).min(available).floor() as u32;
    if len == 0 {
        return None;
    }
    let top = (3.0 * k) as u32;
    Some((
        [start, top, len, ((6.0 * k) as u32).max(top + 1) - top],
        [
            start + ((available - len as f32).max(0.0) * phase.clamp(0.0, 1.0)) as u32,
            (83.0 * k) as u32,
        ],
    ))
}
pub fn finish(width: u32, phase: f32) -> Option<([u32; 4], [u32; 2])> {
    let k = width as f32 / 600.0;
    let len = (556.0 * k * phase.clamp(0.0, 1.0)).round() as u32;
    if len == 0 {
        return None;
    }
    let y = (82.0 * k) as u32;
    Some((
        [(22.0 * k) as u32, y, len, (6.0 * k).round().max(1.0) as u32],
        [(22.0 * k) as u32, y],
    ))
}
