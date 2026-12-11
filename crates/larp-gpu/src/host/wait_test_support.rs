use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use super::*;

/// Library tests have no application Agility exports. Select the same SDK 620
/// fixture explicitly before the first device, with its matching debug layer.
pub(crate) fn prepare_agility() {
    static FACTORY: OnceLock<Option<ID3D12DeviceFactory>> = OnceLock::new();
    FACTORY.get_or_init(|| {
        let sdk = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("D3D12");
        unsafe {
            if sdk.join("D3D12Core.dll").is_file() {
                let sdk = std::ffi::CString::new(sdk.to_str().unwrap()).unwrap();
                let mut configuration: Option<ID3D12SDKConfiguration1> = None;
                D3D12GetInterface(&CLSID_D3D12SDKConfiguration, &mut configuration).unwrap();
                let factory: ID3D12DeviceFactory = configuration
                    .unwrap()
                    .CreateDeviceFactory(620, windows::core::PCSTR(sdk.as_ptr().cast()))
                    .unwrap();
                factory.ApplyToGlobalState().unwrap();
                let debug: ID3D12Debug = factory
                    .GetConfigurationInterface(&CLSID_D3D12Debug)
                    .unwrap();
                debug.EnableDebugLayer();
                Some(factory)
            } else {
                let mut debug: Option<ID3D12Debug> = None;
                D3D12GetDebugInterface(&mut debug).unwrap();
                debug.unwrap().EnableDebugLayer();
                None
            }
        }
    });
}

pub(crate) struct QueueGate(ID3D12Fence, Sender<()>);

impl QueueGate {
    pub(crate) fn new(host: &Host, queue: usize, timeout: Duration) -> Self {
        let fence: ID3D12Fence =
            unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        unsafe { host.queues[queue].Wait(&fence, 1) }.unwrap();
        let (cancel, stopped) = channel();
        let watchdog_fence = fence.clone();
        // Keep a synchronous submission from hanging the suite if it
        // incorrectly waits for this queue before the test can resume it.
        std::thread::spawn(move || {
            if stopped.recv_timeout(timeout).is_err() {
                let _ = unsafe { watchdog_fence.Signal(1) };
            }
        });
        Self(fence, cancel)
    }

    pub(crate) fn is_closed(&self) -> bool {
        unsafe { self.0.GetCompletedValue() == 0 }
    }
}

impl Drop for QueueGate {
    fn drop(&mut self) {
        let result = unsafe { self.0.Signal(1) };
        let _ = self.1.send(());
        if !std::thread::panicking() {
            result.expect("release the host queue gate");
        }
    }
}

#[derive(Debug)]
pub(crate) struct QueueState {
    pub signalled: u64,
    pub completed: u64,
    pub waited_for_other: u64,
}

pub(crate) fn queue_state(host: &Host, queue: usize) -> QueueState {
    QueueState {
        signalled: host.signalled[queue].load(Ordering::Acquire),
        completed: unsafe { host.fences[queue].GetCompletedValue() },
        waited_for_other: host.waited.lock().unwrap_or_else(|e| e.into_inner())[queue],
    }
}

pub(crate) fn adapter_name(host: &Host) -> String {
    let adapter = host
        .adapter
        .as_ref()
        .expect("identify the test's D3D12 adapter");
    let description = unsafe { adapter.GetDesc1() }.expect("describe the test's D3D12 adapter");
    String::from_utf16_lossy(&description.Description)
        .trim_end_matches('\0')
        .to_owned()
}
