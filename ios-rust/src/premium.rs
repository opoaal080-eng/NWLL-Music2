//! Account-scoped premium presentation; only authenticated server responses establish access.
use serde::Deserialize;
pub const TERMS: &str = include_str!("premium_terms.txt");
#[derive(Clone, Debug, Deserialize)]
pub struct Status {
    pub premium: bool,
    #[serde(default)]
    pub test_premium: bool,
    pub expires_at: Option<f64>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Access {
    pub premium: bool,
    pub source: String,
    #[serde(default)]
    pub billing_owner: bool,
    pub expires_at: Option<f64>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Renewal {
    pub auto_renewal: String,
    pub has_lava_subscription: bool,
}
#[derive(Default)]
pub struct Session {
    pub status: Option<Status>,
    pub access: Option<Access>,
    pub renewal: Option<Renewal>,
    pub busy: bool,
    pub failed: bool,
    pub features: bool,
    pub terms: bool,
    pub consent: bool,
    pub confirm_cancel: bool,
    pub checkout_preflight: bool,
    pub payment_url: Option<String>,
}
fn valid(premium: bool, expiry: Option<f64>, now: u64) -> bool {
    premium && expiry.is_none_or(|t| t.is_finite() && t > now as f64)
}
impl Session {
    pub fn active(&self, now: u64) -> bool {
        self.status.as_ref().is_some_and(|s| valid(s.premium, s.expires_at, now))
            || self.access.as_ref().is_some_and(|s| valid(s.premium,s.expires_at,now))
    }
    pub fn family(&self, now: u64) -> bool {
        self.access.as_ref().is_some_and(|a| a.source == "family" && valid(a.premium,a.expires_at,now))
    }
    pub fn expiry(&self, now: u64) -> Option<f64> {
        if let Some(s) = &self.status {
            if valid(s.premium,s.expires_at,now) { return s.expires_at; }
        }
        self.access.as_ref().filter(|a| valid(a.premium,a.expires_at,now)).and_then(|a| a.expires_at)
    }
    pub fn can_cancel(&self, now: u64) -> bool {
        !self.busy && !self.failed && self.active(now) && !self.family(now)
            && self.access.as_ref().is_some_and(|a| a.billing_owner)
            && self.renewal.as_ref().is_some_and(|r| r.has_lava_subscription && r.auto_renewal != "disabled")
    }
    pub fn can_checkout(&self, now: u64) -> bool {
        !self.busy && !self.failed && self.consent && self.status.is_some() && self.access.is_some() && !self.active(now) && self.payment_url.is_none()
    }
}
// Strict allowlist; never forward a checkout URL to a non-Lava host.
pub fn payment_url(raw: &str) -> Option<String> {
    if raw.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') { return None; }
    let rest = raw.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    if !matches!(host, "lava.top" | "app.lava.top" | "gate.lava.top") { return None; }
    Some(raw.into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_lava_checkout_hosts() {
        assert!(payment_url("https://app.lava.top/pay?id=1").is_some());
        for v in ["http://lava.top","https://lava.top.evil.test","https://lava.top@evil.test","https://evil.test@lava.top","https://lava.top:443","https://lava.top\\@evil.test"] { assert!(payment_url(v).is_none()); }
    }
    #[test]
    fn failure_or_family_never_allows_billing_mutation() {
        let mut s = Session { status: Some(Status{premium:false,test_premium:false,expires_at:None}), access: Some(Access{premium:false,source:"none".into(),billing_owner:false,expires_at:None}), consent:true, ..Default::default() };
        assert!(s.can_checkout(100));
        s.failed = true;
        assert!(!s.can_checkout(100));
        s.failed = false;
        s.access = Some(Access{premium:true,source:"family".into(),billing_owner:false,expires_at:Some(200.)});
        assert!(s.active(100));
        assert!(!s.can_checkout(100));
        assert!(!s.can_cancel(100));
        assert!(!s.active(200));
    }
}
