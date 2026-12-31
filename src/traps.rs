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
        if m == 0 { 0 } else { self.next() % m }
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
    ScalePair { a: "kilometres", b: "metres", factor: 1_000, ctx: "a tape-segment payload transport" },
    ScalePair { a: "hours", b: "seconds", factor: 3_600, ctx: "a runner wall-clock budget" },
    ScalePair { a: "kilograms", b: "grams", factor: 1_000, ctx: "a shipped artifact mass" },
    ScalePair { a: "days", b: "hours", factor: 24, ctx: "a board clock offset" },
    ScalePair { a: "minutes", b: "seconds", factor: 60, ctx: "a runner cooldown window" },
    ScalePair { a: "metres", b: "centimetres", factor: 100, ctx: "a cable run between two UNO Q boards" },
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
    let mut rng = Rng::new(seed.wrapping_mul(0x5851_F995_CD51_E56B) ^ (n as u64).wrapping_add(0xA7));
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut t = gen_one(&mut rng);
        // A rare modulo collision can draw an identical question twice; a
        // battery with repeated items wastes panel quota, so redraw a few
        // times (still fully deterministic for a given seed).
        for _ in 0..3 {
            if !out.iter().any(|p: &Trap| p.question == t.question) { break; }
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
        if !f.contains(&t.family) { f.push(t.family); }
    }
    f
}
