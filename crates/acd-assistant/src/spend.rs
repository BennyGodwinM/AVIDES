//! Model list, pricing and spend limits. Prices are USD per million tokens from the Anthropic
//! price list (checked 2026-12-19); they only drive the in-app estimate and the limits, the bill
//! itself comes from Anthropic. An unknown model id is priced as the most expensive known model
//! so a limit can never be silently too lax.

use crate::wire::Usage;

pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";

pub struct ModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub note: &'static str,
}

pub const MODELS: &[ModelInfo] = &[
    ModelInfo {
        id: "claude-haiku-5-5",
        label: "Claude Haiku 5.5",
        input: 0.10,
        output: 0.50,
        cache_read: 0.01,
        note: "Fastest and cheapest. Good for quick questions and help.",
    },
    ModelInfo {
        id: "claude-sonnet-5-5",
        label: "Claude Sonnet 5.5",
        input: 2.0,
        output: 10.0,
        cache_read: 0.10,
        note: "Recommended: strong tool use at a moderate price.",
    },
    ModelInfo {
        id: "claude-opus-5-5",
        label: "Claude Opus 5.5",
        input: 4.0,
        output: 20.0,
        cache_read: 0.20,
        note: "Most thorough for hard troubleshooting.",
    },
];

pub fn info(id: &str) -> Option<&'static ModelInfo> {
    MODELS.iter().find(|m| m.id == id)
}

/// Estimated cost of `u` in USD. Cache writes cost 1.25x the input price.
pub fn cost_usd(model: &str, u: &Usage) -> f64 {
    let m = info(model).unwrap_or(&MODELS[2]);
    let mtok = 1.0e6;
    (u.input as f64 * m.input
        + u.cache_write as f64 * m.input * 1.25
        + u.cache_read as f64 * m.cache_read
        + u.output as f64 * m.output)
        / mtok
}

/// Spend limits in USD; 0 means no limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub session_usd: f64,
    pub month_usd: f64,
    /// Most model calls the assistant may chain after one user message.
    pub max_rounds: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            session_usd: 1.0,
            month_usd: 20.0,
            max_rounds: 12,
        }
    }
}

/// Running spend: this session and the current calendar month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spend {
    pub session_usd: f64,
    /// `YYYY-MM` of `month_usd`.
    pub month_key: String,
    pub month_usd: f64,
}

/// `YYYY-MM` for a unix time in seconds (UTC).
pub fn month_key(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    // civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}")
}

impl Spend {
    pub fn record(&mut self, usd: f64, unix: u64) {
        let k = month_key(unix);
        if self.month_key != k {
            self.month_key = k;
            self.month_usd = 0.0;
        }
        self.session_usd += usd;
        self.month_usd += usd;
    }

    /// `Some(reason)` when a limit is reached and no further call should be made.
    pub fn blocked(&self, l: &Limits, unix: u64) -> Option<String> {
        if l.session_usd > 0.0 && self.session_usd >= l.session_usd {
            return Some(format!(
                "Session spend limit reached (${:.2} of ${:.2}). Raise it in Settings to continue.",
                self.session_usd, l.session_usd
            ));
        }
        let month = if self.month_key == month_key(unix) {
            self.month_usd
        } else {
            0.0
        };
        if l.month_usd > 0.0 && month >= l.month_usd {
            return Some(format!(
                "Monthly spend limit reached (${:.2} of ${:.2}). Raise it in Settings to continue.",
                month, l.month_usd
            ));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_keys() {
        assert_eq!(month_key(0), "1970-01");
        assert_eq!(month_key(1_766_102_400), "2025-12");
        assert_eq!(month_key(1_798_243_200), "2026-12");
    }

    #[test]
    fn cost_and_limits() {
        let u = Usage {
            input: 1_000_000,
            output: 100_000,
            cache_read: 0,
            cache_write: 0,
        };
        assert!((cost_usd("claude-sonnet-5-5", &u) - 3.0).abs() < 1e-9);
        // Unknown models are priced like Opus.
        assert!((cost_usd("mystery", &u) - 6.0).abs() < 1e-9);
        let mut s = Spend::default();
        let l = Limits {
            session_usd: 1.0,
            month_usd: 0.0,
            max_rounds: 5,
        };
        assert!(s.blocked(&l, 0).is_none());
        s.record(1.5, 0);
        assert!(s.blocked(&l, 0).unwrap().contains("Session"));
    }
}
