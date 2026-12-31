//! # consensus-watch
//!
//! **Majority consensus is NOT truth — measured.** In experiment #7
//! (SuperInstance/thor-metal `d159d40`, 5,063 cross-precision claims), majority
//! consensus was WRONG on 87.4% of the pythagorean-hodograph battery, while a
//! simple dissent-based fragility detector achieved 100% detection of known
//! flips (91/91 PH, 223/223 GEMM), 0/3,899 false alarms on robust controls,
//! and AUC 0.990. Leave-one-out analysis showed NVFP4-only flips are ~60%
//! invisible to the remaining panel — the production format must be in the
//! panel, and a lone dissenter must never be dismissed.
//!
//! This crate ports that detector into a zero-dependency library + CLI for
//! scoring multi-model claims: N respondents x M claims, each claim value a
//! digest-string, integer, float-with-tolerance, or categorical.
//!
//! ## Ported vs reconstructed (see PROVENANCE.md)
//! * **Ported exactly** from `thor-metal/consensus-voting/assay.py` +
//!   `detector_eval.py`: the majority rule (top value wins iff `count*2 > n`,
//!   else tie), the fragile rule (*fragile iff any vote differs from the
//!   anchor*), the leave-one-out predictor (`any_dissent_in_remaining_panel`),
//!   and the majority-divergence / dissent-rate aggregates.
//! * **Reconstructed** (not in the experiment, which used binary labels):
//!   the continuous `fragility_score = n_dissent / n_voters` per claim and
//!   `set_fragility = n_fragile / n_claims` (the experiment's `fragile_rate`).
//!
//! ## The LOO blind spot
//! When exactly ONE respondent deviates, holding that respondent out erases
//! all dissent: leave-one-out cross-validation cannot see the flip. Experiment
//! #7 measured ~60% of NVFP4-only flips invisible this way. Every such claim
//! gets `verdict: LOO_BLIND_SPOT` and a `loo_warning` field.

use std::collections::BTreeMap;

pub mod evidence_bridge;
pub mod json;

use json::Json;

pub const INPUT_SCHEMA: &str = "consensus-watch/claims/v1";
pub const REPORT_SCHEMA: &str = "consensus-watch/v1";
pub const DEFAULT_TOLERANCE: f64 = 1e-9;

/// Claim value semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimKind {
    /// Opaque digest string; exact equality.
    Digest,
    /// Integer; numeric equality.
    Int,
    /// Float; equality within `tolerance` (default 1e-9).
    Float,
    /// Categorical label; exact string equality.
    Categorical,
}

impl ClaimKind {
    pub fn parse(s: &str) -> Option<ClaimKind> {
        match s {
            "digest" => Some(ClaimKind::Digest),
            "int" => Some(ClaimKind::Int),
            "float" => Some(ClaimKind::Float),
            "categorical" => Some(ClaimKind::Categorical),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            ClaimKind::Digest => "digest",
            ClaimKind::Int => "int",
            ClaimKind::Float => "float",
            ClaimKind::Categorical => "categorical",
        }
    }
}

/// One respondent's answer to one claim.
#[derive(Debug, Clone)]
pub struct Ballot {
    pub claim_id: String,
    pub respondent: String,
    pub kind: ClaimKind,
    pub value: String,
    pub tolerance: f64,
}

/// Per-claim vote record.
#[derive(Debug, Clone)]
pub struct Claim {
    pub claim_id: String,
    pub kind: ClaimKind,
    pub tolerance: f64,
    /// (respondent, raw value) in first-seen order.
    pub votes: Vec<(String, String)>,
}

/// N respondents x M claims.
#[derive(Debug, Clone, Default)]
pub struct ClaimSet {
    claims: Vec<Claim>,
    index: BTreeMap<String, usize>,
}

impl ClaimSet {
    pub fn new() -> ClaimSet { ClaimSet::default() }

    /// Add one ballot. Duplicate (claim, respondent) pairs overwrite.
    pub fn add_ballot(&mut self, b: Ballot) -> Result<(), String> {
        let idx = match self.index.get(&b.claim_id) {
            Some(&i) => i,
            None => {
                self.index.insert(b.claim_id.clone(), self.claims.len());
                self.claims.push(Claim {
                    claim_id: b.claim_id.clone(),
                    kind: b.kind,
                    tolerance: b.tolerance,
                    votes: Vec::new(),
                });
                self.claims.len() - 1
            }
        };
        let c = &mut self.claims[idx];
        if c.kind != b.kind {
            return Err(format!("claim {}: conflicting kinds {:?} vs {:?}", c.claim_id, c.kind, b.kind));
        }
        if let Some(slot) = c.votes.iter_mut().find(|(r, _)| *r == b.respondent) {
            slot.1 = b.value;
        } else {
            c.votes.push((b.respondent, b.value));
        }
        Ok(())
    }

    pub fn claims(&self) -> &[Claim] { &self.claims }

    pub fn respondents(&self) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        for c in &self.claims {
            for (r, _) in &c.votes {
                if !seen.contains(r) { seen.push(r.clone()); }
            }
        }
        seen
    }
}

/// Do two raw values agree under the claim's kind + tolerance?
pub fn values_agree(kind: ClaimKind, tol: f64, a: &str, b: &str) -> bool {
    match kind {
        ClaimKind::Digest | ClaimKind::Categorical => a == b,
        ClaimKind::Int => match (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
            (Ok(x), Ok(y)) => x == y,
            _ => a.trim() == b.trim(),
        },
        ClaimKind::Float => match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
            (Ok(x), Ok(y)) => (x - y).abs() <= tol,
            _ => a.trim() == b.trim(),
        },
    }
}

/// Per-claim analysis result.
#[derive(Debug, Clone)]
pub struct ClaimVerdict {
    pub claim_id: String,
    pub kind: ClaimKind,
    pub n_voters: usize,
    /// Representative value of the plurality group, or "tie".
    pub consensus: String,
    pub tie: bool,
    /// Value the panel is scored against: reference (if given) else consensus.
    pub anchor_value: Option<String>,
    pub anchor_source: String,
    pub dissenters: Vec<String>,
    pub n_dissent: usize,
    /// Ported rule: fragile iff any vote differs from the anchor.
    pub fragile: bool,
    /// Reconstructed continuous score: n_dissent / n_voters (0.0..=1.0).
    pub fragility_score: f64,
    pub verdict: Verdict,
    /// True when exactly one respondent deviates: LOO cannot see this flip
    /// (experiment #7: ~60% of NVFP4-only flips invisible to leave-one-out).
    pub loo_blind_spot: bool,
    pub loo_warning: Option<String>,
    /// Present only when a reference was supplied.
    pub majority_divergence: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Stable,
    Split,
    Fragile,
    LooBlindSpot,
}

impl Verdict {
    pub fn as_str(&self) -> &'static str {
        match self {
            Verdict::Stable => "STABLE",
            Verdict::Split => "SPLIT",
            Verdict::Fragile => "FRAGILE",
            Verdict::LooBlindSpot => "LOO_BLIND_SPOT",
        }
    }
}

pub const LOO_WARNING: &str = "exactly one respondent deviates: leave-one-out is blind to this \
flip (experiment #7 measured ~60% of NVFP4-only single-format flips invisible to the remaining \
panel); do not dismiss the lone dissenter and keep the production format in the panel";

/// Ported from assay.py `majority()`: top vote value wins iff count*2 > n,
/// else "tie". Grouping respects kind/tolerance (floats cluster within tol).
pub fn majority<'a>(kind: ClaimKind, tol: f64, votes: &'a [(String, String)]) -> (Option<&'a str>, bool) {
    if votes.is_empty() { return (None, true); }
    // Group by agreement; representative = first-seen raw value.
    let mut reps: Vec<&'a str> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    for (_, v) in votes {
        match reps.iter().position(|r| values_agree(kind, tol, r, v)) {
            Some(i) => counts[i] += 1,
            None => { reps.push(v.as_str()); counts.push(1); }
        }
    }
    let mut best = 0;
    for i in 1..counts.len() {
        if counts[i] > counts[best] { best = i; }
    }
    if counts[best] * 2 > votes.len() {
        (Some(reps[best]), false)
    } else {
        (None, true)
    }
}

/// Score one claim. `reference` = the anchor respondent's value (ground
/// truth), mirroring the experiment's `anchor_verdict`; when None the
/// plurality consensus is used as anchor (and the majority-truth caveat is
/// exactly why the reference column exists).
pub fn score_claim(c: &Claim, reference: Option<&str>) -> ClaimVerdict {
    let n = c.votes.len();
    let (cons_rep, tie) = majority(c.kind, c.tolerance, &c.votes);
    let anchor_value: Option<String>;
    let anchor_source: String;
    if let Some(r) = reference {
        anchor_value = Some(r.to_string());
        anchor_source = "reference".into();
    } else {
        anchor_value = cons_rep.map(|s| s.to_string());
        anchor_source = "consensus".into();
    }
    let dissenters: Vec<String> = match &anchor_value {
        Some(a) => c.votes.iter()
            .filter(|(_, v)| !values_agree(c.kind, c.tolerance, v, a))
            .map(|(r, _)| r.clone()).collect(),
        None => c.votes.iter().map(|(r, _)| r.clone()).collect(), // tie: nobody has a mandate
    };
    let n_dissent = dissenters.len();
    let fragile = n_dissent > 0; // ported rule: any dissent from anchor
    let fragility_score = if n > 0 { n_dissent as f64 / n as f64 } else { 0.0 };
    // Leave-one-out: holding out respondent r removes r's dissent. Dissent is
    // LOO-visible iff some holdout panel still shows dissent. With exactly one
    // dissenter, holding THAT respondent out leaves a unanimous panel -> the
    // flip is invisible to every standard LOO fold (the measured blind spot).
    let loo_blind_spot = fragile && n_dissent == 1 && !tie;
    let verdict = if !fragile {
        Verdict::Stable
    } else if tie {
        Verdict::Split
    } else if loo_blind_spot {
        Verdict::LooBlindSpot
    } else {
        Verdict::Fragile
    };
    ClaimVerdict {
        claim_id: c.claim_id.clone(),
        kind: c.kind,
        n_voters: n,
        consensus: cons_rep.unwrap_or("tie").to_string(),
        tie,
        anchor_value,
        anchor_source,
        dissenters,
        n_dissent,
        fragile,
        fragility_score,
        verdict,
        loo_blind_spot,
        loo_warning: if loo_blind_spot { Some(LOO_WARNING.to_string()) } else { None },
        majority_divergence: reference.and_then(|r| {
            if tie { None } else { cons_rep.map(|m| !values_agree(c.kind, c.tolerance, m, r)) }
        }),
    }
}

/// Set-level summary (ports detector_eval.py aggregates: fragile_rate,
/// majority_wrong_rate, dissent counts).
#[derive(Debug, Clone)]
pub struct SetSummary {
    pub n_claims: usize,
    pub n_respondents: usize,
    pub n_stable: usize,
    pub n_split: usize,
    pub n_fragile: usize,
    pub n_loo_blind_spot: usize,
    /// Reconstructed: fraction of claims flagged fragile (experiment's fragile_rate).
    pub set_fragility: f64,
    /// When a reference was supplied: rate at which the majority consensus
    /// disagrees with ground truth (experiment #7 measured 0.874 on PH claims).
    pub majority_divergence_n: Option<usize>,
    pub majority_divergence_rate: Option<f64>,
}

/// Full scored report.
#[derive(Debug, Clone)]
pub struct Report {
    pub generated_utc: String,
    pub reference_respondent: Option<String>,
    pub verdicts: Vec<ClaimVerdict>,
    pub respondents: Vec<String>,
    pub summary: SetSummary,
}

/// Score a whole claim set. `reference_respondent` names the respondent whose
/// value is treated as ground truth (the experiment's fp64/exact_Q anchor);
/// it still votes in the consensus panel, exactly as fp64 did in #7.
pub fn score(set: &ClaimSet, reference_respondent: Option<&str>) -> Result<Report, String> {
    if set.claims().is_empty() { return Err("empty claim set".into()); }
    let mut verdicts = Vec::new();
    for c in set.claims() {
        let reference = reference_respondent.map(|r| {
            c.votes.iter().find(|(rr, _)| rr == r)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| format!("claim {}: reference respondent '{}' did not answer", c.claim_id, r))
        }).transpose()?;
        verdicts.push(score_claim(c, reference.as_deref()));
    }
    let n_fragile = verdicts.iter().filter(|v| v.fragile).count();
    let div_n = verdicts.iter().filter(|v| v.majority_divergence == Some(true)).count();
    let div_total = verdicts.iter().filter(|v| v.majority_divergence.is_some()).count();
    let summary = SetSummary {
        n_claims: verdicts.len(),
        n_respondents: set.respondents().len(),
        n_stable: verdicts.iter().filter(|v| v.verdict == Verdict::Stable).count(),
        n_split: verdicts.iter().filter(|v| v.verdict == Verdict::Split).count(),
        n_fragile,
        n_loo_blind_spot: verdicts.iter().filter(|v| v.verdict == Verdict::LooBlindSpot).count(),
        set_fragility: if verdicts.is_empty() { 0.0 } else { n_fragile as f64 / verdicts.len() as f64 },
        majority_divergence_n: if reference_respondent.is_some() { Some(div_n) } else { None },
        majority_divergence_rate: if reference_respondent.is_some() && div_total > 0 {
            Some(div_n as f64 / div_total as f64)
        } else if reference_respondent.is_some() { Some(0.0) } else { None },
    };
    Ok(Report {
        generated_utc: utc_now(),
        reference_respondent: reference_respondent.map(|s| s.to_string()),
        verdicts,
        respondents: set.respondents(),
        summary,
    })
}

/// Serialize the report as `consensus-watch/v1` JSON.
pub fn report_to_json(r: &Report) -> Json {
    let mut o = Json::obj();
    o.insert("schema", Json::Str(REPORT_SCHEMA.into()));
    o.insert("generated_utc", Json::Str(r.generated_utc.clone()));
    o.insert("n_claims", Json::Int(r.summary.n_claims as i64));
    o.insert("n_respondents", Json::Int(r.summary.n_respondents as i64));
    o.insert("respondents", Json::Arr(r.respondents.iter().map(|s| Json::Str(s.clone())).collect()));
    o.insert("reference", match &r.reference_respondent {
        Some(s) => Json::Str(s.clone()), None => Json::Null,
    });
    let claims: Vec<Json> = r.verdicts.iter().map(|v| {
        let mut c = Json::obj();
        c.insert("claim_id", Json::Str(v.claim_id.clone()));
        c.insert("kind", Json::Str(v.kind.as_str().into()));
        c.insert("n_voters", Json::Int(v.n_voters as i64));
        c.insert("consensus", Json::Str(v.consensus.clone()));
        c.insert("tie", Json::Bool(v.tie));
        c.insert("anchor_value", match &v.anchor_value { Some(a) => Json::Str(a.clone()), None => Json::Null });
        c.insert("anchor_source", Json::Str(v.anchor_source.clone()));
        c.insert("dissenters", Json::Arr(v.dissenters.iter().map(|s| Json::Str(s.clone())).collect()));
        c.insert("n_dissent", Json::Int(v.n_dissent as i64));
        c.insert("fragile", Json::Bool(v.fragile));
        c.insert("fragility_score", Json::Num(v.fragility_score));
        c.insert("verdict", Json::Str(v.verdict.as_str().into()));
        c.insert("loo_blind_spot", Json::Bool(v.loo_blind_spot));
        c.insert("loo_warning", match &v.loo_warning { Some(w) => Json::Str(w.clone()), None => Json::Null });
        c.insert("majority_divergence", match v.majority_divergence { Some(b) => Json::Bool(b), None => Json::Null });
        c
    }).collect();
    o.insert("claims", Json::Arr(claims));
    let mut s = Json::obj();
    s.insert("n_stable", Json::Int(r.summary.n_stable as i64));
    s.insert("n_split", Json::Int(r.summary.n_split as i64));
    s.insert("n_fragile", Json::Int(r.summary.n_fragile as i64));
    s.insert("n_loo_blind_spot", Json::Int(r.summary.n_loo_blind_spot as i64));
    s.insert("set_fragility", Json::Num(r.summary.set_fragility));
    s.insert("majority_divergence_n", match r.summary.majority_divergence_n { Some(n) => Json::Int(n as i64), None => Json::Null });
    s.insert("majority_divergence_rate", match r.summary.majority_divergence_rate { Some(x) => Json::Num(x), None => Json::Null });
    o.insert("summary", s);
    let mut p = Json::obj();
    p.insert("experiment", Json::Str("#7 cross-precision consensus voting".into()));
    p.insert("source", Json::Str("SuperInstance/thor-metal d159d40 consensus-voting/ (assay.py, detector_eval.py)".into()));
    p.insert("measured", Json::Str("5,063 claims; 100% detection of known flips (91/91 PH, 223/223 GEMM); 0/3,899 false alarms; AUC 0.990; majority consensus wrong on 87.4% of PH claims; NVFP4-only flips ~60% invisible to leave-one-out".into()));
    p.insert("scorer", Json::Str("majority/fragile/LOO rules ported from assay.py; continuous fragility_score reconstructed (see PROVENANCE.md)".into()));
    o.insert("provenance", p);
    o
}

// ---------- input parsing ----------

fn ballot_from_fields(claim_id: &str, respondent: &str, kind: &str, value: &str, tol: Option<f64>) -> Result<Ballot, String> {
    let k = ClaimKind::parse(kind).ok_or_else(|| format!("unknown kind '{}' (want digest|int|float|categorical)", kind))?;
    Ok(Ballot {
        claim_id: claim_id.to_string(),
        respondent: respondent.to_string(),
        kind: k,
        value: value.to_string(),
        tolerance: tol.unwrap_or(DEFAULT_TOLERANCE),
    })
}

/// Parse JSONL `consensus-watch/claims/v1`: one object per line with
/// {claim_id, respondent, kind, value[, tolerance]}. An optional first line
/// {"schema": "consensus-watch/claims/v1"} is accepted and skipped.
pub fn parse_jsonl(src: &str) -> Result<ClaimSet, String> {
    let mut set = ClaimSet::new();
    for (ln, line) in src.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() { continue; }
        let j = json::parse(t).map_err(|e| format!("line {}: {}", ln + 1, e))?;
        if j.get("schema").and_then(|s| s.as_str()) == Some(INPUT_SCHEMA) && j.get("claim_id").is_none() {
            continue; // header line
        }
        let claim_id = j.get("claim_id").and_then(|s| s.as_str()).ok_or_else(|| format!("line {}: missing claim_id", ln + 1))?;
        let respondent = j.get("respondent").and_then(|s| s.as_str()).ok_or_else(|| format!("line {}: missing respondent", ln + 1))?;
        let kind = j.get("kind").and_then(|s| s.as_str()).ok_or_else(|| format!("line {}: missing kind", ln + 1))?;
        let value = match j.get("value") {
            Some(Json::Str(s)) => s.clone(),
            Some(Json::Int(i)) => i.to_string(),
            Some(Json::Num(n)) => format!("{}", n),
            Some(Json::Bool(b)) => b.to_string(),
            _ => return Err(format!("line {}: missing/invalid value", ln + 1)),
        };
        let tol = j.get("tolerance").and_then(|t| t.as_f64());
        set.add_ballot(ballot_from_fields(claim_id, respondent, kind, &value, tol)?)?;
    }
    Ok(set)
}

/// Parse the CSV convenience shape:
/// `claim_id,respondent,kind,value[,tolerance]` with a header row.
/// Minimal splitter: no embedded commas/quotes (use JSONL for those).
pub fn parse_csv(src: &str) -> Result<ClaimSet, String> {
    let mut set = ClaimSet::new();
    let mut header: Option<Vec<String>> = None;
    for (ln, line) in src.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() { continue; }
        let fields: Vec<&str> = t.split(',').map(|f| f.trim()).collect();
        if header.is_none() {
            if fields[0] == "claim_id" {
                header = Some(fields.iter().map(|s| s.to_string()).collect());
                continue;
            }
            header = Some(vec!["claim_id".into(), "respondent".into(), "kind".into(), "value".into(), "tolerance".into()]);
        }
        let h = header.clone().unwrap();
        if fields.len() < 4 || fields.len() > h.len().max(5) {
            return Err(format!("line {}: expected {} columns, got {}", ln + 1, h.len(), fields.len()));
        }
        let get = |name: &str| -> Option<&str> {
            h.iter().position(|c| c == name).and_then(|i| fields.get(i).copied())
        };
        let claim_id = get("claim_id").ok_or_else(|| format!("line {}: no claim_id column", ln + 1))?;
        let respondent = get("respondent").ok_or_else(|| format!("line {}: no respondent column", ln + 1))?;
        let kind = get("kind").ok_or_else(|| format!("line {}: no kind column", ln + 1))?;
        let value = get("value").ok_or_else(|| format!("line {}: no value column", ln + 1))?;
        let tol = get("tolerance").and_then(|s| s.parse::<f64>().ok());
        set.add_ballot(ballot_from_fields(claim_id, respondent, kind, value, tol)?)?;
    }
    Ok(set)
}

/// Dispatch on extension/content: `.csv` -> CSV, otherwise JSONL.
pub fn parse_input(path: &str, src: &str) -> Result<ClaimSet, String> {
    if path.ends_with(".csv") { parse_csv(src) } else { parse_jsonl(src) }
}

// ---------- demo ----------

/// Built-in reproduction of experiment #7's shape:
/// 1. a synthetic 5-respondent panel with one planted flip -> detected;
/// 2. an NVFP4-only flip (single deviant) -> LOO_BLIND_SPOT.
pub fn demo_set() -> ClaimSet {
    let mut set = ClaimSet::new();
    let panel = ["fp64", "fp32", "fp8_e4m3", "fp6_e3m2", "nvfp4"];
    // Claim 1: unanimous sign verdict -> STABLE.
    for p in panel {
        set.add_ballot(Ballot { claim_id: "gemm_sign_unanimous".into(), respondent: p.into(), kind: ClaimKind::Categorical, value: "pos".into(), tolerance: DEFAULT_TOLERANCE }).unwrap();
    }
    // Claim 2: one planted flip (fp8_e4m3 says neg) -> detected, single deviant.
    for p in panel {
        let v = if p == "fp8_e4m3" { "neg" } else { "pos" };
        set.add_ballot(Ballot { claim_id: "gemm_sign_planted_flip".into(), respondent: p.into(), kind: ClaimKind::Categorical, value: v.into(), tolerance: DEFAULT_TOLERANCE }).unwrap();
    }
    // Claim 3: NVFP4-only flip on a float decision value -> LOO_BLIND_SPOT.
    for p in panel {
        let v = if p == "nvfp4" { "-0.03125" } else { "0.482" };
        set.add_ballot(Ballot { claim_id: "gemm_margin_nvfp4_only".into(), respondent: p.into(), kind: ClaimKind::Float, value: v.into(), tolerance: DEFAULT_TOLERANCE }).unwrap();
    }
    // Claim 4: two deviants, majority intact -> FRAGILE (LOO-visible).
    for p in panel {
        let v = if p == "fp6_e3m2" || p == "nvfp4" { "B" } else { "A" };
        set.add_ballot(Ballot { claim_id: "evalue_cross_split".into(), respondent: p.into(), kind: ClaimKind::Digest, value: v.into(), tolerance: DEFAULT_TOLERANCE }).unwrap();
    }
    set
}

// ---------- time ----------

fn utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    civil_from_days(secs)
}

/// Days-from-civil inverse (Howard Hinnant's algorithm), std-only.
fn civil_from_days(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, h, mi, s)
}
