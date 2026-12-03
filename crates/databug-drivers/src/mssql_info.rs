//! SQL Server's informational messages: PRINT, `SET STATISTICS IO, TIME`
//! output, "Changed database context", and RAISERROR with a low severity.
//!
//! tiberius reads them (INFO tokens) but doesn't hand them to the caller: it
//! only writes each one to its debug log, through `tracing`. While a query
//! runs, a subscriber scoped to that query's future catches those log lines
//! and keeps them for the driver to pass on as messages. Nothing else is
//! logged or kept, and other tasks' logging is untouched.

use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::Interest;
use tracing::{Event, Metadata, Subscriber};

/// Where tiberius logs a received INFO token: `get_info` in
/// `src/tds/stream/token.rs` of tiberius 0.13.0 (pinned in Cargo.toml).
const TARGET: &str = "tiberius::tds::stream::token";
const INFO_LINE: u32 = 405;

/// Messages caught so far, oldest first.
#[derive(Clone, Default)]
pub struct Messages(Arc<Mutex<Vec<String>>>);

impl Messages {
    /// The `tracing` dispatcher to run a query's future under.
    pub fn dispatch(&self) -> tracing::Dispatch {
        tracing::Dispatch::new(Catcher(self.clone()))
    }

    /// Take the messages caught since the last call.
    pub fn take(&self) -> Vec<String> {
        self.0.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }
}

struct Catcher(Messages);

fn wanted(m: &Metadata<'_>) -> bool {
    m.is_event() && m.target() == TARGET && m.line() == Some(INFO_LINE)
}

impl Subscriber for Catcher {
    fn register_callsite(&self, m: &'static Metadata<'static>) -> Interest {
        if wanted(m) {
            Interest::always()
        } else {
            Interest::never()
        }
    }

    fn enabled(&self, m: &Metadata<'_>) -> bool {
        wanted(m)
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, e: &Event<'_>) {
        if !wanted(e.metadata()) {
            return;
        }
        struct Text(String);
        impl Visit for Text {
            fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
                if f.name() == "message" {
                    self.0 = format!("{v:?}");
                }
            }
        }
        let mut t = Text(String::new());
        e.record(&mut t);
        let text = t.0.trim().to_string();
        if !text.is_empty() {
            if let Ok(mut v) = (self.0).0.lock() {
                v.push(text);
            }
        }
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_only_the_info_line() {
        let m = Messages::default();
        // events from elsewhere (other targets) never reach it
        tracing::dispatcher::with_default(&m.dispatch(), || tracing::debug!(target: "other", "nope"));
        assert!(m.take().is_empty());
    }
}
