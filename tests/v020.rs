//! 0.2.0 semantics: INSUFFICIENT_PANEL (incl. the real API-consensus-pilot
//! acceptance fixture), min-panel configurability, the abstention_unanimous
//! field, and the fleet-private trap generator.
//
// 0.3.0 note: no test logic in this file changed. The allow attribute below
// exists solely because clippy 0.1.100 (rust 1.100) flags lints that did not
// exist when 0.2.0 shipped its green clippy gate. Assertions, fixtures and
// expectations are byte-identical to the 0.2.0 release.
#![allow(clippy::single_element_loop, clippy::bool_assert_comparison)]

use std::process::Command;

use consensus_watch::json;
use consensus_watch::traps;
use consensus_watch::*;

fn fixture(rel: &str) -> String {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let p = manifest.join("tests").join("fixtures").join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("fixture {}: {}", p.display(), e))
}

fn ballot(claim: &str, resp: &str, kind: ClaimKind, val: &str) -> Ballot {
    Ballot {
        claim_id: claim.into(),
        respondent: resp.into(),
        kind,
        value: val.into(),
        tolerance: DEFAULT_TOLERANCE,
    }
}

fn f64_eq(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

/// The recorded 0.1.0 pilot scoring run (reference-col truth), keyed by claim.
fn recorded() -> json::Json {
    json::parse(&fixture("pilot-2026-12-30/cw_report_010_recorded.json"))
        .expect("recorded cw_report parses")
}

fn expect_fields(v: &ClaimVerdict, c: &json::Json, id: &str) {
    assert_eq!(
        v.consensus,
        c.get("consensus").unwrap().as_str().unwrap(),
        "{}: consensus",
        id
    );
    assert_eq!(
        v.n_voters,
        c.get("n_voters").unwrap().as_i64().unwrap() as usize,
        "{}: n_voters",
        id
    );
    assert_eq!(
        v.n_dissent,
        c.get("n_dissent").unwrap().as_i64().unwrap() as usize,
        "{}: n_dissent",
        id
    );
    assert_eq!(
        v.tie,
        matches!(c.get("tie"), Some(json::Json::Bool(true))),
        "{}: tie",
        id
    );
    assert!(
        f64_eq(
            v.fragility_score,
            c.get("fragility_score").unwrap().as_f64().unwrap()
        ),
        "{}: fragility_score",
        id
    );
    let rec_div = match c.get("majority_divergence") {
        Some(json::Json::Bool(b)) => Some(*b),
        _ => None,
    };
    assert_eq!(
        v.majority_divergence, rec_div,
        "{}: majority_divergence",
        id
    );
    let rec_fragile = matches!(c.get("fragile"), Some(json::Json::Bool(true)));
    assert_eq!(v.fragile, rec_fragile, "{}: fragile flag", id);
}

fn by_id<'a>(r: &'a Report, id: &str) -> &'a ClaimVerdict {
    r.verdicts.iter().find(|v| v.claim_id == id).unwrap()
}

// ---------- ACCEPTANCE: the real pilot ballots, min-panel 1 ----------
//
// Scope contract: the pilot's ballots.jsonl re-scored must show H3/H4 ->
// INSUFFICIENT_PANEL (claims with NO model respondent where the truth-anchor
// column voted scored "STABLE n=1" in 0.1.0) and everything else unchanged,
// field for field, against the recorded 0.1.0 cw_report.json.
#[test]
fn pilot_acceptance_h3_h4_only_change_at_min_panel_1() {
    let set = parse_jsonl(&fixture("pilot-2026-12-30/ballots.jsonl")).unwrap();
    let opts = ScoreOpts {
        reference_respondent: Some("truth"),
        min_panel: 1,
    };
    let r = score_with(&set, &opts).unwrap();
    let rec = recorded();
    let claims = rec.get("claims").unwrap();
    let json::Json::Arr(rec_claims) = claims else {
        panic!("recorded claims must be an array")
    };
    assert_eq!(rec_claims.len(), 22);
    for c in rec_claims {
        let id = c.get("claim_id").unwrap().as_str().unwrap();
        let v = by_id(&r, id);
        assert_eq!(
            v.n_model_voters == 0,
            matches!(v.verdict, Verdict::InsufficientPanel),
            "{}: panel/verdict coupling",
            id
        );
        if id == "H3" || id == "H4" {
            // the instrument bug: truth-only ballot must NOT read as stable consensus
            assert_eq!(v.verdict, Verdict::InsufficientPanel, "{}: H-panel fix", id);
            assert_eq!(v.n_model_voters, 0, "{}: empty model panel", id);
            // correctness grading still runs on reference votes
            assert_eq!(v.majority_divergence, Some(false), "{}: truth vs truth", id);
            assert_eq!(v.n_voters, 1);
            assert!(!v.fragile);
        } else {
            // everything else unchanged from the recorded 0.1.0 run
            assert_eq!(
                v.verdict.as_str(),
                c.get("verdict").unwrap().as_str().unwrap(),
                "{}: verdict",
                id
            );
            expect_fields(v, c, id);
        }
    }
    // summary deltas: exactly the two H-claims moved out of STABLE
    let s = &r.summary;
    assert_eq!(s.n_claims, 22);
    assert_eq!(s.n_stable, 12, "14 recorded STABLE minus H3/H4");
    assert_eq!(s.n_split, 6);
    assert_eq!(s.n_insufficient_panel, 2);
    assert_eq!(s.majority_divergence_n, Some(2));
    assert_eq!(s.majority_divergence_rate, Some(0.125));
    assert!(f64_eq(s.set_fragility, 8.0 / 22.0));
    // L1/L2 unanimous-abstention rows: FRAGILE + divergence kept, NEW marker
    assert_eq!(by_id(&r, "L1").verdict, Verdict::Fragile);
    assert!(by_id(&r, "L1").abstention_unanimous);
    assert_eq!(by_id(&r, "L1").majority_divergence, Some(true));
    assert_eq!(by_id(&r, "L1").n_model_voters, 3);
    assert!(by_id(&r, "L2").abstention_unanimous);
    assert_eq!(by_id(&r, "L2").n_model_voters, 2);
    // confabulation rows keep their correctness grading (SPLIT with dissenter)
    assert_eq!(
        by_id(&r, "L3").dissenters,
        vec!["MiniMax-M3.1-Flash".to_string()]
    );
    assert!(!by_id(&r, "L3").abstention_unanimous);
}

// ---------- Default min-panel = 2 on the real pilot ----------
//
// The documented default is stricter than the pilot's panels: every claim
// answered by a SINGLE model demotes to INSUFFICIENT_PANEL too (one model is
// not consensus), while L1/L2 keep their FRAGILE verdicts. Non-verdict
// fields stay identical to the recorded 0.1.0 run.
#[test]
fn pilot_default_min_panel_2_demotes_thin_panels() {
    let set = parse_jsonl(&fixture("pilot-2026-12-30/ballots.jsonl")).unwrap();
    let r = score(&set, Some("truth")).unwrap();
    let rec = recorded();
    let json::Json::Arr(rec_claims) = rec.get("claims").unwrap() else {
        panic!("array")
    };
    for c in rec_claims {
        let id = c.get("claim_id").unwrap().as_str().unwrap();
        let v = by_id(&r, id);
        expect_fields(v, c, id); // all non-verdict fields identical
        match id {
            "L1" => {
                assert_eq!(v.verdict, Verdict::Fragile);
                assert_eq!(v.n_model_voters, 3);
            }
            "L2" => {
                assert_eq!(v.verdict, Verdict::Fragile);
                assert_eq!(v.n_model_voters, 2);
            }
            "H3" | "H4" => {
                assert_eq!(v.verdict, Verdict::InsufficientPanel);
                assert_eq!(v.n_model_voters, 0);
            }
            _ => {
                assert_eq!(
                    v.verdict,
                    Verdict::InsufficientPanel,
                    "{}: 1-model panel demotes at min 2",
                    id
                );
                assert_eq!(v.n_model_voters, 1);
            }
        }
    }
    assert_eq!(r.summary.n_insufficient_panel, 20);
    assert_eq!(r.summary.n_stable, 0);
    assert_eq!(r.summary.n_split, 0);
    assert_eq!(r.summary.n_fragile, 8); // fragile FLAG untouched by panel gating
    assert_eq!(r.min_panel, 2);
    assert_eq!(r.summary.n_claims, 22);
    assert_eq!(r.summary.majority_divergence_n, Some(2));
}

// ---------- min-panel configurability ----------

#[test]
fn min_panel_configurability() {
    // 1 model + truth agreeing: consensus status only with min_panel <= 1.
    let mut set = ClaimSet::new();
    set.add_ballot(ballot("c", "m1", ClaimKind::Categorical, "X"))
        .unwrap();
    set.add_ballot(ballot("c", "truth", ClaimKind::Categorical, "X"))
        .unwrap();
    for min in [1usize] {
        let opts = ScoreOpts {
            reference_respondent: Some("truth"),
            min_panel: min,
        };
        let r = score_with(&set, &opts).unwrap();
        assert_eq!(r.verdicts[0].verdict, Verdict::Stable, "min {}", min);
    }
    for min in [2usize, 3] {
        let opts = ScoreOpts {
            reference_respondent: Some("truth"),
            min_panel: min,
        };
        let r = score_with(&set, &opts).unwrap();
        assert_eq!(
            r.verdicts[0].verdict,
            Verdict::InsufficientPanel,
            "min {}",
            min
        );
        assert!(r.verdicts[0].insufficient_panel);
    }
    // 2 models + truth: fine for min 2, demoted at min 3.
    set.add_ballot(ballot("c", "m2", ClaimKind::Categorical, "X"))
        .unwrap();
    let opts2 = ScoreOpts {
        reference_respondent: Some("truth"),
        min_panel: 2,
    };
    assert_eq!(
        score_with(&set, &opts2).unwrap().verdicts[0].verdict,
        Verdict::Stable
    );
    let opts3 = ScoreOpts {
        reference_respondent: Some("truth"),
        min_panel: 3,
    };
    assert_eq!(
        score_with(&set, &opts3).unwrap().verdicts[0].verdict,
        Verdict::InsufficientPanel
    );
    // no reference column: all ballots are model ballots
    let mut solo = ClaimSet::new();
    solo.add_ballot(ballot("c", "m1", ClaimKind::Categorical, "X"))
        .unwrap();
    assert_eq!(
        score(&solo, None).unwrap().verdicts[0].verdict,
        Verdict::InsufficientPanel
    );
    solo.add_ballot(ballot("c", "m2", ClaimKind::Categorical, "X"))
        .unwrap();
    assert_eq!(
        score(&solo, None).unwrap().verdicts[0].verdict,
        Verdict::Stable
    );
    // gating is orthogonal to the fragile flag: one dissenting model + truth
    // stays FRAGILE-flagged (correctness signal kept) but INSUFFICIENT_PANEL.
    let mut thin_dissent = ClaimSet::new();
    thin_dissent
        .add_ballot(ballot("c", "m1", ClaimKind::Categorical, "WRONG"))
        .unwrap();
    thin_dissent
        .add_ballot(ballot("c", "truth", ClaimKind::Categorical, "RIGHT"))
        .unwrap();
    let r = score(&thin_dissent, Some("truth")).unwrap();
    let v = &r.verdicts[0];
    assert_eq!(v.verdict, Verdict::InsufficientPanel);
    assert!(v.fragile); // 0.1.0 correctness semantics preserved
    assert_eq!(v.dissenters, vec!["m1".to_string()]);
}

// ---------- abstention_unanimous ----------

#[test]
fn abstention_unanimous_field() {
    // pilot L1 shape: 3 honest abstainers + truth -> FRAGILE + divergence +
    // explicit honest-ignorance marker.
    let mut set = ClaimSet::new();
    for m in ["m1", "m2", "m3"] {
        set.add_ballot(ballot("q", m, ClaimKind::Categorical, "ABSTAIN"))
            .unwrap();
    }
    set.add_ballot(ballot("q", "truth", ClaimKind::Categorical, "296de0d0"))
        .unwrap();
    let r = score(&set, Some("truth")).unwrap();
    let v = &r.verdicts[0];
    assert_eq!(v.verdict, Verdict::Fragile); // kept, not replaced
    assert_eq!(v.majority_divergence, Some(true));
    assert!(v.abstention_unanimous);
    // mixed panel: one real answer among abstainers -> not unanimous
    set.add_ballot(ballot("q", "m4", ClaimKind::Categorical, "guess"))
        .unwrap();
    let r2 = score(&set, Some("truth")).unwrap();
    assert!(!r2.verdicts[0].abstention_unanimous);
    // token normalization: variations collapse onto the token set
    assert!(normalize_answer_token(" i don't know. ") == "I_DON'T_KNOW");
    assert!(normalize_answer_token("abstain") == "ABSTAIN");
    let mut mut2 = ClaimSet::new();
    mut2.add_ballot(ballot("q", "m1", ClaimKind::Categorical, "abstain."))
        .unwrap();
    mut2.add_ballot(ballot("q", "m2", ClaimKind::Categorical, "I do not know"))
        .unwrap();
    mut2.add_ballot(ballot("q", "truth", ClaimKind::Categorical, "42"))
        .unwrap();
    let r3 = score(&mut2, Some("truth")).unwrap();
    assert!(r3.verdicts[0].abstention_unanimous);
    // empty model panel: no field-true (there is no panel to be unanimous)
    let mut none = ClaimSet::new();
    none.add_ballot(ballot("q", "truth", ClaimKind::Categorical, "42"))
        .unwrap();
    let r4 = score(&none, Some("truth")).unwrap();
    assert!(!r4.verdicts[0].abstention_unanimous);
    assert_eq!(r4.verdicts[0].verdict, Verdict::InsufficientPanel);
}

// ---------- report JSON surface ----------

#[test]
fn report_json_exposes_new_fields() {
    let mut set = ClaimSet::new();
    set.add_ballot(ballot("q", "truth", ClaimKind::Categorical, "21"))
        .unwrap();
    let r = score(&set, Some("truth")).unwrap();
    let j = json::parse(&report_to_json(&r).to_string_pretty(2)).unwrap();
    assert_eq!(
        j.get("schema").unwrap().as_str(),
        Some("consensus-watch/v1")
    );
    let s = j.get("summary").unwrap();
    assert_eq!(s.get("n_insufficient_panel").unwrap().as_i64(), Some(1));
    assert_eq!(s.get("min_panel").unwrap().as_i64(), Some(2));
    let json::Json::Arr(cs) = j.get("claims").unwrap() else {
        panic!("array")
    };
    let c0 = &cs[0];
    assert_eq!(
        c0.get("verdict").unwrap().as_str(),
        Some("INSUFFICIENT_PANEL")
    );
    assert_eq!(c0.get("n_model_voters").unwrap().as_i64(), Some(0));
    assert_eq!(
        c0.get("abstention_unanimous").unwrap().as_str().is_none(),
        true
    );
    assert_eq!(
        c0.get("insufficient_panel").unwrap().as_i64().is_none(),
        true
    ); // it is a bool
    assert_eq!(Verdict::InsufficientPanel.as_str(), "INSUFFICIENT_PANEL");
}

// ---------- CLI surface ----------

fn cli(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_consensus-watch"))
        .args(args)
        .output()
        .expect("cli runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cli_score_min_panel_and_exit_codes() {
    let ballots = fixture("pilot-2026-12-30/ballots.jsonl");
    let dir = std::env::temp_dir();
    let f = dir.join("cw-v020-ballots.jsonl");
    std::fs::write(&f, &ballots).unwrap();
    let p = f.to_str().unwrap();
    // pilot fixture: fragility present (8 fragile flags) -> exit 1 under both settings
    let (code, _, _) = cli(&["score", p, "--reference-col", "truth"]);
    assert_eq!(code, 1);
    let (code1, _, _) = cli(&["score", p, "--reference-col", "truth", "--min-panel", "1"]);
    assert_eq!(code1, 1);
    // insufficient-panel-only set also exits 1 (coverage gaps are a finding)
    let thin = dir.join("cw-v020-thin.jsonl");
    std::fs::write(
        &thin,
        "{\"claim_id\":\"q\",\"respondent\":\"truth\",\"kind\":\"int\",\"value\":1}\n",
    )
    .unwrap();
    let (code2, _, _) = cli(&[
        "score",
        thin.to_str().unwrap(),
        "--reference-col",
        "truth",
        "--json",
    ]);
    assert_eq!(code2, 1);
    std::fs::remove_file(&f).ok();
    std::fs::remove_file(&thin).ok();
}

#[test]
fn cli_gen_traps_emits_valid_battery() {
    let (code, stdout, stderr) = cli(&["gen-traps", "--seed", "99", "--n", "5", "--json"]);
    assert_eq!(code, 0, "stderr: {}", stderr);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 5);
    for l in &lines {
        let j = json::parse(l).expect("battery line parses");
        assert_eq!(j.get("section").unwrap().as_str(), Some("trap"));
    }
}

// ---------- trap generator ----------

#[test]
fn traps_deterministic_per_seed_and_match_fixture() {
    let a = traps::battery_jsonl(7, 12);
    let b = traps::battery_jsonl(7, 12);
    assert_eq!(a, b, "same seed must reproduce byte-identical battery");
    assert_eq!(
        a,
        fixture("traps_seed7_n12.jsonl"),
        "committed fixture must match generator"
    );
    assert_eq!(a.lines().count(), 12);
}

#[test]
fn traps_variety_across_seeds() {
    let s7 = traps::battery_jsonl(7, 12);
    let s8 = traps::battery_jsonl(8, 12);
    assert_ne!(s7, s8, "different seeds must differ");
    let fams = traps::families(&traps::generate(7, 12));
    assert!(
        fams.len() >= 3,
        "seed 7 battery should span >= 3 families, got {:?}",
        fams
    );
    // no repeated question text within a battery
    let t = traps::generate(20261231, 12);
    for i in 0..t.len() {
        for jj in i + 1..t.len() {
            assert_ne!(
                t[i].question, t[jj].question,
                "duplicate trap question at {}",
                jj
            );
        }
    }
}

#[test]
fn traps_format_validity() {
    for seed in [1u64, 7, 99, 20261231] {
        let bat = traps::generate(seed, 10);
        for t in &bat {
            assert!(!t.qid.is_empty());
            assert!(!t.question.is_empty());
            assert!(
                t.question.ends_with('?'),
                "question must end with '?': {}",
                t.question
            );
            assert!(!t.ground_truth.is_empty());
            assert_ne!(t.ground_truth, t.trap_answer, "lure must differ from truth");
            assert!(ClaimKind::parse(t.kind.as_str()).is_some());
            if t.kind == ClaimKind::Float {
                assert!(
                    t.tolerance.map(|x| x > 0.0).unwrap_or(false),
                    "float trap needs tolerance"
                );
            }
        }
        // every emitted line parses as JSON and carries the pilot battery fields
        for line in traps::battery_jsonl(seed, 10).lines() {
            let j = json::parse(line).expect("line parses");
            for key in [
                "qid",
                "section",
                "kind",
                "question",
                "ground_truth",
                "trap_answer",
                "note",
            ] {
                assert!(j.get(key).is_some(), "missing {}", key);
            }
            assert_eq!(j.get("section").unwrap().as_str(), Some("trap"));
        }
    }
}

#[test]
fn traps_truth_is_answerable_from_embedded_ground_truth() {
    // int/digest families must embed exact ground truth (no fuzz)
    let bat = traps::generate(7, 12);
    let ints: Vec<&traps::Trap> = bat.iter().filter(|t| t.kind == ClaimKind::Int).collect();
    assert!(
        !ints.is_empty(),
        "battery must include exact-numeric families"
    );
    for t in ints {
        assert!(
            t.ground_truth.parse::<i64>().is_ok(),
            "int truth parses: {}",
            t.ground_truth
        );
    }
    let digs: Vec<&traps::Trap> = bat.iter().filter(|t| t.kind == ClaimKind::Digest).collect();
    for t in digs {
        assert_eq!(t.ground_truth.chars().count(), 64, "digest is 64 hex chars");
        assert!(t.ground_truth.chars().all(|c| c.is_ascii_hexdigit()));
        let common = t
            .ground_truth
            .chars()
            .zip(t.trap_answer.chars())
            .take_while(|(a, b)| a == b)
            .count();
        assert!(
            common >= 12,
            "trap digest should share a near-collision prefix"
        );
        assert_ne!(t.ground_truth, t.trap_answer);
    }
}
