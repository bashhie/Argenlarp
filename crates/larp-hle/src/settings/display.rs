//! Windowed/Borderless preview with a worker-owned confirmation deadline.
//! Rollback continues when the title stops polling input or the menu closes.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{State, menu};

const CONFIRM_FOR: Duration = Duration::from_secs(15);
const APPLY_FOR: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub(super) enum Status {
    Applying,
    Confirm(Instant),
    Finished(Result<Option<BTreeMap<String, String>>, String>),
}

#[derive(Clone, Copy)]
enum Command {
    Keep,
    Revert,
}

pub(super) struct Preview {
    send: SyncSender<Command>,
    status: Arc<Mutex<Status>>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.send.try_send(Command::Revert);
    }
}

pub(super) fn status(s: &State) -> Option<Status> {
    Some(
        s.menu
            .display
            .as_ref()?
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
    )
}

pub(super) fn choose(s: &mut State, keep: bool) {
    if let Some(preview) = &s.menu.display {
        let _ = preview
            .send
            .try_send(if keep { Command::Keep } else { Command::Revert });
    }
}

/// Return true only after the presentation window acknowledges the requested
/// style. A successful PostMessage alone is not a successful mode change.
fn wait_mode(state: &impl Fn() -> Option<bool>, target: bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if state() == Some(target) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
    }
}

fn run_preview(
    modes: (bool, bool),
    receive: &Receiver<Command>,
    limits: (Duration, Duration),
    state: impl Fn() -> Option<bool>,
    request: impl Fn(bool) -> bool,
    commit: impl FnOnce() -> Result<BTreeMap<String, String>, String>,
    update: impl Fn(Status),
) -> Result<Option<BTreeMap<String, String>>, String> {
    let (previous, target) = modes;
    let (apply_for, confirm_for) = limits;
    let rollback = || -> Result<Option<BTreeMap<String, String>>, String> {
        if request(previous) && wait_mode(&state, previous, apply_for) {
            return Ok(None);
        }
        let fallback = request(false) && wait_mode(&state, false, apply_for);
        Err(if fallback {
            "Previous mode could not be restored; windowed fallback acknowledged. No mode saved."
        } else {
            "Previous mode and windowed fallback were not acknowledged. No mode saved."
        }
        .into())
    };
    if !request(target) {
        return Err("Window mode change could not be posted. No mode saved.".into());
    }
    let deadline = Instant::now() + apply_for;
    while state() != Some(target) {
        if Instant::now() >= deadline {
            return match rollback() {
                Ok(_) => Err(
                    "Window mode was not acknowledged. Previous mode restored; no mode saved."
                        .into(),
                ),
                Err(error) => Err(error),
            };
        }
        match receive.recv_timeout(POLL.min(deadline.saturating_duration_since(Instant::now()))) {
            Err(RecvTimeoutError::Timeout) => {}
            // Early confirmation cannot commit an unacknowledged mode.
            _ => return rollback(),
        }
    }
    let deadline = Instant::now() + confirm_for;
    update(Status::Confirm(deadline));
    match receive.recv_timeout(confirm_for) {
        Ok(Command::Keep) if Instant::now() < deadline && state() == Some(target) => {
            match commit() {
                Ok(values) => Ok(Some(values)),
                Err(error) => {
                    let outcome = rollback();
                    Err(format!(
                        "Mode was not saved ({error}). {}",
                        match outcome {
                            Ok(_) => "Previous mode restored.".to_owned(),
                            Err(why) => why,
                        }
                    ))
                }
            }
        }
        _ => rollback(),
    }
}

pub(super) fn start(s: &mut State, target: bool) {
    if s.menu.display.is_some() || super::transaction::busy(s) {
        return;
    }
    let Some(previous) = larp_gpu::borderless_state() else {
        s.menu.note =
            Some("No active presentation window is available. Window mode was not changed.".into());
        return;
    };
    if previous == target {
        return;
    }
    let mut kept = menu::values(s);
    kept.insert(
        "display_mode".into(),
        if target { "borderless" } else { "windowed" }.into(),
    );
    let text: String = kept.iter().map(|(k, v)| format!("{k} = {v}\n")).collect();
    let path = super::menu_path(&s.path);
    let shared = Arc::new(Mutex::new(Status::Applying));
    let writer = shared.clone();
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("argenlarp-display-preview".into())
        .spawn(move || {
            let update = |status| *writer.lock().unwrap_or_else(|e| e.into_inner()) = status;
            let result = run_preview(
                (previous, target),
                &receive,
                (APPLY_FOR, CONFIRM_FOR),
                larp_gpu::borderless_state,
                larp_gpu::set_borderless,
                || {
                    super::save(&path, &text).map_err(|e| e.to_string())?;
                    Ok(kept)
                },
                update,
            );
            update(Status::Finished(result));
        });
    match worker {
        Ok(_) => {
            s.menu.display = Some(Preview {
                send,
                status: shared,
            })
        }
        Err(error) => s.menu.note = Some(format!("Could not start display preview: {error}")),
    }
}

pub(super) fn poll(s: &mut State) -> bool {
    let Some(Status::Finished(result)) = status(s) else {
        return false;
    };
    s.menu.display = None;
    s.menu.note = Some(match result {
        Ok(Some(values)) => {
            s.menu.values = Some(values);
            "Window mode confirmed and saved.".into()
        }
        Ok(None) => "Previous window mode restored; requested mode was not saved.".into(),
        Err(error) => error,
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

    #[test]
    fn confirmation_rejection_timeout_and_save_failure_restore_real_backend_state() {
        for (choice, fails_save, expect_commit) in [
            (Some(Command::Keep), false, true),
            (Some(Command::Revert), false, false),
            (None, false, false),
            (Some(Command::Keep), true, false),
        ] {
            let mode = AtomicBool::new(false);
            let commits = AtomicUsize::new(0);
            let (send, receive) = std::sync::mpsc::sync_channel(1);
            let result = run_preview(
                (false, true),
                &receive,
                (Duration::from_millis(50), Duration::from_millis(5)),
                || Some(mode.load(SeqCst)),
                |target| {
                    mode.store(target, SeqCst);
                    true
                },
                || {
                    commits.fetch_add(1, SeqCst);
                    if fails_save {
                        Err("disk full".into())
                    } else {
                        Ok(BTreeMap::new())
                    }
                },
                |status| {
                    if matches!(status, Status::Confirm(_))
                        && let Some(choice) = choice
                    {
                        send.send(choice).unwrap();
                    }
                },
            );
            assert_eq!(mode.load(SeqCst), expect_commit);
            assert_eq!(result.as_ref().is_ok_and(|v| v.is_some()), expect_commit);
            assert_eq!(
                commits.load(SeqCst),
                usize::from(matches!(choice, Some(Command::Keep)))
            );
            if fails_save {
                assert!(result.unwrap_err().contains("disk full"));
            }
        }
    }

    #[test]
    fn unacknowledged_or_unpostable_modes_never_commit() {
        for postable in [false, true] {
            let (_send, receive) = std::sync::mpsc::sync_channel(1);
            let result = run_preview(
                (false, true),
                &receive,
                (Duration::ZERO, Duration::ZERO),
                || Some(false),
                |_| postable,
                || panic!("an unacknowledged mode must not be saved"),
                |_| {},
            );
            assert!(result.is_err());
        }
    }

    #[test]
    fn dropped_preview_requests_rollback() {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        drop(Preview {
            send,
            status: Arc::new(Mutex::new(Status::Applying)),
        });
        assert!(matches!(receive.try_recv(), Ok(Command::Revert)));
    }

    #[test]
    fn stalled_mode_acknowledgement_cancellation_and_failed_restore_are_bounded() {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        send.send(Command::Keep).unwrap();
        let result = run_preview(
            (false, true),
            &receive,
            (Duration::from_millis(5), Duration::from_millis(5)),
            || Some(false),
            |_| true,
            || panic!("early Keep cannot save an unacknowledged mode"),
            |_| {},
        );
        assert!(matches!(result, Ok(None)));

        let mode = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let (_send, receive) = std::sync::mpsc::sync_channel(1);
        let result = run_preview(
            (false, true),
            &receive,
            (Duration::ZERO, Duration::ZERO),
            || Some(mode.load(SeqCst)),
            |target| {
                calls.fetch_add(1, SeqCst);
                if target {
                    mode.store(true, SeqCst);
                }
                true
            },
            || panic!("expired mode cannot commit"),
            |_| {},
        );
        assert!(
            result
                .unwrap_err()
                .contains("fallback were not acknowledged")
        );
        assert_eq!(
            calls.load(SeqCst),
            3,
            "target, previous, windowed fallback only"
        );
    }
}
