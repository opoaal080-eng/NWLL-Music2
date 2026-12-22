//! Each account owns its pending snapshots. /listening upserts the cumulative
//! total by session_id, so retries must keep both the ID and the total.
use super::Preferences;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Report {
    track_id: String,
    session_id: String,
    seconds: f64,
    skipped: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Outbox {
    queue: VecDeque<Report>,
    #[serde(skip)]
    sending: Option<Report>,
    #[serde(skip)]
    retry: u64,
    #[serde(skip)]
    failures: u32,
}

impl Preferences {
    pub fn record_play(&mut self, id: &str, session: &str, at: u64, total: f64, skipped: bool) {
        if total <= 0. || !total.is_finite() || id.is_empty() || session.is_empty() {
            return;
        }
        self.listen(id, session, at, total);
        if crate::offline::local(id) {
            return;
        }
        let q = &mut self.outbox.queue;
        if let Some(row) = q
            .iter_mut()
            .rev()
            .find(|r| r.session_id == session && r.track_id == id)
        {
            row.seconds = row.seconds.max(total);
            row.skipped |= skipped;
        } else {
            if q.len() >= 512 {
                q.pop_front();
            }
            q.push_back(Report {
                track_id: id.to_owned(),
                session_id: session.to_owned(),
                seconds: total,
                skipped,
            });
        }
    }

    pub fn next_report(&mut self, now: u64) -> Option<Value> {
        let o = &mut self.outbox;
        if o.sending.is_some() || now < o.retry {
            return None;
        }
        let report = o.queue.front()?;
        let body = serde_json::to_value(report).ok()?;
        o.sending = Some(report.clone());
        Some(body)
    }

    pub fn report_done(&mut self, status: isize, body: &Value, now: u64) -> bool {
        let o = &mut self.outbox;
        let Some(sent) = o.sending.take() else {
            return false;
        };
        let success = (200..300).contains(&status) && body["ok"] != false;
        if success || matches!(status, 400 | 404 | 410 | 422) {
            // A final snapshot may have replaced this one during the request.
            if o.queue.front() == Some(&sent) {
                o.queue.pop_front();
            }
            o.retry = 0;
            o.failures = 0;
        } else {
            o.failures = (o.failures + 1).min(6);
            o.retry = now + (5 << (o.failures - 1));
        }
        success
    }

    pub fn reports_pending(&self) -> bool {
        !self.outbox.queue.is_empty()
    }
}

impl Outbox {
    pub(super) fn forget(&mut self, id: &str) {
        self.queue.retain(|r| r.track_id != id);
    }
}
