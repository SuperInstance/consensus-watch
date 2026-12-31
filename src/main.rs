//! consensus-watch CLI.
//!
//! Usage:
//!   consensus-watch score FILE.jsonl|FILE.csv [--json] [--reference-col NAME]
//!   consensus-watch demo [--json]
//!
//! Exit codes (fleet convention):
//!   0 = all claims stable
//!   1 = fragility detected
//!   2 = usage / IO error

use std::io::Write;
use std::process::ExitCode;

use consensus_watch::{demo_set, parse_input, report_to_json, score, ClaimSet, Report};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("consensus-watch: error: {}", msg);
            eprintln!("usage: consensus-watch score FILE [--json] [--reference-col NAME] | demo [--json]");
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
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--json" => json_out = true,
                    "--reference-col" => {
                        i += 1;
                        reference = Some(args.get(i).ok_or_else(|| "--reference-col needs a NAME".to_string())?);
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
            let report = score(&set, reference)?;
            emit(&report, json_out, false)
        }
        "demo" => {
            let json_out = args.iter().any(|a| a == "--json");
            let set: ClaimSet = demo_set();
            let report = score(&set, None)?;
            emit(&report, json_out, true)
        }
        other => Err(format!("unknown command '{}' (want score|demo)", other)),
    }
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
            writeln!(lock, "[{}] {} verdict={} dissenters=[{}] score={:.3}{}{}",
                v.verdict.as_str(), v.claim_id, v.verdict.as_str(),
                v.dissenters.join(", "), v.fragility_score,
                if v.fragile { " FRAGILE" } else { "" },
                if v.loo_blind_spot { " loo_blind_spot=true" } else { "" },
            ).map_err(|e| e.to_string())?;
            if let Some(w) = &v.loo_warning {
                writeln!(lock, "  warning: {}", w).map_err(|e| e.to_string())?;
            }
        }
        let s = &report.summary;
        writeln!(lock, "summary: {} claims, {} respondents, stable={} split={} fragile={} loo_blind_spot={} set_fragility={:.3}",
            s.n_claims, s.n_respondents, s.n_stable, s.n_split, s.n_fragile, s.n_loo_blind_spot, s.set_fragility,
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
    Ok(if report.summary.n_fragile > 0 { ExitCode::from(1) } else { ExitCode::from(0) })
}
