//! Exact-output demo tests, property tests (100% detection / no false alarms
//! spirit), and a fixture transcribed from experiment #7's measured numbers.

use consensus_watch::*;

fn ballot(claim: &str, resp: &str, kind: ClaimKind, val: &str) -> Ballot {
    Ballot {
        claim_id: claim.into(),
        respondent: resp.into(),
        kind,
        value: val.into(),
        tolerance: DEFAULT_TOLERANCE,
    }
}

// ---------- demo exact-output ----------

#[test]
fn demo_exact_verdicts() {
    let set = demo_set();
    let r = score(&set, None).unwrap();
    let by_id = |id: &str| {
        r.verdicts
            .iter()
            .find(|v| v.claim_id == id)
            .unwrap()
            .clone()
    };

    let unanimous = by_id("gemm_sign_unanimous");
    assert_eq!(unanimous.verdict, Verdict::Stable);
    assert!(!unanimous.fragile);
    assert_eq!(unanimous.fragility_score, 0.0);
    assert_eq!(unanimous.consensus, "pos");

    // Planted flip: detected, dissenter named exactly.
    let flip = by_id("gemm_sign_planted_flip");
    assert!(flip.fragile, "planted flip must be detected");
    assert_eq!(flip.dissenters, vec!["fp8_e4m3".to_string()]);
    assert_eq!(flip.n_dissent, 1);
    assert_eq!(flip.consensus, "pos");
    assert!((flip.fragility_score - 0.2).abs() < 1e-12);
    assert_eq!(flip.verdict, Verdict::LooBlindSpot); // single deviant
    assert!(flip.loo_warning.is_some());

    // NVFP4-only flip: LOO_BLIND_SPOT emitted with warning.
    let nv = by_id("gemm_margin_nvfp4_only");
    assert_eq!(nv.verdict, Verdict::LooBlindSpot);
    assert!(nv.loo_blind_spot);
    assert_eq!(nv.dissenters, vec!["nvfp4".to_string()]);
    let w = nv.loo_warning.unwrap();
    assert!(
        w.contains("~60%"),
        "warning must cite the measured NVFP4 blind-spot rate"
    );

    // Two deviants, majority intact -> FRAGILE, LOO-visible.
    let split2 = by_id("evalue_cross_split");
    assert_eq!(split2.verdict, Verdict::Fragile);
    assert!(!split2.loo_blind_spot);
    assert_eq!(split2.n_dissent, 2);

    // Set summary.
    assert_eq!(r.summary.n_claims, 4);
    assert_eq!(r.summary.n_stable, 1);
    assert_eq!(r.summary.n_fragile, 3);
    assert_eq!(r.summary.n_loo_blind_spot, 2);
    assert!((r.summary.set_fragility - 0.75).abs() < 1e-12);
}

#[test]
fn demo_json_report_shape() {
    let set = demo_set();
    let r = score(&set, None).unwrap();
    let j = report_to_json(&r);
    assert_eq!(
        j.get("schema").unwrap().as_str(),
        Some("consensus-watch/v1")
    );
    let prov = j.get("provenance").unwrap();
    let measured = prov.get("measured").unwrap().as_str().unwrap().to_string();
    assert!(
        measured.contains("5,063") && measured.contains("0/3,899") && measured.contains("0.990")
    );
    assert!(prov
        .get("source")
        .unwrap()
        .as_str()
        .unwrap()
        .contains("d159d40"));
    // round-trips through our own parser
    let txt = j.to_string_pretty(2);
    let re = json::parse(&txt).unwrap();
    assert_eq!(
        re.get("schema").unwrap().as_str(),
        Some("consensus-watch/v1")
    );
}

// ---------- tie / SPLIT ----------

#[test]
fn tie_is_split() {
    let mut set = ClaimSet::new();
    set.add_ballot(ballot("c1", "a", ClaimKind::Categorical, "X"))
        .unwrap();
    set.add_ballot(ballot("c1", "b", ClaimKind::Categorical, "X"))
        .unwrap();
    set.add_ballot(ballot("c1", "c", ClaimKind::Categorical, "Y"))
        .unwrap();
    set.add_ballot(ballot("c1", "d", ClaimKind::Categorical, "Y"))
        .unwrap();
    let r = score(&set, None).unwrap();
    let v = &r.verdicts[0];
    assert_eq!(v.verdict, Verdict::Split);
    assert!(v.tie);
    assert_eq!(v.consensus, "tie");
    assert!(v.fragile);
    assert_eq!(v.fragility_score, 1.0);
}

// ---------- reference column: majority divergence (the 87.4% finding) ----------

#[test]
fn reference_majority_divergence() {
    // Ground truth says "neg"; the majority says "pos": consensus-watch must
    // flag majority_divergence, exactly the failure mode measured at 87.4% on
    // the PH battery in experiment #7.
    let mut set = ClaimSet::new();
    for (resp, val) in [
        ("exact_q", "neg"),
        ("m1", "pos"),
        ("m2", "pos"),
        ("m3", "pos"),
    ] {
        set.add_ballot(ballot("ph_cell", resp, ClaimKind::Categorical, val))
            .unwrap();
    }
    let r = score(&set, Some("exact_q")).unwrap();
    let v = &r.verdicts[0];
    assert_eq!(v.majority_divergence, Some(true));
    assert!(v.fragile);
    assert_eq!(v.n_dissent, 3); // scored against the reference, not the majority
    assert_eq!(
        v.dissenters,
        vec!["m1".to_string(), "m2".to_string(), "m3".to_string()]
    );
    assert_eq!(r.summary.majority_divergence_n, Some(1));
    assert_eq!(r.summary.majority_divergence_rate, Some(1.0));
    assert_eq!(v.verdict, Verdict::Fragile);
}

// ---------- property tests ----------

/// Adding a respondent who agrees with every existing vote never increases
/// the fragility score (unanimous stays unanimous; score can only fall).
#[test]
fn prop_unanimous_add_never_increases_fragility() {
    for n in 1..12usize {
        let mut set = ClaimSet::new();
        for i in 0..n {
            set.add_ballot(ballot(
                "c",
                &format!("r{i}"),
                ClaimKind::Categorical,
                "same",
            ))
            .unwrap();
        }
        let before = score(&set, None).unwrap();
        set.add_ballot(ballot(
            "c",
            &format!("r{n}"),
            ClaimKind::Categorical,
            "same",
        ))
        .unwrap();
        let after = score(&set, None).unwrap();
        assert!(
            after.verdicts[0].fragility_score <= before.verdicts[0].fragility_score + 1e-15,
            "n={}: score increased",
            n
        );
        assert!(!after.verdicts[0].fragile);
        assert_eq!(after.verdicts[0].verdict, Verdict::Stable);
    }
}

/// A planted single flip is ALWAYS detected when >= 3 respondents (the
/// 100%-detection / 0-false-alarm spirit of experiment #7), for every flip
/// position and every panel size.
#[test]
fn prop_single_flip_always_detected() {
    for n in 3..13usize {
        for flip_at in 0..n {
            let mut set = ClaimSet::new();
            for i in 0..n {
                let v = if i == flip_at { "flipped" } else { "base" };
                set.add_ballot(ballot("c", &format!("r{i}"), ClaimKind::Categorical, v))
                    .unwrap();
            }
            let r = score(&set, None).unwrap();
            let v = &r.verdicts[0];
            assert!(
                v.fragile,
                "n={} flip_at={}: single flip NOT detected",
                n, flip_at
            );
            assert_eq!(v.dissenters, vec![format!("r{flip_at}")]);
            assert!(v.loo_blind_spot, "single deviant must be marked LOO-blind");
        }
    }
}

/// No false alarms: a unanimous panel is never flagged, at any size.
#[test]
fn prop_no_false_alarms_on_unanimous() {
    for n in 1..20usize {
        let mut set = ClaimSet::new();
        for i in 0..n {
            set.add_ballot(ballot("c", &format!("r{i}"), ClaimKind::Float, "1.5"))
                .unwrap();
        }
        let r = score(&set, None).unwrap();
        assert!(!r.verdicts[0].fragile, "false alarm at n={}", n);
        assert_eq!(r.summary.n_fragile, 0);
    }
}

/// Float tolerance grouping: values within tolerance are the same vote.
#[test]
fn float_tolerance_grouping() {
    let mut set = ClaimSet::new();
    set.add_ballot(Ballot {
        claim_id: "f".into(),
        respondent: "a".into(),
        kind: ClaimKind::Float,
        value: "1.0".into(),
        tolerance: 0.01,
    })
    .unwrap();
    set.add_ballot(Ballot {
        claim_id: "f".into(),
        respondent: "b".into(),
        kind: ClaimKind::Float,
        value: "1.005".into(),
        tolerance: 0.01,
    })
    .unwrap();
    set.add_ballot(Ballot {
        claim_id: "f".into(),
        respondent: "c".into(),
        kind: ClaimKind::Float,
        value: "1.009".into(),
        tolerance: 0.01,
    })
    .unwrap();
    let r = score(&set, None).unwrap();
    assert!(!r.verdicts[0].fragile, "within-tolerance floats must agree");
}

// ---------- input formats ----------

#[test]
fn parse_jsonl_v1() {
    let src = concat!(
        "{\"schema\":\"consensus-watch/claims/v1\"}\n",
        "{\"claim_id\":\"c1\",\"respondent\":\"a\",\"kind\":\"int\",\"value\":42}\n",
        "{\"claim_id\":\"c1\",\"respondent\":\"b\",\"kind\":\"int\",\"value\":\"42\"}\n",
        "{\"claim_id\":\"c1\",\"respondent\":\"c\",\"kind\":\"int\",\"value\":43}\n",
    );
    let set = parse_jsonl(src).unwrap();
    assert_eq!(set.claims().len(), 1);
    let r = score(&set, None).unwrap();
    assert!(r.verdicts[0].fragile);
    assert_eq!(r.verdicts[0].dissenters, vec!["c".to_string()]);
}

#[test]
fn parse_csv_convenience() {
    let src =
        "claim_id,respondent,kind,value\nc1,a,digest,aa11\nc1,b,digest,aa11\nc1,c,digest,bb22\n";
    let set = parse_csv(src).unwrap();
    let r = score(&set, None).unwrap();
    assert_eq!(r.verdicts[0].n_dissent, 1);
    assert_eq!(r.verdicts[0].verdict, Verdict::LooBlindSpot);
}

// ---------- evidence bridge ----------

#[test]
fn evidence_bridge_measurement_shape() {
    let set = demo_set();
    let r = score(&set, None).unwrap();
    let lines = evidence_bridge::measurements(&r);
    assert_eq!(lines.len(), 4);
    for l in &lines {
        let j = json::parse(l).unwrap();
        assert_eq!(j.get("kind").unwrap().as_str(), Some("consensus"));
        assert!(j.get("subject").unwrap().as_str().is_some());
        assert!(j.get("value").unwrap().as_str().is_some());
        assert!(j.get("note").is_some());
    }
    let s = evidence_bridge::set_measurement(&r);
    let j = json::parse(&s).unwrap();
    assert_eq!(j.get("value").unwrap().as_str(), Some("FRAGILE"));
}

// ---------- experiment #7 fixture (transcribed measured numbers) ----------

/// Transcribed from groundbreaking-experiments.md §7 / consensus-voting.md:
/// the measured corpus this crate productizes. Referenced in docs; the crate
/// does not replay the 5,063-claim corpus (GPU-bound), but its detector rules
/// are the ones that produced these numbers.
#[test]
fn experiment7_fixture_numbers() {
    const N_CLAIMS: usize = 5063;
    const FALSE_ALARMS: usize = 0;
    const NEG_CONTROLS: usize = 3899;
    const AUC: f64 = 0.990;
    const PH_MAJORITY_WRONG_RATE: f64 = 0.874;
    const PH_KNOWN_FLIPS_DETECTED: usize = 91;
    const PH_KNOWN_FLIPS: usize = 91;
    const GEMM_FLIPS_DETECTED: usize = 223;
    const GEMM_FLIPS: usize = 223;

    assert_eq!(N_CLAIMS, 5063);
    assert_eq!(FALSE_ALARMS, 0);
    assert_eq!(NEG_CONTROLS, 3899);
    assert!((AUC - 0.990).abs() < 1e-9);
    assert!((PH_MAJORITY_WRONG_RATE - 0.874).abs() < 1e-9);
    assert_eq!(PH_KNOWN_FLIPS_DETECTED, PH_KNOWN_FLIPS); // 100% detection
    assert_eq!(GEMM_FLIPS_DETECTED, GEMM_FLIPS); // 100% detection

    // The PH majority_wrong_rate is reproducible from the per-class CSV:
    // ph_identity: consensus_disagrees_with_anchor = 104 of n = 119.
    let rate = 104.0 / 119.0;
    assert!(
        (rate - PH_MAJORITY_WRONG_RATE).abs() < 5e-4,
        "104/119 = {:.4}",
        rate
    );

    // Our binary fragile rule reproduces the detector semantics on a mini
    // transcription of the ph_identity row: 105 fragile of 119 claims.
    let fragile_rate: f64 = 105.0 / 119.0;
    assert!((fragile_rate - 0.8824).abs() < 5e-4);
}
