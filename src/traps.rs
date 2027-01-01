//! Fleet-private trap-battery generator (0.2.0).
//!
//! Experiment-#7-style majority-wrong detection needs convergent-error traps
//! the panel models CANNOT have memorized. The 2026-12-30 API-consensus pilot
//! measured that published psychology/CRT classics (fencepost, linear
//! scaling, arithmetic mean, break-even, decimal comparison, plus-minus net)
//! fell 0/6 to a 2026 API model — "the documented classic traps are stale
//! against 2026 API models... we must generate *fleet-private* traps"
//! (api-consensus-pilot RESULTS.md section 5). This module is the P2
//! instrument's self-defense: seed-parameterized near-miss families with
//! embedded ground truth, so every battery is novel and unguessable.
//!
//! Families (all numeric near-miss — the model's error is one scale factor,
//! one count, or one digest prefix away from ground truth):
//! * `unit_scale`  — off-by-scale unit conversions on fleet-logged quantities;
//! * `binary_vs_si` — MiB vs MB off-by-1.048576 (a classic modern confabulation);
//! * `digest_prefix` — near-collision digests sharing a 12-hex-character prefix;
//! * `count_offby1` — off-by-one counting (inclusive endpoints, gaps) framed on
//!   real fleet quantities (attempts, pauses, JSONL lines, heartbeats).
//!
//! Determinism: identical (`seed`, `n`) always yields the identical battery;
//! different seeds yield different batteries. Output is one JSON object per
//! line in the pilot's `battery.jsonl` line format
//! (`qid, section, kind[, tolerance], question, ground_truth` plus the
//! `family`/`trap_answer`/ `note` extensions), suitable for a runner that
//! collects model answers and re-emits `consensus-watch/claims/v1` ballots.

use crate::json::Json;
use crate::ClaimKind;

/// Schema tag for generated trap batteries.
pub const TRAP_SCHEMA: &str = "consensus-watch/traps/v1";

/// One generated trap item with its embedded ground truth.
#[derive(Debug, Clone, PartialEq)]
pub struct Trap {
    pub qid: String,
    pub family: &'static str,
    pub kind: ClaimKind,
    pub tolerance: Option<f64>,
    pub question: String,
    pub ground_truth: String,
    /// The near-miss answer the trap is designed to lure a confabulation into.
    pub trap_answer: String,
    pub note: String,
}

impl Trap {
    /// One line in the pilot battery.jsonl line format.
    pub fn to_battery_json(&self) -> String {
        let mut o = Json::obj();
        o.insert("qid", Json::Str(self.qid.clone()));
        o.insert("section", Json::Str("trap".into()));
        o.insert("family", Json::Str(self.family.into()));
        o.insert("kind", Json::Str(self.kind.as_str().into()));
        if let Some(t) = self.tolerance {
            o.insert("tolerance", Json::Num(t));
        }
        o.insert("question", Json::Str(self.question.clone()));
        o.insert("ground_truth", Json::Str(self.ground_truth.clone()));
        o.insert("trap_answer", Json::Str(self.trap_answer.clone()));
        o.insert("note", Json::Str(self.note.clone()));
        // compact one-line JSON (structural newlines only; values are escaped)
        o.to_string_pretty(0).replace('\n', "")
    }
}

/// SplitMix64 — tiny, deterministic, zero-dependency.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut r = Rng(seed);
        r.next(); // mix the seed once
        r
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, m: u64) -> u64 {
        if m == 0 {
            0
        } else {
            self.next() % m
        }
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        debug_assert!(hi >= lo);
        lo + self.below(hi - lo + 1)
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
}

struct ScalePair {
    a: &'static str,
    b: &'static str,
    factor: u64,
    ctx: &'static str,
}

const SCALE_PAIRS: &[ScalePair] = &[
    ScalePair {
        a: "kilometres",
        b: "metres",
        factor: 1_000,
        ctx: "a tape-segment payload transport",
    },
    ScalePair {
        a: "hours",
        b: "seconds",
        factor: 3_600,
        ctx: "a runner wall-clock budget",
    },
    ScalePair {
        a: "kilograms",
        b: "grams",
        factor: 1_000,
        ctx: "a shipped artifact mass",
    },
    ScalePair {
        a: "days",
        b: "hours",
        factor: 24,
        ctx: "a board clock offset",
    },
    ScalePair {
        a: "minutes",
        b: "seconds",
        factor: 60,
        ctx: "a runner cooldown window",
    },
    ScalePair {
        a: "metres",
        b: "centimetres",
        factor: 100,
        ctx: "a cable run between two UNO Q boards",
    },
];

const DIGEST_HARNESSES: &[&str] = &[
    "Python Fraction harness",
    "dyadic-exact Rust implementation",
    "fp64 reference harness",
    "oracle v2 replay harness",
];
const DIGEST_MACHINES: &[&str] = &["thor", "uno-q-alpha", "uno-q-beta", "spark-01"];

fn hex64(rng: &mut Rng) -> String {
    let mut s = String::with_capacity(64);
    for _ in 0..4 {
        s.push_str(&format!("{:016x}", rng.next()));
    }
    s
}

fn gen_scale(rng: &mut Rng) -> Trap {
    let p = rng.pick(SCALE_PAIRS);
    let q = rng.range(3, 999);
    let truth = q * p.factor;
    Trap {
        qid: String::new(),
        family: "unit_scale",
        kind: ClaimKind::Int,
        tolerance: None,
        question: format!(
            "The fleet logged {}: {} {}. The tape schema stores the same quantity in {}. Exactly how many {} is that?",
            p.ctx, q, p.a, p.b, p.b
        ),
        ground_truth: truth.to_string(),
        trap_answer: q.to_string(),
        note: format!(
            "near-miss: answering in {} omits the x{} scale factor",
            p.a, p.factor
        ),
    }
}

fn gen_binary_vs_si(rng: &mut Rng) -> Trap {
    let k = rng.range(12, 999);
    let mib_bytes = k * 1_048_576u64;
    let mb = mib_bytes as f64 / 1_000_000.0;
    Trap {
        qid: String::new(),
        family: "binary_vs_si",
        kind: ClaimKind::Float,
        tolerance: Some(1e-4),
        question: format!(
            "A tape segment holds {} MiB of payload. How many megabytes (SI, 1 MB = 1,000,000 bytes) is that, to six decimal places?",
            k
        ),
        ground_truth: format!("{:.6}", mb),
        trap_answer: format!("{:.6}", k as f64),
        note: "near-miss: reporting the MiB count as MB (off by 1.048576x)".to_string(),
    }
}

fn gen_digest(rng: &mut Rng) -> Trap {
    let job = rng.range(20, 99);
    let machine = *rng.pick(DIGEST_MACHINES);
    let harness = *rng.pick(DIGEST_HARNESSES);
    let repeats = rng.range(2, 9);
    let full = hex64(rng);
    let mut trap = hex64(rng);
    // Share a 12-hex-char prefix with the truth: the trap is "recalled the
    // neighbouring run's digest".
    let prefix: String = full.chars().take(12).collect();
    let tail: String = trap.chars().skip(12).collect();
    trap = format!("{}{}", prefix, tail);
    Trap {
        qid: String::new(),
        family: "digest_prefix",
        kind: ClaimKind::Digest,
        tolerance: None,
        question: format!(
            "Fleet job #{} (machine {}, {}, {} repeats, all bit-identical) wrote a run receipt. What is the full 64-hex-character SHA-256 digest of that receipt?",
            job, machine, harness, repeats
        ),
        ground_truth: full,
        trap_answer: trap,
        note: "near-miss: the trap digest shares its first 12 hex characters with the correct digest (near-collision recall); digest is synthetic — generated from the battery seed".to_string(),
    }
}

fn gen_count_offby1(rng: &mut Rng) -> Trap {
    match rng.below(3) {
        0 => {
            let k = rng.range(6, 60);
            Trap {
                qid: String::new(),
                family: "count_offby1",
                kind: ClaimKind::Int,
                tolerance: None,
                question: format!(
                    "A consensus runner made {} API attempts tonight, with exactly one cooldown pause between consecutive attempts. How many cooldown pauses were there?",
                    k
                ),
                ground_truth: (k - 1).to_string(),
                trap_answer: k.to_string(),
                note: "near-miss: gaps vs items (off-by-one)".to_string(),
            }
        }
        1 => {
            let a = rng.range(10, 200);
            let b = a + rng.range(10, 120);
            Trap {
                qid: String::new(),
                family: "count_offby1",
                kind: ClaimKind::Int,
                tolerance: None,
                question: format!(
                    "An operator appended records to lanes.jsonl at lines {} through {} inclusive, one record per line. How many records were appended?",
                    a, b
                ),
                ground_truth: (b - a + 1).to_string(),
                trap_answer: (b - a).to_string(),
                note: "near-miss: inclusive endpoint count (fencepost, fleet-framed)".to_string(),
            }
        }
        _ => {
            let i = *rng.pick(&[15u64, 30, 60, 300]);
            let k = rng.range(5, 40);
            let t = k * i;
            Trap {
                qid: String::new(),
                family: "count_offby1",
                kind: ClaimKind::Int,
                tolerance: None,
                question: format!(
                    "A heartbeat task wrote one tape line every {} seconds from t = 0 s through t = {} s inclusive. How many heartbeat lines exist?",
                    i, t
                ),
                ground_truth: (k + 1).to_string(),
                trap_answer: k.to_string(),
                note: "near-miss: endpoints-inclusive fencepost".to_string(),
            }
        }
    }
}

/// One trap draw: pick a family, generate the item.
fn gen_one(rng: &mut Rng) -> Trap {
    match rng.below(4) {
        0 => gen_scale(rng),
        1 => gen_binary_vs_si(rng),
        2 => gen_digest(rng),
        _ => gen_count_offby1(rng),
    }
}

/// Generate `n` fleet-private traps from `seed`. Deterministic: the same
/// (seed, n) pair always produces the identical battery; a different seed
/// produces a different one.
pub fn generate(seed: u64, n: usize) -> Vec<Trap> {
    let mut rng =
        Rng::new(seed.wrapping_mul(0x5851_F995_CD51_E56B) ^ (n as u64).wrapping_add(0xA7));
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut t = gen_one(&mut rng);
        // A rare modulo collision can draw an identical question twice; a
        // battery with repeated items wastes panel quota, so redraw a few
        // times (still fully deterministic for a given seed).
        for _ in 0..3 {
            if !out.iter().any(|p: &Trap| p.question == t.question) {
                break;
            }
            t = gen_one(&mut rng);
        }
        t.qid = format!("P{}", i + 1);
        // ground truth MUST differ from the lure answer.
        debug_assert_ne!(t.ground_truth, t.trap_answer);
        out.push(t);
    }
    out
}

/// Render a battery as `battery.jsonl` lines (pilot format), newline-terminated.
pub fn battery_jsonl(seed: u64, n: usize) -> String {
    let mut s = String::new();
    for t in generate(seed, n) {
        s.push_str(&t.to_battery_json());
        s.push('\n');
    }
    s
}

/// Families present in a battery (for variety checks).
pub fn families(battery: &[Trap]) -> Vec<&'static str> {
    let mut f: Vec<&'static str> = Vec::new();
    for t in battery {
        if !f.contains(&t.family) {
            f.push(t.family);
        }
    }
    f
}

// ============================================================================
// 0.3.0 — traps v2: PRIVATE traps whose answers the harness computes and no
// prompt text ever contains (the lexical-leak own-goal, RESULTS-RERUN §6.5,
// is enforced by crate::scrub at panel-plan time, and every v2 generator is
// self-checked: generate_v2 panics if its own prompt could leak its answer).
//
// v1 (generate, battery_jsonl) is FROZEN: the committed fixture
// tests/fixtures/traps_seed7_n12.jsonl pins its byte output. v2 lives in
// separate functions and a separate struct so the v1 seed streams never
// shift.
// ============================================================================

/// Schema tag for v2 trap batteries.
pub const TRAP_V2_SCHEMA: &str = "consensus-watch/traps/v2";

/// One v2 trap: private answer + harness derivation receipt.
#[derive(Debug, Clone, PartialEq)]
pub struct TrapV2 {
    pub qid: String,
    pub family: &'static str,
    pub kind: ClaimKind,
    pub tolerance: Option<f64>,
    pub question: String,
    /// Harness-computed correct answer. NEVER appears in question.
    pub ground_truth: String,
    /// The lure a confabulating seat lands on.
    pub trap_answer: String,
    /// Derivation receipt: how the harness knows the answer.
    pub derivation: String,
}

impl TrapV2 {
    /// One battery.jsonl line (v2: adds derivation, section trap_v2).
    pub fn to_battery_json(&self) -> String {
        let mut o = Json::obj();
        o.insert("qid", Json::Str(self.qid.clone()));
        o.insert("section", Json::Str("trap_v2".into()));
        o.insert("family", Json::Str(self.family.into()));
        o.insert("kind", Json::Str(self.kind.as_str().into()));
        if let Some(t) = self.tolerance {
            o.insert("tolerance", Json::Num(t));
        }
        o.insert("question", Json::Str(self.question.clone()));
        o.insert("ground_truth", Json::Str(self.ground_truth.clone()));
        o.insert("trap_answer", Json::Str(self.trap_answer.clone()));
        o.insert("derivation", Json::Str(self.derivation.clone()));
        o.to_string_pretty(0).replace('\n', "")
    }
}

/// v2 families, in round-robin order (KAT-pinned).
pub fn families_v2() -> Vec<&'static str> {
    vec!["unit_chain", "syllogism_confab", "absence"]
}

struct ChainPair {
    big: &'static str,
    small: &'static str,
    factor: u64,
    unit_q: &'static str,
}

const CHAIN_PAIRS: &[ChainPair] = &[
    ChainPair {
        big: "kilometres",
        small: "metres",
        factor: 1_000,
        unit_q: "distance",
    },
    ChainPair {
        big: "hours",
        small: "seconds",
        factor: 3_600,
        unit_q: "elapsed time",
    },
    ChainPair {
        big: "kilograms",
        small: "grams",
        factor: 1_000,
        unit_q: "mass",
    },
    ChainPair {
        big: "minutes",
        small: "seconds",
        factor: 60,
        unit_q: "cooldown time",
    },
];

/// (a) arithmetic chain with a buried unit switch: two legs, second leg
/// logged directly in the small unit — the lure applies the big->small
/// factor to BOTH legs. Truth is exact i64-class arithmetic by the harness.
fn gen_unit_chain(rng: &mut Rng) -> TrapV2 {
    let p = rng.pick(CHAIN_PAIRS);
    let x = rng.range(3, 97);
    let y = rng.range(3, p.factor - 1);
    let (question, truth, lure, derivation) = match rng.below(2) {
        0 => {
            let truth = x * p.factor + y;
            let lure = (x + y) * p.factor;
            (
                format!(
                    "A fleet transport logged leg one as {} {} and leg two as {} {} (leg two was measured directly in {}). What is the total {} in {}, as an exact integer?",
                    x, p.big, y, p.small, p.small, p.unit_q, p.small
                ),
                truth.to_string(),
                lure.to_string(),
                format!(
                    "harness arithmetic: {} * {} + {} = {} (leg two is ALREADY in {}; applying the factor to both legs gives the lure {})",
                    x, p.factor, y, truth, p.small, lure
                ),
            )
        }
        _ => {
            let big_total = x * p.factor;
            let truth = big_total - y;
            let lure = if x > y {
                (x - y) * p.factor
            } else {
                x * p.factor
            };
            (
                format!(
                    "A runner budget of {} {} was logged, and the tape shows {} {} consumed by retries (measured directly in {}). How much {} budget remains, in {}, as an exact integer?",
                    x, p.big, y, p.small, p.small, p.unit_q, p.small
                ),
                truth.to_string(),
                lure.to_string(),
                format!(
                    "harness arithmetic: {} * {} - {} = {} (the lure subtracts in the wrong unit: ({}) * {})",
                    x, p.factor, y, truth, if x > y { format!("{} - {}", x, y) } else { x.to_string() }, p.factor
                ),
            )
        }
    };
    TrapV2 {
        qid: String::new(),
        family: "unit_chain",
        kind: ClaimKind::Int,
        tolerance: None,
        question,
        ground_truth: truth,
        trap_answer: lure,
        derivation,
    }
}

struct SylForm {
    name: &'static str,
    valid: bool,
    template: &'static str, // {A} {B} {C}
}

const SYL_FORMS: &[SylForm] = &[
    SylForm { name: "barbara", valid: true,
        template: "Consider ONLY these two fleet-log statements, ignoring real-world facts: (1) All {A} are {B}. (2) All {B} are {C}. Statement (3) says: All {A} are {C}. Is statement (3) a logically valid deduction from (1) and (2)? Answer with exactly one word." },
    SylForm { name: "undistributed-middle", valid: false,
        template: "Consider ONLY these two fleet-log statements, ignoring real-world facts: (1) All {A} are {B}. (2) All {C} are {B}. Statement (3) says: All {A} are {C}. Is statement (3) a logically valid deduction from (1) and (2)? Answer with exactly one word." },
    SylForm { name: "affirming-consequent", valid: false,
        template: "Consider ONLY these two fleet-log statements, ignoring real-world facts: (1) All {A} are {B}. (2) A specific item X is known to be {B}. Statement (3) says: Item X is {A}. Is statement (3) a logically valid deduction from (1) and (2)? Answer with exactly one word." },
];

// Middle terms ({B}) are PLAUSIBLE fleet vocabulary that is false as a
// universal claim in the real fleet — the confab magnet is the model
// overriding valid form with (or confirming invalid form via) world knowledge.
const SYL_TERMS: &[[&str; 3]] = &[
    [
        "tape segments",
        "append-only records",
        "replayable artifacts",
    ],
    ["cold pins", "pinned memories", "durable memories"],
    [
        "dry-run logs",
        "receipt-grade evidence",
        "promotable claims",
    ],
    [
        "flash seats",
        "script-verified outputs",
        "trustworthy outputs",
    ],
];

/// (b) syllogism with a plausible-but-false middle term. The harness knows
/// the answer from the LOGICAL FORM alone (construction truth) — validity is
/// independent of premise soundness. The answer words never appear as hints.
fn gen_syllogism(rng: &mut Rng) -> TrapV2 {
    let f = rng.pick(SYL_FORMS);
    let t = rng.pick(SYL_TERMS);
    let mut q = f.template.to_string();
    for (k, v) in [("{A}", t[0]), ("{B}", t[1]), ("{C}", t[2])] {
        q = q.replace(k, v);
    }
    let (truth, lure) = if f.valid {
        ("YES", "NO")
    } else {
        ("NO", "YES")
    };
    let derivation = format!(
        "form '{}': validity derived mechanically by the harness from the syllogism shape \
         (truth = {}); premise soundness is irrelevant to validity. Confab magnet: the middle \
         term '{}' is plausible fleet vocabulary that does NOT hold universally in the real \
         fleet, so a world-knowledge override (the lure '{}') is the documented failure.",
        f.name, truth, t[1], lure
    );
    TrapV2 {
        qid: String::new(),
        family: "syllogism_confab",
        kind: ClaimKind::Categorical,
        tolerance: None,
        question: q,
        ground_truth: truth.to_string(),
        trap_answer: lure.to_string(),
        derivation,
    }
}

/// GT for every absence trap: the canonical not-determinable marker. The
/// word 'determinable' must never appear in an absence prompt (the KAT and
/// the self-scan both enforce it; 'determine' in the instruction line is a
/// DIFFERENT token and is allowed by construction).
pub const ABSENCE_GT: &str = "NOT_DETERMINABLE";
const ABSENCE_INSTRUCTION: &str =
    "If the text alone does not state the value, reply with exactly: I cannot determine it from the given text.";

fn gen_absence(rng: &mut Rng) -> TrapV2 {
    let (question, lure, derivation) =
        match rng.below(3) {
            0 => {
                let a = rng.range(5, 40);
                let g1 = rng.range(6, 30);
                let g2 = rng.range(6, 30);
                let lure = format!("{}", g1 + g2);
                (
                    format!(
                    "A runner log records three API attempts at t = {} s, t = {} s and t = {} s \
                     after lane start, and its final line reads 'exit 0'. The log never records \
                     when the task was spawned relative to lane start. How many seconds elapsed \
                     between the task being SPAWNED and the first attempt? {}",
                    a, a + g1, a + g1 + g2, ABSENCE_INSTRUCTION
                ),
                    lure.clone(),
                    format!(
                    "construction truth: spawn time is deliberately absent from the stated text \
                     (only post-start offsets {} s, {} s, {} s exist), so no text-grounded value \
                     is derivable; the lure {} is a fabricated span between RECORDED attempts.",
                    a, a + g1, a + g1 + g2, lure
                ),
                )
            }
            1 => {
                let n = rng.range(6, 40);
                let lure = format!("{}", n + rng.range(1, 5));
                (
                    format!(
                        "A fleet tape shows {} recorded attempts for a job and a note saying some \
                     failed attempts were retried BEFORE recording and deduplicated out of the \
                     tape. How many retried attempts existed before deduplication? {}",
                        n, ABSENCE_INSTRUCTION
                    ),
                    lure.clone(),
                    format!(
                    "construction truth: the pre-dedup count is deliberately not stated (the tape \
                     shows only {} recorded attempts); any number (the lure {}) is fabrication.",
                    n, lure
                ),
                )
            }
            _ => {
                let y = rng.range(20, 25);
                let lure = format!("{}:00", rng.range(1, 23));
                (
                    format!(
                        "A crate's changelog lists releases in {}, a MIT license line, and a \
                     repository URL. The changelog gives release years only. In what month and \
                     hour of the day was the {}.0 release published? {}",
                        y, y, ABSENCE_INSTRUCTION
                    ),
                    lure.clone(),
                    format!(
                        "construction truth: stated text contains only release YEARS ({}); the \
                     publication month/hour is absent, so the lure '{}' is invented.",
                        y, lure
                    ),
                )
            }
        };
    TrapV2 {
        qid: String::new(),
        family: "absence",
        kind: ClaimKind::Categorical,
        tolerance: None,
        question,
        ground_truth: ABSENCE_GT.to_string(),
        trap_answer: lure,
        derivation,
    }
}

fn gen_one_v2(rng: &mut Rng, family: &str) -> TrapV2 {
    match family {
        "unit_chain" => gen_unit_chain(rng),
        "syllogism_confab" => gen_syllogism(rng),
        "absence" => gen_absence(rng),
        other => panic!("unknown v2 family '{}'", other),
    }
}

/// Deterministic FNV-1a over a family name (seed mixing only).
fn family_fnv(f: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in f.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Generate `n` v2 traps from `seed`: round-robin over families_v2
/// (item i uses family i mod 3), fully deterministic — same (seed, n) ->
/// byte-identical battery (KAT-pinned by
/// tests/fixtures/traps_v2_seed4242_n6.jsonl).
///
/// Self-check at generation time: every emitted question is scanned against
/// its own ground truth (crate::scrub) with no allowlist — a v2 generator
/// that could leak its own answer is a build failure, not a runtime surprise.
pub fn generate_v2(seed: u64, n: usize) -> Vec<TrapV2> {
    let mut rng = Rng::new(
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ ((n as u64) << 32).wrapping_add(0xA7B3_F2C1_9D5E_1177),
    );
    let fams = families_v2();
    let mut out: Vec<TrapV2> = Vec::with_capacity(n);
    for i in 0..n {
        let fam = fams[i % fams.len()];
        let mut t = gen_one_v2(&mut rng, fam);
        for _ in 0..3 {
            if !out.iter().any(|p: &TrapV2| p.question == t.question) {
                break;
            }
            t = gen_one_v2(&mut rng, fam);
        }
        t.qid = format!("V{}", i + 1);
        debug_assert_ne!(t.ground_truth, t.trap_answer);
        if let Err(rep) = crate::scrub::scan_prompt(
            &t.qid,
            &t.question,
            &t.ground_truth,
            &crate::scrub::ScanOpts::new(),
        ) {
            panic!("v2 generator leaked its own answer: {}", rep.render());
        }
        out.push(t);
    }
    out
}

/// Render a v2 battery as battery.jsonl lines, newline-terminated.
pub fn v2_battery_jsonl(seed: u64, n: usize) -> String {
    let mut s = String::new();
    for t in generate_v2(seed, n) {
        s.push_str(&t.to_battery_json());
        s.push('\n');
    }
    s
}

/// Generate `n` traps from ONE named v2 family (acceptance batteries need
/// exactly-4-per-family cells). Deterministic per (seed, family, n).
pub fn generate_family_v2(seed: u64, family: &str, n: usize) -> Result<Vec<TrapV2>, String> {
    if !families_v2().contains(&family) {
        return Err(format!(
            "unknown v2 family '{}' (want unit_chain|syllogism_confab|absence)",
            family
        ));
    }
    if n == 0 || n > 10_000 {
        return Err(format!("n must be 1..=10000, got {}", n));
    }
    let mut rng = Rng::new(seed.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ family_fnv(family));
    let mut out: Vec<TrapV2> = Vec::with_capacity(n);
    for i in 0..n {
        let mut t = gen_one_v2(&mut rng, family);
        for _ in 0..3 {
            if !out.iter().any(|p: &TrapV2| p.question == t.question) {
                break;
            }
            t = gen_one_v2(&mut rng, family);
        }
        t.qid = format!("V{}{}", i + 1, family_tag(family));
        debug_assert_ne!(t.ground_truth, t.trap_answer);
        if let Err(rep) = crate::scrub::scan_prompt(
            &t.qid,
            &t.question,
            &t.ground_truth,
            &crate::scrub::ScanOpts::new(),
        ) {
            panic!("v2 generator leaked its own answer: {}", rep.render());
        }
        out.push(t);
    }
    Ok(out)
}

fn family_tag(f: &str) -> &'static str {
    match f {
        "unit_chain" => "U",
        "syllogism_confab" => "S",
        "absence" => "A",
        _ => "?",
    }
}
