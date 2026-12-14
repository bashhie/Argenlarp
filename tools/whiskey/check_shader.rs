// Offline, user-owned shader validation. Does not execute game code or ship data.
use std::{path::PathBuf, time::Instant};
use larp_shader::{Container, FourCC};
use windows::{core::PCSTR, Win32::Graphics::Direct3D12::*};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let source = std::fs::read(&args[1]).unwrap();
    let out = PathBuf::from(&args[2]);
    std::fs::create_dir(&out).unwrap();
    let lanes: u32 = args[3].parse().unwrap();
    larp_shader::emit::set_host_max_wave(lanes);
    larp_shader::emit::set_host_nvidia(lanes == 32);
    let c = Container::parse(&source).unwrap();
    let native = larp_shader::native_programs(c.part(FourCC::DXIL).unwrap().data).unwrap();
    for p in &native {
        let fnv = larp_shader::emit::code_key(&p.code);
        let skipped = larp_shader::gfx10::decode(&p.code).unwrap().into_iter()
            .filter(|i| (0x708..0x7b4).contains(&i.offset))
            .any(|i| i.name().is_some_and(|n| n.contains("barrier")));
        println!("native_code bytes={} fnv={fnv:016x} barrier_in_fog_skipped_span={skipped}", p.code.len());
    }
    let before = Instant::now();
    let mut host = larp_shader::emit::translate(&source).unwrap();
    let translate = before.elapsed();
    let mut validator = larp_shader::emit::validator::Validator::load(Some(std::path::Path::new(&args[5]))).unwrap();
    validator.validate(&mut host.dxil).unwrap();
    std::fs::write(out.join("shader.dxil"), &host.dxil).unwrap();
    let mut pipeline_status = "NOT TESTED";
    // A 64-lane translation validates offline on this NVIDIA system; do not
    // pretend this 32-lane adapter can execute a wave64 program.
    if lanes == 32 {
        unsafe {
            let mut sdk: Option<ID3D12SDKConfiguration1> = None;
            D3D12GetInterface(&CLSID_D3D12SDKConfiguration, &mut sdk).unwrap();
            let path = std::ffi::CString::new(args[4].as_str()).unwrap();
            let factory: ID3D12DeviceFactory = sdk.unwrap().CreateDeviceFactory(620, PCSTR(path.as_ptr().cast())).unwrap();
            factory.ApplyToGlobalState().unwrap();
            let device = larp_shader::emit::host::Host::new().unwrap();
            let _pipeline = device.compute_pipeline(&host).unwrap();
            pipeline_status = "TESTED";
        }
    }
    println!("wave={lanes} dxil_bytes={} translation_us={} validation=TESTED pipeline={pipeline_status}", host.dxil.len(), translate.as_micros());
}
