//! Read-only, bounded inspection of already initialized engine state.
//! No getter here creates a device, translates a shader, builds a PSO or reads a cache.

use crate::hostmem::{POOLS, Place};

pub const MAX_RECORDS: usize = 128;

/// Cheap identity query only; does not initialize the renderer or sample telemetry.
pub fn nvidia() -> Option<bool> {
    crate::host::host_if_initialized().map(|h| h.is_discrete_nvidia())
}

#[derive(Clone, Debug)]
pub struct ShaderRecord {
    pub hash: String,
    pub stage: &'static str,
    pub container_bytes: usize,
    /// None: translation has not completed (not proof that a worker is active).
    pub translated: Option<bool>,
    pub dxil_bytes: Option<usize>,
    pub replacement: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct PipelineRecord {
    pub key: String,
    pub kind: &'static str,
    pub state: &'static str,
    pub requested: bool,
    pub prewarmed: bool,
}

#[derive(Clone, Debug)]
pub struct Table<T> {
    pub total: usize,
    /// A bounded sample of the retained table, not a complete asset catalog.
    pub records: Vec<T>,
}

#[derive(Clone, Debug)]
pub struct PoolRecord {
    pub name: &'static str,
    pub card_bytes: u64,
    pub system_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub adapter: Option<(String, Option<u64>)>,
    pub initialized: bool,
    pub memory: Option<[[u64; 4]; 2]>,
    pub pools: Vec<PoolRecord>,
    pub pipelines: [u64; 4],
    pub shaders_kept: [u64; 4],
    pub shader_cache: (u64, u64),
    pub private_committed_bytes: u64,
    pub upscaler: String,
    pub frame_generation: String,
    pub reflex: String,
    pub mesh_supported: Option<bool>,
    pub raytracing_tier: Option<i32>,
    pub device_removed: Option<i32>,
}

pub fn snapshot() -> Snapshot {
    let host = crate::host::host_if_initialized();
    let account = crate::hostmem::now();
    Snapshot {
        initialized: host.is_some(),
        adapter: crate::host::inspection_adapter(),
        memory: host.and_then(|h| h.video_memory_groups()),
        pools: POOLS
            .iter()
            .map(|&pool| PoolRecord {
                name: pool.name(),
                card_bytes: account.pools[pool as usize][Place::Card as usize],
                system_bytes: account.pools[pool as usize][Place::Pc as usize],
            })
            .collect(),
        pipelines: crate::pipeline::host_counts(),
        shaders_kept: crate::pipeline::kept(),
        shader_cache: crate::shader_cache::counts(),
        private_committed_bytes: crate::host::private_bytes(),
        upscaler: crate::dlss::status(),
        frame_generation: crate::dlssfg::status(),
        reflex: crate::reflex::status(),
        mesh_supported: host.and_then(|h| crate::host::mesh_shaders_supported(&h.device)),
        raytracing_tier: host.and_then(|h| crate::host::raytracing_tier(&h.device)),
        // SAFETY: read-only D3D12 status query on an already initialized free-threaded device.
        device_removed: host.map(|h| {
            unsafe { h.device.GetDeviceRemovedReason() }
                .err()
                .map_or(0, |e| e.code().0)
        }),
    }
}

pub fn shaders() -> Option<Table<ShaderRecord>> {
    crate::pipeline::inspect_shaders()
}
pub fn pipelines() -> Option<Table<PipelineRecord>> {
    crate::pipeline::inspect_pipelines()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_does_not_initialize_a_device_or_compile() {
        let before = crate::host::host_cell().get().is_some();
        let counts = crate::pipeline::host_counts();
        let s = snapshot();
        let _ = shaders();
        let _ = pipelines();
        assert_eq!(crate::host::host_cell().get().is_some(), before);
        assert_eq!(crate::pipeline::host_counts(), counts);
        assert_eq!(s.pools.len(), POOLS.len());
    }
}
