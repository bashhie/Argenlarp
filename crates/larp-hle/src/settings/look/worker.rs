//! Latest-view painting mailbox. GDI work never runs on the present/input
//! threads. Closing cancels publication and lets the owned worker exit.

use super::{View, fallback, paint};
use std::sync::{Arc, Condvar, Mutex};

struct State {
    active: bool,
    revision: u64,
    pending: bool,
    failed: bool,
    view: Arc<View>,
    output: (u32, u32),
}

pub(crate) struct PaintWorker(Arc<(Mutex<State>, Condvar)>, bool);

impl PaintWorker {
    pub(super) fn start(view: Arc<View>) -> Option<Self> {
        let shared = Arc::new((
            Mutex::new(State {
                active: true,
                revision: 0,
                pending: true,
                failed: false,
                view,
                output: (1920, 1080),
            }),
            Condvar::new(),
        ));
        // Install the size handshake before starting the worker: otherwise a
        // fast first paint can be overwritten by this empty callback.
        let output = shared.clone();
        larp_gpu::overlay::show_painted(Arc::new(move |w, h| {
            let (lock, wake) = &*output;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            if state.active && state.output != (w, h) {
                state.output = (w, h);
                state.revision += 1;
                state.pending = true;
                wake.notify_one();
            }
            None
        }));
        let painter = shared.clone();
        std::thread::Builder::new()
            .name("argenlarp-painter".into())
            .spawn(move || {
                let (lock, wake) = &*painter;
                loop {
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while state.active && !state.pending {
                        state = wake.wait(state).unwrap_or_else(|e| e.into_inner());
                    }
                    if !state.active {
                        break;
                    }
                    state.pending = false;
                    let (revision, view, output) =
                        (state.revision, state.view.clone(), state.output);
                    drop(state);
                    let pixels = paint(&view, output.0, output.1);
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if !state.active {
                        break;
                    }
                    // Publish a completed view even if a newer view is queued.
                    // Continually arriving telemetry must not starve slow painters.
                    // `pending` still coalesces those updates to one latest view.
                    let _ = revision;
                    let Some(pixels) = pixels else {
                        state.failed = true;
                        fallback(&view);
                        continue;
                    };
                    let pixels = Arc::new(pixels);
                    let updates = painter.clone();
                    larp_gpu::overlay::motion::publish(super::motion_target(&view));
                    larp_gpu::overlay::show_painted(Arc::new(move |w, h| {
                        let (lock, wake) = &*updates;
                        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                        if !state.active {
                            return None;
                        }
                        if state.output != (w, h) {
                            state.output = (w, h);
                            state.revision += 1;
                            state.pending = true;
                            wake.notify_one();
                            return None;
                        }
                        ((pixels.0, pixels.1) == (w, h))
                            .then(|| (pixels.0, pixels.1, pixels.2.clone()))
                    }));
                }
            })
            .inspect_err(|_| larp_gpu::overlay::hide())
            .ok()?;
        Some(Self(shared, true))
    }

    pub(super) fn publish(&self, view: Arc<View>) -> bool {
        let (lock, wake) = &*self.0;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        if state.failed {
            return false;
        }
        state.view = view;
        state.revision += 1;
        state.pending = true;
        wake.notify_one();
        true
    }

    pub(in crate::settings) fn close(mut self) {
        let (lock, wake) = &*self.0;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.active = false;
        state.pending = false;
        wake.notify_one();
        larp_gpu::overlay::hide_animated();
        self.1 = false;
        drop(state);
    }
}

impl Drop for PaintWorker {
    fn drop(&mut self) {
        let (lock, wake) = &*self.0;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.active = false;
        state.pending = false;
        wake.notify_one();
        // Same guard as publication: a late paint cannot reopen a closed shell.
        if self.1 {
            larp_gpu::overlay::hide();
        }
    }
}
