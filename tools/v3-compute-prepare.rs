/// Offline compute preparation uses the exact gameplay pipeline description,
/// replacements, fallback and adapter/driver/PIX-scoped blob store. Generic
/// graphics checks cannot stand in for title render-target/state permutations.
pub fn prepare_compute_container(container: &[u8]) -> Result<(), String> {
    // Reject malformed input before consulting process-wide replacement state
    // or sharing a Shader. Normal preparation has already opened replacements.
    larp_shader::Container::parse(container).map_err(|e| e.to_string())?;
    let shader = shader("compute", container);
    let translated = shader.translated().ok_or("compute shader did not translate")?;
    if translated.host.stage != larp_shader::HwStage::Cs {
        return Err("compute preparation requires a compute container".into());
    }
    let (made, reused) = blobs::prepare_compute(|| host::HostPipeline::new(&[shader], None, false));
    if made.is_some() || reused { Ok(()) } else { Err("gameplay compute pipeline creation failed".into()) }
}

/// Actual gameplay-compatible PSO creations and successful blob restores.
/// Neither generic offline graphics checks nor manifest skips enter these.
pub fn preparation_counts() -> (u64, u64) {
    use std::sync::atomic::Ordering::Relaxed;
    (blobs::MADE.load(Relaxed), blobs::LOADED.load(Relaxed))
}

/// Validated scoped blobs retained without constructing a disposable host PSO.
pub fn prepared_compute_reuse() -> u64 {
    blobs::PREPARED_COMPUTE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Existing cumulative read/write/create/restore microseconds and write count.
pub fn preparation_timings() -> [u64; 5] { blobs::preparation_timings() }

#[cfg(test)]
mod preparation_tests {
    #[test]
    fn invalid_compute_input_never_publishes_a_pipeline() {
        let before = super::preparation_counts();
        assert!(super::prepare_compute_container(b"not a shader").is_err());
        assert_eq!(super::preparation_counts(), before);
    }
}
