//! Bounded diagnostic events shared by the log subscriber and the runtime UI.
//! No file reads, shell commands, or retention of trace/debug traffic.

use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::SystemTime;

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

pub const CAPACITY: usize = 256;
const MAX_TEXT: usize = 2048;

#[derive(Clone, Debug)]
pub struct Record {
    pub at: SystemTime,
    pub level: tracing::Level,
    pub target: String,
    pub text: String,
}

static EVENTS: Mutex<VecDeque<Record>> = Mutex::new(VecDeque::new());
static DROPPED: AtomicU64 = AtomicU64::new(0);

pub struct EventLayer;

fn truncate(text: &mut String, limit: usize) {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

#[derive(Default)]
struct Fields(String);

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if self.0.len() >= MAX_TEXT {
            return;
        }
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        if field.name() != "message" {
            let _ = write!(self.0, "{}=", field.name());
        }
        // A limited fmt writer prevents a large field allocating an unbounded string.
        struct Limited<'a>(&'a mut String);
        impl std::fmt::Write for Limited<'_> {
            fn write_str(&mut self, value: &str) -> std::fmt::Result {
                let room = MAX_TEXT.saturating_sub(self.0.len());
                let mut end = room.min(value.len());
                while !value.is_char_boundary(end) {
                    end -= 1;
                }
                self.0.push_str(&value[..end]);
                Ok(())
            }
        }
        let _ = write!(Limited(&mut self.0), "{value:?}");
    }
}

impl<S: Subscriber> Layer<S> for EventLayer {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if *event.metadata().level() > tracing::Level::INFO {
            return;
        }
        // Logging must never wait behind the UI or another producer.
        let Ok(mut records) = EVENTS.try_lock() else {
            DROPPED.fetch_add(1, Relaxed);
            return;
        };
        let mut fields = Fields::default();
        event.record(&mut fields);
        let mut target = event.metadata().target().to_owned();
        truncate(&mut target, 160);
        push(
            &mut records,
            Record {
                at: SystemTime::now(),
                level: *event.metadata().level(),
                target,
                text: fields.0,
            },
        );
    }
}

fn push(records: &mut VecDeque<Record>, record: Record) {
    if records.len() == CAPACITY {
        records.pop_front();
    }
    records.push_back(record);
}

/// Newest first; a busy provider is unavailable, not an empty successful read.
pub fn snapshot() -> Option<Vec<Record>> {
    Some(EVENTS.try_lock().ok()?.iter().rev().cloned().collect())
}

pub fn dropped() -> u64 {
    DROPPED.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_events_keep_the_newest_and_utf8_fields_are_limited() {
        let mut records = VecDeque::new();
        for i in 0..CAPACITY + 8 {
            push(
                &mut records,
                Record {
                    at: SystemTime::UNIX_EPOCH,
                    level: tracing::Level::WARN,
                    target: "test".into(),
                    text: i.to_string(),
                },
            );
        }
        assert_eq!(records.len(), CAPACITY);
        assert_eq!(records.front().unwrap().text, "8");
        let mut text = "é".repeat(MAX_TEXT);
        truncate(&mut text, MAX_TEXT - 1);
        assert!(text.len() < MAX_TEXT);
        assert!(std::str::from_utf8(text.as_bytes()).is_ok());
    }
}
