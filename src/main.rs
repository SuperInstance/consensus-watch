//! consensus-watch CLI.
//!
//! Usage:
//!   consensus-watch score FILE.jsonl|FILE.csv [--json] [--reference-col NAME]
//!                         [--min-panel N]
//!   consensus-watch demo [--json]
//!   consensus-watch gen-traps --seed S --n N [--json] [--out FILE]
//!
//! Exit codes (fleet convention):
//!   0 = all claims stable (with a sufficient panel)
//!   1 = fragility detected OR insufficient-panel coverage gaps found
//!   2 = usage / IO error

use std::io::Write;
use std::process::ExitCode;

use consensus_watch::{
    demo_set, parse_input, report_to_json, score_with, traps, ClaimSet, Report, ScoreOpts,
    DEFAULT_MIN_PANEL,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("consensus-watch: error: {}", msg);
            eprintln!("usage: consensus-watch score FILE [--json] [--reference-col NAME] [--min-panel N] | demo [--json] | gen-traps --seed S --n N [--json] [--out FILE]");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() {
        return Err("no command given".into());
    }
    match args[0].as_str() {
        "score" => {
            let mut file: Option<&str> = None;
            let mut json_out = false;
            let mut reference: Option<&str> = None;
            let mut min_panel: usize = DEFAULT_MIN_PANEL;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--json" => json_out = true,
                    "--reference-col" => {
                        i += 1;
                        reference = Some(args.get(i).ok_or_else(|| "--reference-col needs a NAME".to_string())?);
                    }
                    "--min-panel" => {
                        i += 1;
                        let v = args.get(i).ok_or_else(|| "--min-panel needs N".to_string())?;
                        min_panel = v.parse::<usize>().map_err(|_| format!("--min-panel wants a non-negative integer, got '{}'", v))?;
                    }
                    a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
                    a => {
                        if file.is_some() { return Err("only one input file allowed".into()); }
                        file = Some(a);
                    }
                }
                i += 1;
            }
            let path = file.ok_or_else(|| "score needs FILE.jsonl or FILE.csv".to_string())?;
            let src = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
            let set = parse_input(path, &src)?;
            let opts = ScoreOpts { reference_respondent: reference, min_panel };
            let report = score_with(&set, &opts)?;
            emit(&report, json_out, false)
        }
        "demo" => {
            let json_out = args.iter().any(|a| a == "--json");
            let set: ClaimSet = demo_set();
            let report = score_with(&set, &ScoreOpts::new(None))?;
            emit(&report, json_out, true)
        }
        "gen-traps" => gen_traps(&args[1..]),
        other => Err(format!("unknown command '{}' (want score|demo|gen-traps)", other)),
    }
}

/// Generate a fleet-private trap battery (pilot battery.jsonl format).
fn gen_traps(args: &[String]) -> Result<ExitCode, String> {
    let mut seed: Option<u64> = None;
    let mut n: Option<usize> = None;
    let mut json_out = false;
    let mut out_file: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| "--seed needs S".to_string())?;
                seed = Some(v.parse::<u64>().map_err(|_| format!("--seed wants an integer, got '{}'", v))?);
            }
            "--n" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| "--n needs N".to_string())?;
                n = Some(v.parse::<usize>().map_err(|_| format!("--n wants an integer, got '{}'", v))?);
            }
            "--out" => {
                i += 1;
                out_file = Some(args.get(i).ok_or_else(|| "--out needs FILE".to_string())?);
            }
            "--json" => json_out = true,
            a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
            a => return Err(format!("unexpected argument '{}'", a)),
        }
        i += 1;
    }
    let seed = seed.ok_or_else(|| "gen-traps needs --seed S".to_string())?;
    let n = n.ok_or_else(|| "gen-traps needs --n N".to_string())?;
    if n == 0 || n > 10_000 { return Err(format!("--n must be 1..=10000, got {}", n)); }
    let battery = traps::generate(seed, n);
    let jsonl = traps::battery_jsonl(seed, n);
    match out_file {
        Some(path) => {
            std::fs::write(path, jsonl.as_bytes()).map_err(|e| format!("cannot write {}: {}", path, e))?;
            if !json_out {
                println!("consensus-watch gen-traps: seed={} n={} families=[{}] -> {}",
                    seed, n, traps::families(&battery).join(","), path);
            }
        }
        None if json_out => {
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            write!(lock, "{}", jsonl).map_err(|e| e.to_string())?;
        }
        None => {
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            writeln!(lock, "consensus-watch gen-traps — fleet-private traps (seed={}, n={})", seed, n)
                .map_err(|e| e.to_string())?;
            writeln!(lock, "(public classic traps fell 0/6 to 2026 API models — api-consensus-pilot RESULTS.md §5)")
                .map_err(|e| e.to_string())?;
            for t in &battery {
                writeln!(lock, "[{}] {} family={} truth={} (lure: {})", t.qid, t.question, t.family, t.ground_truth, t.trap_answer)
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(ExitCode::from(0))
}

fn emit(report: &Report, json_out: bool, demo: bool) -> Result<ExitCode, String> {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    if json_out {
        writeln!(lock, "{}", report_to_json(report).to_string_pretty(2)).map_err(|e| e.to_string())?;
    } else {
        if demo {
            writeln!(lock, "consensus-watch demo — reproduction of experiment #7's shape").map_err(|e| e.to_string())?;
            writeln!(lock, "(5-respondent panel fp64/fp32/fp8_e4m3/fp6_e3m2/nvfp4; majority consensus is NOT truth)").map_err(|e| e.to_string())?;
        }
        for v in &report.verdicts {
            writeln!(lock, "[{}] {} verdict={} dissenters=[{}] score={:.3}{}{}{}",
                v.verdict.as_str(), v.claim_id, v.verdict.as_str(),
                v.dissenters.join(", "), v.fragility_score,
                if v.fragile { " FRAGILE" } else { "" },
                if v.loo_blind_spot { " loo_blind_spot=true" } else { "" },
                if v.insufficient_panel { format!(" model_panel={}/{} insufficient", v.n_model_voters, report.min_panel) } else { String::new() },
            ).map_err(|e| e.to_string())?;
            if let Some(w) = &v.loo_warning {
                writeln!(lock, "  warning: {}", w).map_err(|e| e.to_string())?;
            }
        }
        let s = &report.summary;
        writeln!(lock, "summary: {} claims, {} respondents, stable={} split={} fragile={} loo_blind_spot={} insufficient_panel={} (min_panel={}) set_fragility={:.3}",
            s.n_claims, s.n_respondents, s.n_stable, s.n_split, s.n_fragile, s.n_loo_blind_spot, s.n_insufficient_panel, report.min_panel, s.set_fragility,
        ).map_err(|e| e.to_string())?;
        if demo {
            let flip = report.verdicts.iter().find(|v| v.claim_id == "gemm_sign_planted_flip").unwrap();
            let nvfp4 = report.verdicts.iter().find(|v| v.claim_id == "gemm_margin_nvfp4_only").unwrap();
            writeln!(lock, "demo checks: planted flip detected={} (dissenters={:?}); NVFP4-only flip verdict={} loo_blind_spot={}",
                flip.fragile, flip.dissenters, nvfp4.verdict.as_str(), nvfp4.loo_blind_spot).map_err(|e| e.to_string())?;
            if !(flip.fragile && flip.dissenters == vec!["fp8_e4m3".to_string()] && nvfp4.verdict.as_str() == "LOO_BLIND_SPOT" && nvfp4.loo_blind_spot) {
                return Err("demo self-check FAILED".into());
            }
            writeln!(lock, "demo self-check: PASS").map_err(|e| e.to_string())?;
        }
    }
    Ok(if report.summary.n_fragile > 0 || report.summary.n_insufficient_panel > 0 { ExitCode::from(1) } else { ExitCode::from(0) })
}
