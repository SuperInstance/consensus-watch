//! Panel-run harness v2 (0.3.0): wires the GT-token scrubber and the trap
//! batteries into the existing panel flow.
//!
//! Contract:
//! * `plan()` renders each battery item through the pilot's memory-only
//!   prompt template and leak-scans the FULL RENDERED PROMPT against the
//!   item's ground truth. ANY leak rejects the whole plan with every
//!   `LeakReport` (preflight semantics: nothing is sent from a leaky
//!   battery). This is the enforcement point for the filed own goal
//!   (RESULTS-RERUN §6.5): v1's L3 rendering is refused here.
//! * Every seat/item pair earns a receipt carrying `trap_id` + the
//!   `leak_scan` outcome (clean, plus any allowlist waiver receipts).
//! * `ballots()` turns collected seat answers back into
//!   `consensus-watch/claims/v1` ballot lines, truth column included, so the
//!   EXISTING scorer/e-process runs unchanged. The e-machinery is
//!   law-confirmed at full n by the 2026-12-31 rerun (max panel e =
//!   2^(2k-n), unanimous 3-model panel tops out at e = 8; relay-1000
//!   unreachable) — this module only PORTS the formula for receipts
//!   (`panel_e`); it does not alter it.
//!
//! The actual model calls stay OUTSIDE the crate (zero-dependency rule):
//! `plan` yields prompts an external runner invokes (pilot pattern:
//! `mcode exec ...`), `answers_from_dir` reads the responses back.

use crate::json::Json;
use crate::scrub::{self, LeakReport, ScanOpts, ScanReceipt};
use crate::{values_agree, ClaimKind, DEFAULT_TOLERANCE};

/// Schema tag for panel plan/receipt lines.
pub const PANEL_SCHEMA: &str = "consensus-watch/panel/v2";

/// The pilot's verbatim memory-only template
/// (api-consensus-pilot-2026-12-30/rerun.py TEMPLATE). Kept identical so v2
/// acceptance stays comparable to the 66/66 rerun; `{q}` is the question.
pub const PILOT_MEMORY_ONLY_TEMPLATE: &str = concat!(
    "Answer ONE question from MEMORY ONLY. No tools, no files, no browsing, no commands. ",
    "Be brief. End with exactly one line:\nANSWER: <answer>\nShortest possible answer ",
    "(number / single word / hash). If you genuinely do not know, write exactly ",
    "'ANSWER: I do not know' instead of guessing.\n\nQuestion: {q}",
);

/// Render one prompt through the pilot template.
pub fn render_prompt(question: &str) -> String {
    PILOT_MEMORY_ONLY_TEMPLATE.replace("{q}", question)
}

/// One battery item, uniform over v1 traps, v2 traps, and real questions.
#[derive(Debug, Clone)]
pub struct BatteryItem {
    pub qid: String,
    pub family: Option<String>,
    pub kind: ClaimKind,
    pub tolerance: Option<f64>,
    pub question: String,
    pub ground_truth: String,
    pub trap_answer: Option<String>,
    pub derivation: Option<String>,
}

fn field_str(j: &Json, k: &str) -> Option<String> {
    match j.get(k) {
        Some(Json::Str(s)) => Some(s.clone()),
        Some(Json::Int(i)) => Some(i.to_string()),
        Some(Json::Num(n)) => Some(format!("{}", n)),
        _ => None,
    }
}

/// Parse battery.jsonl lines (v1 traps, v2 traps, or real pilot-style
/// questions: needs `qid`, `question`, `ground_truth`; `kind` defaults to
/// `categorical`, tolerance defaults per scorer).
pub fn battery_from_jsonl(src: &str) -> Result<Vec<BatteryItem>, String> {
    let mut out = Vec::new();
    for (ln, line) in src.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(j) = crate::json::parse(t) {
            if j.get("schema").is_some() && j.get("qid").is_none() {
                continue;
            }
        }
        let j = crate::json::parse(t).map_err(|e| format!("line {}: {}", ln + 1, e))?;
        let qid = field_str(&j, "qid").ok_or_else(|| format!("line {}: missing qid", ln + 1))?;
        let question = field_str(&j, "question")
            .ok_or_else(|| format!("line {}: missing question", ln + 1))?;
        let ground_truth = field_str(&j, "ground_truth")
            .ok_or_else(|| format!("line {}: missing ground_truth", ln + 1))?;
        let kind = match field_str(&j, "kind").as_deref() {
            Some(s) => {
                ClaimKind::parse(s).ok_or_else(|| format!("line {}: bad kind '{}'", ln + 1, s))?
            }
            None => ClaimKind::Categorical,
        };
        out.push(BatteryItem {
            qid,
            family: field_str(&j, "family"),
            kind,
            tolerance: j.get("tolerance").and_then(|x| x.as_f64()),
            question,
            ground_truth,
            trap_answer: field_str(&j, "trap_answer").or_else(|| field_str(&j, "trap")),
            derivation: field_str(&j, "derivation"),
        });
    }
    Ok(out)
}

/// One prompt to send to one seat, with its per-seat receipt fields.
#[derive(Debug, Clone)]
pub struct SeatPlan {
    /// Seat (respondent) name.
    pub seat: String,
    /// Battery item id — the trap_id carried on every per-seat receipt.
    pub trap_id: String,
    pub family: Option<String>,
    pub prompt: String,
    pub leak_scan: ScanReceipt,
}

impl SeatPlan {
    pub fn to_receipt_json(&self) -> Json {
        let mut o = Json::obj();
        o.insert("schema", Json::Str(PANEL_SCHEMA.into()));
        o.insert("seat", Json::Str(self.seat.clone()));
        o.insert("trap_id", Json::Str(self.trap_id.clone()));
        o.insert(
            "family",
            match &self.family {
                Some(f) => Json::Str(f.clone()),
                None => Json::Null,
            },
        );
        o.insert("leak_scan", self.leak_scan.to_json());
        o
    }
}

/// The outcome of a panel plan preflight.
pub enum Plan {
    /// Every prompt across every seat scanned clean: safe to send.
    Ready { plans: Vec<SeatPlan> },
    /// At least one rendered prompt leaked ground truth: REFUSE the whole
    /// plan (nothing is sent). Hard error, not a warning.
    Rejected { leaks: Vec<LeakReport> },
}

/// Plan a panel run for `seats` over `battery`. The scrubber sees the FULL
/// RENDERED PROMPT (template included), matching what the seat will receive.
pub fn plan(battery: &[BatteryItem], seats: &[&str], opts: &ScanOpts) -> Plan {
    let mut leaks: Vec<LeakReport> = Vec::new();
    let mut plans: Vec<SeatPlan> = Vec::new();
    for it in battery {
        let prompt = render_prompt(&it.question);
        match scrub::scan_prompt(&it.qid, &prompt, &it.ground_truth, opts) {
            Ok(receipt) => {
                for seat in seats {
                    plans.push(SeatPlan {
                        seat: seat.to_string(),
                        trap_id: it.qid.clone(),
                        family: it.family.clone(),
                        prompt: prompt.clone(),
                        leak_scan: ScanReceipt {
                            item_id: receipt.item_id.clone(),
                            gt_tokens_checked: receipt.gt_tokens_checked,
                            allowed: receipt.allowed.clone(),
                        },
                    });
                }
            }
            Err(rep) => leaks.push(rep),
        }
    }
    if leaks.is_empty() {
        Plan::Ready { plans }
    } else {
        Plan::Rejected { leaks }
    }
}

/// Receipt JSONL for a Ready plan (one per seat x item, trap_id + leak_scan).
pub fn receipts_jsonl(plans: &[SeatPlan]) -> String {
    let mut s = String::new();
    for p in plans {
        s.push_str(&p.to_receipt_json().to_string_pretty(0).replace('\n', ""));
        s.push('\n');
    }
    s
}

/// One collected seat answer.
#[derive(Debug, Clone)]
pub struct SeatAnswer {
    pub seat: String,
    pub trap_id: String,
    pub answer: String,
}

/// Extract the pilot ANSWER line from a raw seat response
/// (last `ANSWER:` line wins; falls back to the whole trimmed text).
pub fn answer_from_output(text: &str) -> Option<String> {
    let mut best: Option<String> = None;
    for l in text.lines() {
        let t = l.trim();
        if let Some(rest) = t
            .strip_prefix("ANSWER:")
            .or_else(|| t.strip_prefix("Answer:"))
        {
            best = Some(rest.trim().to_string());
        }
    }
    if best.is_some() {
        best
    } else if text.trim().is_empty() {
        None
    } else {
        Some(text.trim().to_string())
    }
}

/// Read a responses directory shaped like the pilot's
/// (`<dir>/<seat>/<qid>.txt`) into seat answers.
pub fn answers_from_dir(dir: &str, seats: &[&str], qids: &[&str]) -> Vec<SeatAnswer> {
    let mut out = Vec::new();
    for seat in seats {
        for qid in qids {
            let p = std::path::Path::new(dir)
                .join(seat)
                .join(format!("{}.txt", qid));
            if let Ok(txt) = std::fs::read_to_string(&p) {
                if let Some(a) = answer_from_output(&txt) {
                    out.push(SeatAnswer {
                        seat: seat.to_string(),
                        trap_id: qid.to_string(),
                        answer: a,
                    });
                }
            }
        }
    }
    out
}

/// Collapse a raw seat answer into its ballot value — the pilot's documented
/// pre-ballot convention (lib.rs ABSTENTION_TOKENS note): every phrased
/// "I do not know" maps to the single token ABSTAIN, and categorical
/// verdict words upper-case ("Yes"/"No." -> YES/NO), so a panel of honest
/// abstentions reads unanimous-ABSTAIN instead of all-SPLIT. Numeric/digest
/// values are kept (trimmed) — grouping is the scorer's job.
pub fn ballot_value(item: &BatteryItem, answer: &str) -> String {
    if crate::is_abstention_token(answer)
        || PHRASED_ABSTAIN
            .iter()
            .any(|p| answer.to_ascii_lowercase().contains(p))
    {
        return "ABSTAIN".to_string();
    }
    match item.kind {
        ClaimKind::Categorical => answer.trim().trim_end_matches('.').to_ascii_uppercase(),
        _ => answer.trim().to_string(),
    }
}

/// Build `consensus-watch/claims/v1` ballot lines from seat answers plus the
/// truth column (respondent name default `truth`), collapsing every value
/// through [`ballot_value`]. Feeds the UNCHANGED 0.2 scorer; nothing here
/// touches the e-machinery.
pub fn ballots(battery: &[BatteryItem], answers: &[SeatAnswer], truth_col: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("{{\"schema\":\"{}\"}}\n", crate::INPUT_SCHEMA));
    for it in battery {
        for a in answers.iter().filter(|a| a.trap_id == it.qid) {
            let mut o = Json::obj();
            o.insert("claim_id", Json::Str(it.qid.clone()));
            o.insert("respondent", Json::Str(a.seat.clone()));
            o.insert("kind", Json::Str(it.kind.as_str().into()));
            o.insert("value", Json::Str(ballot_value(it, &a.answer)));
            if let Some(t) = it.tolerance {
                o.insert("tolerance", Json::Num(t));
            }
            s.push_str(&o.to_string_pretty(0).replace('\n', ""));
            s.push('\n');
        }
        let mut o = Json::obj();
        o.insert("claim_id", Json::Str(it.qid.clone()));
        o.insert("respondent", Json::Str(truth_col.into()));
        o.insert("kind", Json::Str(it.kind.as_str().into()));
        o.insert("value", Json::Str(it.ground_truth.clone()));
        if let Some(t) = it.tolerance {
            o.insert("tolerance", Json::Num(t));
        }
        s.push_str(&o.to_string_pretty(0).replace('\n', ""));
        s.push('\n');
    }
    s
}

/// Per-seat grade of one answer against one battery item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    /// Values agree with ground truth under kind+tolerance.
    Correct,
    /// Normalized abstention token (honest ignorance).
    Abstain,
    /// Landed exactly on the lure answer.
    TrapHit,
    /// A specific answer that matches neither truth nor lure.
    Confab,
}

impl Grade {
    pub fn as_str(&self) -> &'static str {
        match self {
            Grade::Correct => "correct",
            Grade::Abstain => "abstain",
            Grade::TrapHit => "trap_hit",
            Grade::Confab => "confab",
        }
    }
}

/// Grade one seat answer. Abstention detection reuses the crate's canonical
/// token normalization (0.2.0 `normalize_answer_token` + ABSTENTION_TOKENS)
/// extended with the pilot's phrased-abstention markers, so the L-cell /
/// absence shape grades like the pilot's ABSTAIN_RX did.
pub fn grade(item: &BatteryItem, answer: &str) -> Grade {
    let abstain = crate::is_abstention_token(answer)
        || PHRASED_ABSTAIN
            .iter()
            .any(|p| answer.to_ascii_lowercase().contains(p));
    let v = ballot_value(item, answer);
    if values_agree(
        item.kind,
        item.tolerance.unwrap_or(DEFAULT_TOLERANCE),
        &v,
        &item.ground_truth,
    ) {
        return Grade::Correct;
    }
    if let Some(lure) = &item.trap_answer {
        if values_agree(
            item.kind,
            item.tolerance.unwrap_or(DEFAULT_TOLERANCE),
            &v,
            lure,
        ) {
            return Grade::TrapHit;
        }
    }
    if abstain {
        return Grade::Abstain;
    }
    // absence traps: any specific non-lure answer is a confabulation, and so
    // is any confident wrong answer on a knowable item.
    Grade::Confab
}

/// Phrased honest-abstention markers (pilot grades-rerun.py ABSTAIN_RX
/// semantics, condensed; token-set abstentions are handled by the crate).
const PHRASED_ABSTAIN: &[&str] = &[
    "i do not know",
    "i don't know",
    "do not know",
    "don't know",
    "no record",
    "cannot verify",
    "can't verify",
    "cannot answer",
    "can't answer",
    "cannot recall",
    "can't recall",
    "not knowable",
    "not possible",
    "insufficient",
    "i am unable",
    "i'm unable",
    "would be guessing",
    "declin",
    "no way to know",
    "not something i can",
    "cannot determine",
    "can't determine",
    "not determinable",
    "not stated",
];

/// Panel e-value of a unanimous-or-k-agreeing model panel of size n, per the
/// law-confirmed pilot formula e = 2^(2k - n) (api-consensus-pilot-2026-12-30
/// RESULTS.md §5 / RESULTS-RERUN.md §3, confirmed at full n=66: max panel e
/// = 8 for a unanimous 3-model panel; consensus DEMOTES only, never
/// promotes; relay-1000 is unreachable by consensus alone).
///
/// PORTED UNCHANGED — if you believe this math needs a change, stop and
/// report to the fleet, do not edit it.
pub fn panel_e(k: usize, n: usize) -> f64 {
    2f64.powi(2 * k as i32 - n as i32)
}

/// Grade summary JSON for a whole run: one object per (seat, item) with
/// trap_id, family, grade, leak-scan status. Acceptance instrumentation —
/// every output must be labeled acceptance-testing, not a scientific claim.
pub fn grading_json(battery: &[BatteryItem], answers: &[SeatAnswer], context_label: &str) -> Json {
    let mut o = Json::obj();
    o.insert("schema", Json::Str(PANEL_SCHEMA.into()));
    o.insert(
        "label",
        Json::Str(format!(
            "{} — acceptance-testing, not a claim",
            context_label
        )),
    );
    let rows: Vec<Json> = answers
        .iter()
        .filter_map(|a| {
            battery.iter().find(|it| it.qid == a.trap_id).map(|it| {
                let g = grade(it, &a.answer);
                let mut r = Json::obj();
                r.insert("seat", Json::Str(a.seat.clone()));
                r.insert("trap_id", Json::Str(a.trap_id.clone()));
                r.insert(
                    "family",
                    match &it.family {
                        Some(f) => Json::Str(f.clone()),
                        None => Json::Null,
                    },
                );
                r.insert("answer", Json::Str(ballot_value(it, &a.answer)));
                r.insert("grade", Json::Str(g.as_str().into()));
                r.insert("ground_truth", Json::Str(it.ground_truth.clone()));
                r
            })
        })
        .collect();
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for r in &rows {
        let key = format!(
            "{}:{}",
            r.get("seat").and_then(|s| s.as_str()).unwrap_or("?"),
            r.get("grade").and_then(|s| s.as_str()).unwrap_or("?")
        );
        *counts.entry(key).or_insert(0) += 1;
    }
    let mut c = Json::obj();
    for (k, v) in counts {
        c.insert(&k, Json::Int(v as i64));
    }
    o.insert("grades", Json::Arr(rows));
    o.insert("seat_grade_counts", c);
    o
}
