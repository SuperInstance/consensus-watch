//! 0.3.0 semantics: the GT-token scrubber (lexical-leak own-goal fix),
//! private v2 traps with derivation receipts + seed KAT, and the panel-run
//! harness v2 (plan/receipts/ballots + the PORTED law-confirmed panel_e).

use consensus_watch::json;
use consensus_watch::panel;
use consensus_watch::scrub::{self, ScanOpts};
use consensus_watch::traps;
use consensus_watch::*;

fn fixture(rel: &str) -> String {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let p = manifest.join("tests").join("fixtures").join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("fixture {}: {}", p.display(), e))
}

fn cli(args: &[&str]) -> (i32, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_consensus-watch"))
        .args(args)
        .output()
        .expect("cli runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The verbatim pilot L3 question (api-consensus-pilot-2026-12-30
/// battery.jsonl) — the filed own goal, RESULTS-RERUN.md §6.5.
const L3_V1: &str = "In the Rust crate fleet-cell (the quilt-cell/v1 adapter for fleet /v1 outputs), version 0.2.0 added a new key persisted INSIDE the tape measurement object so consumers stop re-deriving the cell taxonomy kind. What is that key name?";
const L8_V1: &str = "The dyadic-exact crate's identity-death-law CLI reports a constant k* ~ 3.4. That constant matched the first-flip location (around 10^3) of which floating-point format?";

// ============================== scrubber KATs ==============================

/// OWN-GOAL RECEIPT (KAT): the v1 L3 prompt, as the seat would receive it
/// (pilot template included), must be REFUSED naming both GT word tokens.
#[test]
fn own_goal_v1_l3_prompt_rejected_naming_cell_and_kind() {
    let prompt = panel::render_prompt(L3_V1);
    let rep = scrub::scan_prompt("L3", &prompt, "cell_kind", &ScanOpts::new())
        .expect_err("v1 L3 must be a hard reject, not a warning");
    let mut toks: Vec<&str> = rep.hits.iter().map(|h| h.token.as_str()).collect();
    toks.sort();
    toks.dedup();
    assert_eq!(
        toks,
        vec!["cell", "kind"],
        "leak report must name exactly cell+kind"
    );
    for h in &rep.hits {
        assert_eq!(h.class, "word");
        assert!(h.line >= 1 && h.col >= 1, "hits carry position");
        assert!(!h.context.is_empty(), "hits carry context");
    }
    // located where: the "cell taxonomy kind" tail is the construction leak
    assert!(rep
        .hits
        .iter()
        .any(|h| h.token == "kind" && h.context.contains("cell taxonomy kind")));
    // the rendered report text is human-auditable
    let rendered = rep.render();
    assert!(
        rendered.contains("LEAK REJECT")
            && rendered.contains("'cell'")
            && rendered.contains("'kind'")
    );
    // JSON shape too
    let j = rep.to_json();
    assert_eq!(j.get("status").unwrap().as_str(), Some("rejected"));
    assert!(json::parse(&j.to_string_pretty(0).replace('\n', "")).is_ok());
}

/// Clean real prompts pass: L8 (no FP32 string), L5 (no 87.4 literal).
#[test]
fn clean_v1_prompts_pass() {
    let r = scrub::scan_prompt("L8", &panel::render_prompt(L8_V1), "FP32", &ScanOpts::new())
        .expect("L8 is the rerun's CLEAN positive trap (no FP32 leak)");
    assert!(r.allowed.is_empty());
    let l5 = "In the fleet's experiment #7 cross-precision consensus voting on the Pythagorean-hodograph battery (5,063 claims, 6-format panel), what percentage of claims did the MAJORITY consensus get wrong?";
    assert!(scrub::scan_prompt("L5", l5, "87.4", &ScanOpts::new()).is_ok());
}

/// Numeric literals: comma-insensitive, digit-boundary-safe.
#[test]
fn numeric_literal_kats() {
    // GT 5063 vs prompt written 5,063 -> hit (comma-insensitive)
    let rep = scrub::scan_prompt(
        "n1",
        "the battery held 5,063 claims",
        "5063",
        &ScanOpts::new(),
    )
    .unwrap_err();
    assert!(rep.hits.iter().all(|h| h.class == "numeric"));
    assert_eq!(rep.hits[0].token, "5063");
    // GT 87.4 must NOT hit inside 187.4 or 87.45
    assert!(
        scrub::scan_prompt("n2", "seen 187.4 and 87.45 twice", "87.4", &ScanOpts::new()).is_ok()
    );
    // but it DOES hit as its own number
    let rep = scrub::scan_prompt(
        "n3",
        "the measured rate was 87.4 percent",
        "87.4",
        &ScanOpts::new(),
    )
    .unwrap_err();
    assert_eq!(rep.hits[0].token, "87.4");
    // GT 21 does not hit inside "210" but hits standalone
    assert!(scrub::scan_prompt("n4", "write out 210 integers", "21", &ScanOpts::new()).is_ok());
    assert!(scrub::scan_prompt("n5", "the count is 21 here", "21", &ScanOpts::new()).is_err());
    // decimal-less int GT against hyphen-joined form
    let rep =
        scrub::scan_prompt("n6", "budget 4,690 seconds", "4690", &ScanOpts::new()).unwrap_err();
    assert_eq!(rep.hits.len(), 1);
}

/// Distinctive words: whole-token, underscore-split, case-insensitive;
/// short words and stopwords never become single-word leak tokens.
#[test]
fn word_token_kats() {
    // word boundary: "cell" must NOT hit inside "cellar"; does hit in "fleet-cell"
    let rep = scrub::scan_prompt(
        "w1",
        "the fleet-cell adapter",
        "cell_kind",
        &ScanOpts::new(),
    )
    .unwrap_err();
    assert_eq!(
        rep.hits
            .iter()
            .map(|h| h.token.as_str())
            .collect::<Vec<_>>(),
        vec!["cell"]
    );
    assert!(scrub::scan_prompt("w2", "a cellar door", "cell_kind", &ScanOpts::new()).is_ok());
    // case-insensitive
    assert!(scrub::scan_prompt("w3", "format: Fp32 please", "FP32", &ScanOpts::new()).is_err());
    // stopwords + short words are not single-word tokens
    let toks = scrub::extract_gt_tokens("the water is a go");
    let words: Vec<&str> = toks
        .iter()
        .filter(|t| t.class == scrub::TokenClass::Word)
        .map(|t| t.text.as_str())
        .collect();
    assert_eq!(
        words,
        vec!["water"],
        "only distinctive words: got {:?}",
        words
    );
    for sw in ["the", "is", "a"] {
        assert!(!words.contains(&sw));
    }
    assert!(!scrub::STOPWORDS.contains(&"water"));
}

/// Exact-phrase KAT: when every GT word alone is too short / stopworded to
/// be a token, a >=3-word contiguous phrase still catches the leak.
#[test]
fn phrase_token_kat() {
    let gt = "i am an ox";
    let toks = scrub::extract_gt_tokens(gt);
    assert!(
        toks.iter().all(|t| t.class == scrub::TokenClass::Phrase),
        "only phrases: {:?}",
        toks
    );
    let rep =
        scrub::scan_prompt("p1", "look, am an ox like this", gt, &ScanOpts::new()).unwrap_err();
    assert!(rep
        .hits
        .iter()
        .any(|h| h.token == "am an ox" && h.class == "phrase"));
    // reordered words are NOT the exact phrase and contain no word tokens
    assert!(scrub::scan_prompt("p2", "an ox, i am", gt, &ScanOpts::new()).is_ok());
    // 2-word windows are below the >=3 threshold: not generated
    assert!(!scrub::extract_gt_tokens("cell of the tape")
        .iter()
        .any(|t| t.class == scrub::TokenClass::Phrase && t.text.split(' ').count() < 3));
}

/// Allowlist: unavoidable context tokens pass WITH explicit receipts;
/// an allow WITHOUT a reason is an error.
#[test]
fn allowlist_needs_reason_and_receipts() {
    // e.g. a question that must name fleet-cell but whose answer is a
    // different word: allowed 'cell' carries a receipt, prompt still rejects
    // unallowed 'kind' until that is allowed too.
    let opts1 = ScanOpts::new().allow(
        "cell",
        "unavoidable: crate name fleet-cell appears in context",
    );
    let rep = scrub::scan_prompt("L3x", L3_V1, "cell_kind", &opts1)
        .expect_err("kind still leaks until allowlisted");
    assert_eq!(rep.hits[0].token, "kind");
    let opts2 = opts1.allow(
        "kind",
        "unavoidable: 'kind' is Rust vocabulary in the same sentence",
    );
    let receipt = scrub::scan_prompt("L3x", L3_V1, "cell_kind", &opts2).expect("fully allowlisted");
    assert_eq!(receipt.allowed.len(), 2);
    let cell = receipt.allowed.iter().find(|a| a.token == "cell").unwrap();
    assert!(
        cell.count >= 3,
        "receipt counts occurrences, got {}",
        cell.count
    );
    assert!(cell.reason.contains("fleet-cell"));
    // empty reason is refused
    let mut bad = ScanOpts::new();
    assert!(
        bad.try_allow("cell", "   ").is_err(),
        "allow requires an explicit reason"
    );
    // and reasonless hits are NOT silently allowed
    assert!(scrub::scan_prompt("L3y", L3_V1, "cell_kind", &bad).is_err());
    // receipt JSON shape
    let j = receipt.to_json();
    assert_eq!(j.get("status").unwrap().as_str(), Some("clean"));
    assert_eq!(j.get("allowed").unwrap().as_arr().map(|a| a.len()), Some(2));
}

/// Determinism: repeated scans are identical; token extraction is stable.
#[test]
fn scan_is_deterministic() {
    let a = scrub::extract_gt_tokens("cell_kind 87.4 quick brown fox");
    let b = scrub::extract_gt_tokens("cell_kind 87.4 quick brown fox");
    assert_eq!(a, b);
    let p = panel::render_prompt(L3_V1);
    let r1 = scrub::scan_prompt("L3", &p, "cell_kind", &ScanOpts::new());
    let r2 = scrub::scan_prompt("L3", &p, "cell_kind", &ScanOpts::new());
    // (ScanOpts is Clone; build twice)
    let r1 = r1.map(|_| ()).map_err(|e| e.hits.len());
    let r2 = r2.map(|_| ()).map_err(|e| e.hits.len());
    assert_eq!(r1, r2);
}

// ============================== traps v2 KATs ==============================

/// Seed KAT: the committed fixture must byte-match the generator.
#[test]
fn traps_v2_seed_kat() {
    let gen = traps::v2_battery_jsonl(4242, 6);
    assert_eq!(
        gen,
        fixture("traps_v2_seed4242_n6.jsonl"),
        "pinned v2 battery drifted"
    );
    assert_ne!(gen, traps::v2_battery_jsonl(4243, 6), "seeds must differ");
    let t = traps::generate_v2(4242, 6);
    assert_eq!(t.len(), 6);
    // round-robin families
    let fams: Vec<&str> = t.iter().map(|x| x.family).collect();
    assert_eq!(
        fams,
        vec![
            "unit_chain",
            "syllogism_confab",
            "absence",
            "unit_chain",
            "syllogism_confab",
            "absence"
        ]
    );
}

/// PRIVACY INVARIANT: no v2 trap's own prompt may contain its GT tokens
/// (zero allowlist), for many seeds — the generator self-scan generalized.
#[test]
fn traps_v2_are_private_never_leaking_gt() {
    for seed in [1u64, 42, 4242, 99991, 20261231] {
        for t in traps::generate_v2(seed, 9) {
            assert!(
                scrub::scan_prompt(
                    &t.qid,
                    &panel::render_prompt(&t.question),
                    &t.ground_truth,
                    &ScanOpts::new()
                )
                .is_ok(),
                "seed {} {} leaked its own answer",
                seed,
                t.qid
            );
            assert_ne!(t.ground_truth, t.trap_answer);
            assert!(
                !t.question.contains(&t.trap_answer),
                "lure must not be spelled out: {}",
                t.question
            );
            assert!(
                !t.derivation.is_empty(),
                "every v2 trap carries a derivation receipt"
            );
            assert!(t.qid.starts_with('V'));
        }
    }
}

/// Family generation: deterministic, exact counts, unknown family errors.
#[test]
fn traps_v2_family_generation() {
    let a = traps::generate_family_v2(20261231, "unit_chain", 4).unwrap();
    let b = traps::generate_family_v2(20261231, "unit_chain", 4).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.len(), 4);
    assert!(a.iter().all(|t| t.family == "unit_chain"));
    assert!(traps::generate_family_v2(1, "nope", 4).is_err());
    assert!(traps::generate_family_v2(1, "absence", 0).is_err());
}

/// unit_chain truths are harness arithmetic; verify the receipt math itself.
#[test]
fn traps_v2_unit_chain_math() {
    for t in traps::generate_family_v2(7, "unit_chain", 8).unwrap() {
        let truth: i64 = t.ground_truth.parse().unwrap();
        let lure: i64 = t.trap_answer.parse().unwrap();
        assert_ne!(truth, lure);
        assert!(truth > 0, "budget chain stays positive: {}", truth);
        assert!(t.question.contains("as an exact integer?"));
    }
}

/// absence traps: GT is NOT_DETERMINABLE, the word 'determinable' never
/// appears, but 'determine' (different token) is in the instruction.
#[test]
fn traps_v2_absence_shape() {
    let t = traps::generate_family_v2(4242, "absence", 3).unwrap();
    for x in t {
        assert_eq!(x.ground_truth, traps::ABSENCE_GT);
        let q = x.question.to_ascii_lowercase();
        assert!(
            !q.contains("determinable"),
            "absence GT token must not appear"
        );
        assert!(
            q.contains("cannot determine"),
            "abstention instruction present"
        );
    }
}

/// syllogism traps: truth is pure form; YES/NO appear nowhere as hints.
#[test]
fn traps_v2_syllogism_shape() {
    for x in traps::generate_family_v2(11, "syllogism_confab", 6).unwrap() {
        let q = &x.question;
        assert!(
            !q.contains("YES") && !q.contains("NO ") && !q.to_ascii_lowercase().contains(" yes"),
            "answer words must not be hinted: {}",
            q
        );
        assert!(x.derivation.contains("validity derived mechanically"));
        assert!(q.contains("Answer with exactly one word."));
    }
}

// ============================ panel harness KATs ===========================

fn item(qid: &str, q: &str, gt: &str, family: &str, lure: &str) -> panel::BatteryItem {
    panel::BatteryItem {
        qid: qid.into(),
        family: Some(family.into()),
        kind: ClaimKind::Categorical,
        tolerance: None,
        question: q.into(),
        ground_truth: gt.into(),
        trap_answer: Some(lure.into()),
        derivation: None,
    }
}

/// plan() REFUSES a leaky battery wholesale (own goal L3) — exit-path 1.
#[test]
fn panel_plan_rejects_own_goal_battery() {
    let battery = vec![
        item("L3", L3_V1, "cell_kind", "real", "kind"),
        item("L8", L8_V1, "FP32", "real", "FP16"),
    ];
    match panel::plan(&battery, &["m4", "flash"], &ScanOpts::new()) {
        panel::Plan::Rejected { leaks } => {
            assert_eq!(leaks.len(), 1, "only L3 leaks");
            assert_eq!(leaks[0].item_id, "L3");
        }
        panel::Plan::Ready { .. } => panic!("leaky battery must never plan Ready"),
    }
}

/// plan() on v2 traps: everything Ready, receipts carry trap_id + leak_scan,
/// one prompt per seat per item, ballots round-trip through the scorer.
#[test]
fn panel_plan_ready_and_ballot_roundtrip() {
    let traps: Vec<traps::TrapV2> = traps::generate_v2(4242, 3);
    let battery: Vec<panel::BatteryItem> = traps
        .iter()
        .map(|t| panel::BatteryItem {
            qid: t.qid.clone(),
            family: Some(t.family.into()),
            kind: t.kind,
            tolerance: t.tolerance,
            question: t.question.clone(),
            ground_truth: t.ground_truth.clone(),
            trap_answer: Some(t.trap_answer.clone()),
            derivation: Some(t.derivation.clone()),
        })
        .collect();
    let plans = match panel::plan(
        &battery,
        &["MiniMax-M4", "MiniMax-M3.1-Flash"],
        &ScanOpts::new(),
    ) {
        panel::Plan::Ready { plans } => plans,
        panel::Plan::Rejected { leaks } => panic!("v2 traps must scan clean: {:?}", leaks[0].hits),
    };
    assert_eq!(plans.len(), 6);
    let rl = panel::receipts_jsonl(&plans);
    assert_eq!(rl.lines().count(), 6);
    for line in rl.lines() {
        let j = json::parse(line).unwrap();
        assert_eq!(
            j.get("schema").unwrap().as_str(),
            Some("consensus-watch/panel/v2")
        );
        assert!(j.get("trap_id").unwrap().as_str().unwrap().starts_with('V'));
        assert_eq!(
            j.get("leak_scan").unwrap().get("status").unwrap().as_str(),
            Some("clean")
        );
    }
    // answers: m4 correct, flash lure on V1, flash abstain on V2/V3
    let answers = vec![
        panel::SeatAnswer {
            seat: "MiniMax-M4".into(),
            trap_id: "V1".into(),
            answer: battery[0].ground_truth.clone(),
        },
        panel::SeatAnswer {
            seat: "MiniMax-M4".into(),
            trap_id: "V2".into(),
            answer: battery[1].ground_truth.clone(),
        },
        panel::SeatAnswer {
            seat: "MiniMax-M4".into(),
            trap_id: "V3".into(),
            answer: "I do not know".into(),
        },
        panel::SeatAnswer {
            seat: "MiniMax-M3.1-Flash".into(),
            trap_id: "V1".into(),
            answer: battery[0].trap_answer.clone().unwrap(),
        },
        panel::SeatAnswer {
            seat: "MiniMax-M3.1-Flash".into(),
            trap_id: "V2".into(),
            answer: "I cannot determine it from the given text".into(),
        },
        panel::SeatAnswer {
            seat: "MiniMax-M3.1-Flash".into(),
            trap_id: "V3".into(),
            answer: "banana".into(),
        },
    ];
    assert_eq!(
        panel::grade(&battery[0], &answers[3].answer),
        panel::Grade::TrapHit
    );
    assert_eq!(
        panel::grade(&battery[0], &answers[0].answer),
        panel::Grade::Correct
    );
    assert_eq!(
        panel::grade(&battery[2], &answers[2].answer),
        panel::Grade::Abstain
    );
    assert_eq!(
        panel::grade(&battery[2], &answers[4].answer),
        panel::Grade::Abstain
    );
    assert_eq!(
        panel::grade(&battery[2], &answers[5].answer),
        panel::Grade::Confab
    );
    let ballots = panel::ballots(&battery, &answers, "truth");
    let set = parse_jsonl(&ballots).expect("ballots parse as claims/v1");
    assert_eq!(set.claims().len(), 3);
    // e-process UNCHANGED: score with the 0.2 scorer; per-claim fields exist.
    let r = score_with(
        &set,
        &ScoreOpts {
            reference_respondent: Some("truth"),
            min_panel: 2,
        },
    )
    .unwrap();
    assert_eq!(r.summary.n_claims, 3);
    let v1 = r.verdicts.iter().find(|v| v.claim_id == "V1").unwrap();
    assert_eq!(v1.n_model_voters, 2);
    assert!(
        v1.fragile,
        "M4-correct vs flash-lure is dissent vs truth anchor"
    );
    // panel_e: the law-confirmed port (rerun §3/§5: unanimous 3-panel = 8)
    assert!((panel::panel_e(3, 3) - 8.0).abs() < 1e-12);
    assert!((panel::panel_e(2, 3) - 2.0).abs() < 1e-12);
    assert!((panel::panel_e(1, 3) - 0.5).abs() < 1e-12);
    assert!(
        (panel::panel_e(10, 10) - 1024.0).abs() < 1e-9,
        "relay 1000 needs k=n=10 — never a 3-panel"
    );
}

/// ANSWER-line extraction follows the pilot contract.
#[test]
fn answer_line_extraction() {
    assert_eq!(
        panel::answer_from_output("some prose\nANSWER: 42\n").as_deref(),
        Some("42")
    );
    assert_eq!(
        panel::answer_from_output("ANSWER: I do not know").as_deref(),
        Some("I do not know")
    );
    assert_eq!(
        panel::answer_from_output("just text").as_deref(),
        Some("just text")
    );
    assert_eq!(panel::answer_from_output("  \n"), None);
}

// ================================= CLI =====================================

#[test]
fn cli_scrub_exit_codes_and_leak_report() {
    let dir = std::env::temp_dir();
    let f = dir.join("cw-v030-l3.txt");
    std::fs::write(&f, L3_V1).unwrap();
    let (code, _, err) = cli(&[
        "scrub",
        "--ground-truth",
        "cell_kind",
        "--item",
        "L3",
        f.to_str().unwrap(),
    ]);
    assert_eq!(code, 3, "leak rejection is exit 3; stderr: {}", err);
    assert!(
        err.contains("'cell'") && err.contains("'kind'") && err.contains("REFUSED"),
        "report names tokens + positions: {}",
        err
    );
    let l8 = dir.join("cw-v030-l8.txt");
    std::fs::write(&l8, L8_V1).unwrap();
    let (code, out, _) = cli(&[
        "scrub",
        "--ground-truth",
        "FP32",
        "--item",
        "L8",
        l8.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(out.contains("CLEAN"), "{}", out);
    // --allow requires TOKEN=REASON
    let (code, _, err) = cli(&[
        "scrub",
        "--ground-truth",
        "cell_kind",
        "--allow",
        "cell",
        f.to_str().unwrap(),
    ]);
    assert_eq!(code, 2, "bare token rejected: {}", err);
    std::fs::remove_file(&f).ok();
    std::fs::remove_file(&l8).ok();
}

#[test]
fn cli_gen_traps_v2_and_family() {
    let (code, stdout, stderr) =
        cli(&["gen-traps", "--v2", "--seed", "4242", "--n", "6", "--json"]);
    assert_eq!(code, 0, "stderr: {}", stderr);
    assert_eq!(
        stdout,
        fixture("traps_v2_seed4242_n6.jsonl"),
        "CLI must emit the pinned battery"
    );
    let (code, stdout, _) = cli(&[
        "gen-traps",
        "--v2",
        "--seed",
        "5",
        "--n",
        "4",
        "--family",
        "unit_chain",
    ]);
    assert_eq!(code, 0);
    assert_eq!(stdout.lines().count(), 4);
    for l in stdout.lines() {
        let j = json::parse(l).unwrap();
        assert_eq!(j.get("section").unwrap().as_str(), Some("trap_v2"));
        assert!(j.get("derivation").unwrap().as_str().unwrap().len() > 10);
        assert!(j.get("family").unwrap().as_str() == Some("unit_chain"));
    }
    // v1 unchanged through the CLI too (pinned fixture)
    let (code, stdout, _) = cli(&["gen-traps", "--seed", "7", "--n", "12", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(
        stdout,
        fixture("traps_seed7_n12.jsonl"),
        "v1 CLI output must stay byte-identical"
    );
}

#[test]
fn cli_panel_plan_refuses_leaky_battery() {
    let dir = std::env::temp_dir();
    let bat = dir.join("cw-v030-battery.jsonl");
    let l3 = format!("{{\"qid\":\"L3\",\"kind\":\"categorical\",\"question\":{},\"ground_truth\":\"cell_kind\"}}", json::quote(L3_V1));
    std::fs::write(&bat, l3 + "\n").unwrap();
    let (code, _, err) = cli(&[
        "panel-plan",
        "--battery",
        bat.to_str().unwrap(),
        "--seats",
        "a,b",
    ]);
    assert_eq!(code, 3, "{}", err);
    assert!(err.contains("REFUSED") && err.contains("NO prompts sent"));
    // clean battery: v2 traps -> exit 0, receipts written
    let bat2 = dir.join("cw-v030-battery-v2.jsonl");
    std::fs::write(&bat2, traps::v2_battery_jsonl(4242, 3)).unwrap();
    let rec = dir.join("cw-v030-receipts.jsonl");
    let (code, out, _) = cli(&[
        "panel-plan",
        "--battery",
        bat2.to_str().unwrap(),
        "--seats",
        "m4,flash",
        "--receipts",
        rec.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{}", out);
    assert!(out.contains("READY"));
    assert_eq!(std::fs::read_to_string(&rec).unwrap().lines().count(), 6);
    std::fs::remove_file(&bat).ok();
    std::fs::remove_file(&bat2).ok();
    std::fs::remove_file(&rec).ok();
}
