//! An installation credential is distinct from the account session cookie.
use crate::api::Job;
use serde_json::{json, Value};

pub fn send_token(job: &Job) -> bool {
    !matches!(job, Job::Me | Job::Auth(_))
}

pub fn rejected(status: isize, v: &Value) -> bool {
    if !(matches!(status, 400 | 401 | 403 | 409 | 422) || (status == 200 && v["ok"] == false))
        || v["code"] == "device_limit"
    {
        return false;
    }
    [
        &v["code"],
        &v["error"],
        &v["message"],
        &v["detail"],
        &v["error"]["code"],
        &v["error"]["message"],
    ]
    .into_iter()
    .filter_map(Value::as_str)
    .any(|s| {
        matches!(
            s.trim().trim_end_matches('.').to_lowercase().as_str(),
            "invalid_device_token"
                | "device_token_invalid"
                | "invalid_device_key"
                | "device_key_invalid"
                | "недействительный ключ устройства"
                | "invalid device token"
                | "invalid device key"
        )
    })
}

pub fn registration(platform: &str, name: &str, id: &str, token: &str) -> Value {
    let mut body = json!({"platform":platform,"name":name,"device_id":id});
    if !token.is_empty() {
        body["device_token"] = json!(token);
    }
    body
}

pub fn binding(install: &str, id: &str, token: &str) -> String {
    json!({"install":install,"device_id":id,"device_token":token}).to_string()
}

pub fn restore(install: &str, saved: &str) -> (String, String) {
    // Pre-172 Keychain entries held just a token. Only the server can
    // validate that candidate. Never fall back to it after migration.
    if !saved.trim_start().starts_with('{') {
        return (install.into(), saved.into());
    }
    let v: Value = serde_json::from_str(saved).unwrap_or_default();
    if v["install"] == install {
        if let (Some(id), Some(token)) = (v["device_id"].as_str(), v["device_token"].as_str()) {
            if valid_id(id) {
                return (id.into(), token.into());
            }
        }
    }
    (install.into(), String::new())
}

pub fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_key_errors_trigger_recovery() {
        let v = json!({"error":"Недействительный ключ устройства."});
        assert!(rejected(401, &v));
        assert!(rejected(
            403,
            &json!({"error":{"code":"invalid_device_token"}})
        ));
        assert!(rejected(
            200,
            &json!({"ok":false,"message":"invalid_device_key"})
        ));
        assert!(!rejected(503, &v));
        assert!(!rejected(401, &json!({"error":"invalid password"})));
        assert!(!rejected(
            409,
            &json!({"code":"device_limit","message":v["error"]})
        ));
        assert!(!rejected(403, &json!({"code":"device_revoked"})));
    }
    #[test]
    fn bootstrap_and_keyless_retry_keep_installation() {
        assert!(!send_token(&Job::Auth(false)) && !send_token(&Job::Me));
        assert!(send_token(&Job::Register));
        let body = registration("ios", "phone", "ios_123", "");
        assert!(body.get("device_token").is_none());
        assert_eq!(body["device_id"], "ios_123");
        assert_eq!(
            registration("ios", "phone", "ios_123", "valid")["device_token"],
            "valid"
        );
    }
    #[test]
    fn binding_migrates_and_does_not_resurrect_rejected_key() {
        assert_eq!(restore("ios_1", "old").1, "old");
        let s = binding("ios_1", "ios_2", "key");
        assert_eq!(restore("ios_1", &s), ("ios_2".into(), "key".into()));
        assert_eq!(restore("ios_3", &s), ("ios_3".into(), String::new()));
        assert!(restore("ios_1", &binding("ios_1", "ios_2", ""))
            .1
            .is_empty());
        assert!(restore("ios_1", "{broken").1.is_empty());
    }
}
