//! Bridge toward `fleet-evidence` (anytime-valid e-values, canonical tapes).
//!
//! consensus-watch 0.1.0 is deliberately ZERO-dependency: it does NOT link
//! fleet-evidence. Instead this module emits JSON in the fleet-evidence
//! `Measurement` wire shape
//!
//! ```json
//! {"kind":"consensus","subject":"<claim_id>","value":"<verdict>","note":"<compact consensus-watch/v1 claim JSON>"}
//! ```
//!
//! which fleet-evidence's tape recorder ingests as-is (see
//! `fleet-evidence/src/tape.rs`: `Measurement { kind, subject, value, note }`).
//! Planned 0.2.0 integration: score claims -> convert fragility counts into an
//! anytime-valid e-value against the null "panel is stable" and record the
//! measurement on a hash-chained tape.

use crate::json::Json;
use crate::{report_to_json, Report};

pub const MEASUREMENT_KIND: &str = "consensus";

/// One fleet-evidence-shaped measurement line per claim.
pub fn measurements(r: &Report) -> Vec<String> {
    let full = report_to_json(r);
    let mut out = Vec::new();
    if let Some(Json::Arr(claims)) = full.get("claims") {
        for c in claims {
            let mut m = Json::obj();
            m.insert("kind", Json::Str(MEASUREMENT_KIND.into()));
            m.insert("subject", c.get("claim_id").cloned().unwrap_or(Json::Null));
            m.insert("value", c.get("verdict").cloned().unwrap_or(Json::Null));
            m.insert("note", Json::Str(c.to_string_pretty(0).replace('\n', "")));
            out.push(m.to_string_pretty(0).replace('\n', ""));
        }
    }
    out
}

/// Set-level measurement (one line summarizing the whole scored set).
pub fn set_measurement(r: &Report) -> String {
    let mut m = Json::obj();
    m.insert("kind", Json::Str(MEASUREMENT_KIND.into()));
    m.insert("subject", Json::Str("claim_set".into()));
    m.insert(
        "value",
        Json::Str(
            if r.summary.n_fragile > 0 {
                "FRAGILE"
            } else {
                "STABLE"
            }
            .into(),
        ),
    );
    m.insert(
        "note",
        Json::Str(format!(
            "n_claims={} n_fragile={} set_fragility={:.4} n_loo_blind_spot={}",
            r.summary.n_claims,
            r.summary.n_fragile,
            r.summary.set_fragility,
            r.summary.n_loo_blind_spot
        )),
    );
    m.to_string_pretty(0).replace('\n', "")
}
