//! Bounded per-worker roots for offline checks. Every PSO still reaches D3D12.
//! The key describes exactly Host::root_signature_for's parameters and samplers.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use larp_shader::emit::{HostShader, host::Host};
use larp_shader::HwStage;
use windows::Win32::Graphics::Direct3D12::*;

use super::super::VertexStubs;

fn key(stages: &[(&HostShader, D3D12_SHADER_VISIBILITY)]) -> Vec<u32> {
    let mut out = vec![stages.len() as u32];
    for &(s, vis) in stages {
        out.extend([vis.0 as u32, s.user_data_dwords().max(1)]);
        // Include lengths and sampler index/order; floating point fields use
        // their exact bits, including signed zero. No shader code is changed.
        out.push(s.static_samplers.len() as u32);
        for d in &s.static_samplers {
            out.extend([d.filter, d.address[0], d.address[1], d.address[2],
                d.mip_lod_bias.to_bits(), d.max_anisotropy, d.comparison,
                d.border, d.min_lod.to_bits(), d.max_lod.to_bits()]);
        }
    }
    let mut views: Vec<_> = stages.iter().flat_map(|(s, _)| {
        s.root_cbvs.iter().map(|&r| (r, 0u8))
            .chain(s.root_srvs.iter().map(|&r| (r, 1)))
            .chain(s.root_uavs.iter().map(|&r| (r, 2)))
    }).collect();
    views.sort_unstable();
    views.dedup();
    out.push(views.len() as u32);
    out.extend(views.into_iter().map(|(slot, kind)| u32::from(slot) << 8 | u32::from(kind)));
    out
}

#[derive(Default)]
pub(super) struct Checks {
    // A worker uses one Host for its lifetime. Nothing is shared across devices
    // or retained across launches. Bound driver objects and release on exit.
    roots: VecDeque<(Vec<u32>, ID3D12RootSignature)>,
    stubs: VertexStubs,
    pub hits: usize,
    pub misses: usize,
    pub root_time: Duration,
    pub pso_time: Duration,
}

impl Checks {
    pub fn pipeline(&mut self, (host, stub_ps): &(Host, HostShader), shader: &HostShader) -> Result<(), String> {
        let vertex = if !matches!(shader.stage, HwStage::Vs | HwStage::Cs | HwStage::Ms) {
            Some(self.stubs.vertex(shader)?)
        } else { None };
        let stages = match shader.stage {
            HwStage::Cs => vec![(shader, D3D12_SHADER_VISIBILITY_ALL)],
            HwStage::Vs => vec![(shader, D3D12_SHADER_VISIBILITY_VERTEX), (stub_ps, D3D12_SHADER_VISIBILITY_PIXEL)],
            HwStage::Ms => vec![(shader, D3D12_SHADER_VISIBILITY_MESH), (stub_ps, D3D12_SHADER_VISIBILITY_PIXEL)],
            _ => vec![(vertex.as_ref().unwrap().as_ref(), D3D12_SHADER_VISIBILITY_VERTEX), (shader, D3D12_SHADER_VISIBILITY_PIXEL)],
        };
        let began = Instant::now();
        let identity = key(&stages);
        let root = if let Some(at) = self.roots.iter().position(|(k, _)| *k == identity) {
            self.hits += 1;
            let entry = self.roots.remove(at).unwrap();
            let root = entry.1.clone();
            self.roots.push_back(entry);
            Ok(root)
        } else {
            self.misses += 1;
            host.root_signature_for(&stages).inspect(|root| {
                if self.roots.len() == 32 { self.roots.pop_front(); }
                self.roots.push_back((identity, root.clone()));
            })
        };
        self.root_time += began.elapsed();
        let root = root?;
        let began = Instant::now();
        let result = match shader.stage {
            HwStage::Cs => host.compute_pipeline_with(&root, &shader.dxil),
            HwStage::Vs => host.pipeline_with(&root, &shader.dxil, &stub_ps.dxil),
            HwStage::Ms => host.mesh_pipeline_with(&root, &shader.dxil, &stub_ps.dxil),
            _ => host.pipeline_with(&root, &vertex.as_ref().unwrap().dxil, &shader.dxil),
        };
        self.pso_time += began.elapsed();
        result.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn root_identity_tracks_bindings_visibility_and_all_sampler_fields() {
        let s = larp_shader::emit::host::stub_ps();
        let base = key(&[(&s, D3D12_SHADER_VISIBILITY_PIXEL)]);
        assert_ne!(base, key(&[(&s, D3D12_SHADER_VISIBILITY_VERTEX)]));
        for kind in 0..3 {
            let mut changed = s.clone();
            match kind { 0 => changed.root_cbvs.push(3), 1 => changed.root_srvs.push(3), _ => changed.root_uavs.push(3) }
            assert_ne!(base, key(&[(&changed, D3D12_SHADER_VISIBILITY_PIXEL)]));
        }
        let mut sampler = s.clone();
        sampler.static_samplers.push(larp_shader::emit::StaticSampler::from_words([0; 4]));
        let original = key(&[(&sampler, D3D12_SHADER_VISIBILITY_PIXEL)]);
        for field in 0..10 {
            let mut changed = sampler.clone();
            let d = &mut changed.static_samplers[0];
            match field { 0 => d.filter += 1, 1 => d.address[0] += 1, 2 => d.address[1] += 1,
                3 => d.address[2] += 1, 4 => d.mip_lod_bias = -0.0, 5 => d.max_anisotropy += 1,
                6 => d.comparison += 1, 7 => d.border += 1, 8 => d.min_lod = -0.0, _ => d.max_lod = -0.0 }
            assert_ne!(original, key(&[(&changed, D3D12_SHADER_VISIBILITY_PIXEL)]), "field {field}");
        }
        let mut changed = s.clone();
        changed.user_data.push(larp_shader::emit::UserData { index: 63, slot: 0, root: larp_shader::RootType::Constants, dword: 0 });
        assert_ne!(base, key(&[(&changed, D3D12_SHADER_VISIBILITY_PIXEL)]));
    }
    #[test]
    fn root_views_use_the_same_sorted_union_as_the_host() {
        let mut a = larp_shader::emit::host::stub_ps();
        a.root_srvs = vec![3, 1, 3];
        let mut b = a.clone();
        b.root_srvs = vec![1, 3];
        assert_eq!(key(&[(&a, D3D12_SHADER_VISIBILITY_PIXEL)]), key(&[(&b, D3D12_SHADER_VISIBILITY_PIXEL)]));
    }
}
