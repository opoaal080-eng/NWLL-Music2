//! Android transport policy using the shared playback and API contracts.
use super::*;
use std::time::Duration;

pub fn compact(r: &Request) -> bool {
    matches!(r.job, Job::ReadPlayback(_))
        || matches!(r.job, Job::PublishPlayback(_)) && r.body.get("queue").is_none()
}
pub fn timeout_ms(job: &Job) -> i32 {
    use music::support::Task;
    match job {
        Job::Portrait(_) | Job::PhotoSearch(..) | Job::PublicArt(..) => 6000,
        Job::Import(_, task) => (task.timeout() * 1000.) as i32,
        Job::Download(_)
        | Job::Effects(..)
        | Job::Support(_, Task::Upload(_) | Task::Download(..)) => 90000,
        _ => 15000,
    }
}
pub fn delay(r: &Request, status: isize, body: &Value, attempt: u8) -> Option<Duration> {
    if r.method != "GET" || matches!(status, 401 | 403) {
        return None;
    }
    let retry = body["retry_after"].as_f64();
    if matches!(r.job, Job::Download(_) | Job::Effects(..)) {
        return music::offline::export_retry(status, attempt, retry.unwrap_or_default())
            .map(Duration::from_secs_f64);
    }
    if matches!(r.job, Job::Lyrics(_))
        && matches!(
            body["status"].as_str(),
            Some("loading" | "pending" | "unavailable")
        )
    {
        return (attempt < 5).then(|| Duration::from_secs_f64(retry.unwrap_or(2.).clamp(1., 60.)));
    }
    if matches!(r.job, Job::Provider { .. }) {
        return None;
    } // Plan owns these retries.
    r.retry(status, attempt)
        .then_some(Duration::from_millis(500))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_compact_playback_has_a_mode_header() {
        for job in [Job::ReadPlayback(0), Job::PublishPlayback(0)] {
            assert!(compact(&Request::new(job, json!({}))));
        }
        assert!(!compact(&Request::new(
            Job::PublishPlayback(0),
            json!({"queue":[]})
        )));
        assert!(!compact(&Request::new(Job::Me, Value::Null)));
    }
    #[test]
    fn safe_retries_are_bounded_and_preserve_server_backoff() {
        let get = Request::new(Job::Me, Value::Null);
        let write = Request::new(Job::PublishPlayback(0), Value::Null);
        assert_eq!(
            delay(&get, 503, &Value::Null, 1),
            Some(Duration::from_millis(500))
        );
        assert_eq!(delay(&get, 503, &Value::Null, 2), None);
        assert_eq!(delay(&get, 401, &Value::Null, 0), None);
        assert_eq!(delay(&write, 502, &Value::Null, 0), None);
        let lyrics = Request::new(Job::Lyrics("x".into()), Value::Null);
        let body = json!({"status":"pending","retry_after":12});
        assert_eq!(delay(&lyrics, 200, &body, 0), Some(Duration::from_secs(12)));
        assert_eq!(delay(&lyrics, 200, &body, 5), None);
        let download = Request::new(Job::Download("x".into()), Value::Null);
        assert_eq!(
            delay(&download, 202, &body, 0),
            Some(Duration::from_secs(12))
        );
        assert_eq!(delay(&download, 429, &body, 7), None);
        assert_eq!(timeout_ms(&download.job), 90000);
    }
}
