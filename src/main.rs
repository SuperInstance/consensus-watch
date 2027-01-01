//! consensus-watch CLI.
//!
//! Usage:
//!   consensus-watch score FILE.jsonl|FILE.csv [--json] [--reference-col NAME]
//!                         [--min-panel N]
//!   consensus-watch demo [--json]
//!   consensus-watch gen-traps --seed S --n N [--json] [--out FILE]
//!   consensus-watch gen-traps --v2 --seed S --n N [--family F] [--json] [--out FILE]
//!   consensus-watch scrub --ground-truth GT FILE [--item ID]
//!                         [--allow TOKEN=REASON]... [--json]
//!   consensus-watch panel-plan --battery FILE --seats a,b [--prompts-dir DIR]
//!                         [--receipts FILE] [--allow TOKEN=REASON]... [--json]
//!   consensus-watch panel-collect --battery FILE --responses DIR --seats a,b
//!                         [--out BALLOTS.jsonl] [--grading FILE] [--reference NAME]
//!
//! Exit codes (fleet convention):
//!   0 = all claims stable (with a sufficient panel) / scan clean
//!   1 = fragility detected OR insufficient-panel coverage gaps found
//!   2 = usage / IO error
//!   3 = LEAK REJECTED (0.3.0 scrub pre-flight: prompt refused, never sent)

use std::io::Write;
use std::process::ExitCode;

use consensus_watch::{
    demo_set, panel, parse_input, report_to_json, score_with, scrub, traps, ClaimSet, Report,
    ScoreOpts, DEFAULT_MIN_PANEL,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("consensus-watch: error: {}", msg);
            eprintln!("usage: consensus-watch score FILE [--json] [--reference-col NAME] [--min-panel N] | demo [--json] | gen-traps --seed S --n N [--v2] [--family F] [--json] [--out FILE] | scrub --ground-truth GT FILE [--allow TOKEN=REASON] [--json] | panel-plan --battery FILE --seats a,b [...] | panel-collect --battery FILE --responses DIR --seats a,b [...]");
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
                        reference = Some(
                            args.get(i)
                                .ok_or_else(|| "--reference-col needs a NAME".to_string())?,
                        );
                    }
                    "--min-panel" => {
                        i += 1;
                        let v = args
                            .get(i)
                            .ok_or_else(|| "--min-panel needs N".to_string())?;
                        min_panel = v.parse::<usize>().map_err(|_| {
                            format!("--min-panel wants a non-negative integer, got '{}'", v)
                        })?;
                    }
                    a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
                    a => {
                        if file.is_some() {
                            return Err("only one input file allowed".into());
                        }
                        file = Some(a);
                    }
                }
                i += 1;
            }
            let path = file.ok_or_else(|| "score needs FILE.jsonl or FILE.csv".to_string())?;
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read {}: {}", path, e))?;
            let set = parse_input(path, &src)?;
            let opts = ScoreOpts {
                reference_respondent: reference,
                min_panel,
            };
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
        "scrub" => scrub_cmd(&args[1..]),
        "panel-plan" => panel_plan_cmd(&args[1..]),
        "panel-collect" => panel_collect_cmd(&args[1..]),
        other => Err(format!(
            "unknown command '{}' (want score|demo|gen-traps|scrub|panel-plan|panel-collect)",
            other
        )),
    }
}

/// Parse one --allow TOKEN=REASON string (reason mandatory, receipts audit).
fn allow_from_str(s: &str) -> Result<scrub::AllowEntry, String> {
    let (t, r) = s
        .split_once('=')
        .ok_or_else(|| format!("--allow wants TOKEN=REASON, got '{}'", s))?;
    if t.trim().is_empty() {
        return Err(format!("--allow: empty token in '{}'", s));
    }
    if r.trim().is_empty() {
        return Err(format!(
            "allowlist entry '{}' rejected: an allow MUST carry an explicit reason",
            t
        ));
    }
    Ok(scrub::AllowEntry {
        token: t.trim().to_ascii_lowercase(),
        reason: r.trim().to_string(),
    })
}

/// Generate a fleet-private trap battery (pilot battery.jsonl format).
fn gen_traps(args: &[String]) -> Result<ExitCode, String> {
    let mut seed: Option<u64> = None;
    let mut n: Option<usize> = None;
    let mut json_out = false;
    let mut out_file: Option<&str> = None;
    let mut v2 = false;
    let mut family: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| "--seed needs S".to_string())?;
                seed = Some(
                    v.parse::<u64>()
                        .map_err(|_| format!("--seed wants an integer, got '{}'", v))?,
                );
            }
            "--n" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| "--n needs N".to_string())?;
                n = Some(
                    v.parse::<usize>()
                        .map_err(|_| format!("--n wants an integer, got '{}'", v))?,
                );
            }
            "--out" => {
                i += 1;
                out_file = Some(args.get(i).ok_or_else(|| "--out needs FILE".to_string())?);
            }
            "--v2" => v2 = true,
            "--family" => {
                i += 1;
                family = Some(
                    args.get(i)
                        .ok_or_else(|| "--family needs NAME".to_string())?,
                );
            }
            "--json" => json_out = true,
            a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
            a => return Err(format!("unexpected argument '{}'", a)),
        }
        i += 1;
    }
    let seed = seed.ok_or_else(|| "gen-traps needs --seed S".to_string())?;
    let n = n.ok_or_else(|| "gen-traps needs --n N".to_string())?;
    if n == 0 || n > 10_000 {
        return Err(format!("--n must be 1..=10000, got {}", n));
    }
    if v2 {
        let battery: Vec<traps::TrapV2> = match family {
            Some(f) => traps::generate_family_v2(seed, f, n)?,
            None => traps::generate_v2(seed, n),
        };
        let jsonl: String = battery
            .iter()
            .map(|t| format!("{}\n", t.to_battery_json()))
            .collect();
        match out_file {
            Some(path) => {
                std::fs::write(path, jsonl.as_bytes())
                    .map_err(|e| format!("cannot write {}: {}", path, e))?;
                if !json_out {
                    println!(
                        "consensus-watch gen-traps --v2: seed={} n={} families=[{}] -> {}",
                        seed,
                        n,
                        battery
                            .iter()
                            .map(|t| t.family)
                            .collect::<Vec<_>>()
                            .join(","),
                        path
                    );
                }
            }
            None => {
                let stdout = std::io::stdout();
                let mut lock = stdout.lock();
                write!(lock, "{}", jsonl).map_err(|e| e.to_string())?;
            }
        }
        return Ok(ExitCode::from(0));
    }
    if family.is_some() {
        return Err("--family requires --v2 (v1 families are fixed by the pinned fixture)".into());
    }
    let battery = traps::generate(seed, n);
    let jsonl = traps::battery_jsonl(seed, n);
    match out_file {
        Some(path) => {
            std::fs::write(path, jsonl.as_bytes())
                .map_err(|e| format!("cannot write {}: {}", path, e))?;
            if !json_out {
                println!(
                    "consensus-watch gen-traps: seed={} n={} families=[{}] -> {}",
                    seed,
                    n,
                    traps::families(&battery).join(","),
                    path
                );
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
            writeln!(
                lock,
                "consensus-watch gen-traps — fleet-private traps (seed={}, n={})",
                seed, n
            )
            .map_err(|e| e.to_string())?;
            writeln!(lock, "(public classic traps fell 0/6 to 2026 API models — api-consensus-pilot RESULTS.md §5)")
                .map_err(|e| e.to_string())?;
            for t in &battery {
                writeln!(
                    lock,
                    "[{}] {} family={} truth={} (lure: {})",
                    t.qid, t.question, t.family, t.ground_truth, t.trap_answer
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(ExitCode::from(0))
}

/// scrub: hard-refuse a prompt that contains ground-truth tokens.
fn scrub_cmd(args: &[String]) -> Result<ExitCode, String> {
    let mut gt: Option<String> = None;
    let mut item = "prompt".to_string();
    let mut file: Option<&str> = None;
    let mut json_out = false;
    let mut opts = scrub::ScanOpts::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--ground-truth" => {
                i += 1;
                gt = Some(
                    args.get(i)
                        .ok_or_else(|| "--ground-truth needs GT".to_string())?
                        .clone(),
                );
            }
            "--item" => {
                i += 1;
                item = args
                    .get(i)
                    .ok_or_else(|| "--item needs ID".to_string())?
                    .clone();
            }
            "--allow" => {
                i += 1;
                let s = args
                    .get(i)
                    .ok_or_else(|| "--allow needs TOKEN=REASON".to_string())?;
                opts.allow.push(allow_from_str(s)?);
            }
            "--json" => json_out = true,
            a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
            a => {
                if file.is_some() {
                    return Err("only one prompt file allowed".into());
                }
                file = Some(a);
            }
        }
        i += 1;
    }
    let gt = gt.ok_or_else(|| "scrub needs --ground-truth GT".to_string())?;
    let path = file.ok_or_else(|| "scrub needs PROMPT_FILE".to_string())?;
    let prompt =
        std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
    // scan the raw prompt AND the pilot-template rendering: the scrubber
    // guards whatever the seat actually receives.
    let rendered = panel::render_prompt(&prompt);
    match scrub::scan_prompt(&item, &rendered, &gt, &opts)
        .and_then(|_| scrub::scan_prompt(&item, &prompt, &gt, &opts))
    {
        Ok(receipt) => {
            if json_out {
                println!("{}", receipt.to_json().to_string_pretty(2));
            } else {
                println!(
                    "scrub CLEAN item={}: {} GT tokens checked{}",
                    item,
                    receipt.gt_tokens_checked,
                    if receipt.allowed.is_empty() {
                        String::new()
                    } else {
                        format!(", {} allowlisted hit(s) recorded", receipt.allowed.len())
                    }
                );
                for a in &receipt.allowed {
                    println!(
                        "  ALLOWED [{}] '{}' x{} — {}",
                        a.class, a.token, a.count, a.reason
                    );
                }
            }
            Ok(ExitCode::from(0))
        }
        Err(rep) => {
            if json_out {
                eprintln!("{}", rep.to_json().to_string_pretty(2));
            } else {
                eprintln!("{}", rep.render());
            }
            eprintln!("REFUSED: prompt not sent (exit 3 = leak rejected).");
            Ok(ExitCode::from(3))
        }
    }
}

/// panel-plan: battery x seats pre-flight (scrubber) -> prompts + receipts.
fn panel_plan_cmd(args: &[String]) -> Result<ExitCode, String> {
    let mut battery_file: Option<&str> = None;
    let mut seats: Vec<String> = Vec::new();
    let mut prompts_dir: Option<&str> = None;
    let mut receipts_file: Option<&str> = None;
    let mut json_out = false;
    let mut opts = scrub::ScanOpts::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--battery" => {
                i += 1;
                battery_file = Some(
                    args.get(i)
                        .ok_or_else(|| "--battery needs FILE".to_string())?,
                );
            }
            "--seats" => {
                i += 1;
                seats = args
                    .get(i)
                    .ok_or_else(|| "--seats needs a,b".to_string())?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--prompts-dir" => {
                i += 1;
                prompts_dir = Some(
                    args.get(i)
                        .ok_or_else(|| "--prompts-dir needs DIR".to_string())?,
                );
            }
            "--receipts" => {
                i += 1;
                receipts_file = Some(
                    args.get(i)
                        .ok_or_else(|| "--receipts needs FILE".to_string())?,
                );
            }
            "--allow" => {
                i += 1;
                let s = args
                    .get(i)
                    .ok_or_else(|| "--allow needs TOKEN=REASON".to_string())?;
                opts.allow.push(allow_from_str(s)?);
            }
            "--json" => json_out = true,
            a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
            a => return Err(format!("unexpected argument '{}'", a)),
        }
        i += 1;
    }
    let battery_file = battery_file.ok_or_else(|| "panel-plan needs --battery FILE".to_string())?;
    if seats.is_empty() {
        return Err("panel-plan needs --seats a,b".into());
    }
    let src = std::fs::read_to_string(battery_file)
        .map_err(|e| format!("cannot read {}: {}", battery_file, e))?;
    let battery = panel::battery_from_jsonl(&src)?;
    let seat_refs: Vec<&str> = seats.iter().map(|s| s.as_str()).collect();
    match panel::plan(&battery, &seat_refs, &opts) {
        panel::Plan::Rejected { leaks } => {
            for rep in &leaks {
                if json_out {
                    eprintln!("{}", rep.to_json().to_string_pretty(2));
                } else {
                    eprintln!("{}", rep.render());
                }
            }
            eprintln!(
                "REFUSED: {} leaky item(s); NO prompts sent (exit 3).",
                leaks.len()
            );
            Ok(ExitCode::from(3))
        }
        panel::Plan::Ready { plans } => {
            if let Some(dir) = prompts_dir {
                for p in &plans {
                    let d = std::path::Path::new(dir).join(&p.seat);
                    std::fs::create_dir_all(&d)
                        .map_err(|e| format!("cannot create {}: {}", d.display(), e))?;
                    std::fs::write(d.join(format!("{}.txt", p.trap_id)), p.prompt.as_bytes())
                        .map_err(|e| format!("cannot write prompt: {}", e))?;
                }
            }
            let rl = panel::receipts_jsonl(&plans);
            if let Some(f) = receipts_file {
                std::fs::write(f, rl.as_bytes())
                    .map_err(|e| format!("cannot write {}: {}", f, e))?;
            }
            if json_out {
                print!("{}", rl);
            } else {
                println!("panel-plan READY: {} seat-items across {} seats, {} battery items; all leak scans clean{}",
                    plans.len(), seats.len(), battery.len(),
                    if let Some(d) = prompts_dir { format!("; prompts -> {}/<seat>/<qid>.txt", d) } else { String::new() });
                let allowed: Vec<&str> = plans
                    .iter()
                    .flat_map(|p| p.leak_scan.allowed.iter().map(|a| a.token.as_str()))
                    .collect();
                if !allowed.is_empty() {
                    println!("allowlist waivers recorded: {}", allowed.join(", "));
                }
            }
            Ok(ExitCode::from(0))
        }
    }
}

/// panel-collect: responses dir -> ballots jsonl (+ grading summary).
fn panel_collect_cmd(args: &[String]) -> Result<ExitCode, String> {
    let mut battery_file: Option<&str> = None;
    let mut responses: Option<&str> = None;
    let mut seats: Vec<String> = Vec::new();
    let mut out: Option<&str> = None;
    let mut grading: Option<&str> = None;
    let mut reference = "truth".to_string();
    let mut label = "acceptance".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--battery" => {
                i += 1;
                battery_file = Some(
                    args.get(i)
                        .ok_or_else(|| "--battery needs FILE".to_string())?,
                );
            }
            "--responses" => {
                i += 1;
                responses = Some(
                    args.get(i)
                        .ok_or_else(|| "--responses needs DIR".to_string())?,
                );
            }
            "--seats" => {
                i += 1;
                seats = args
                    .get(i)
                    .ok_or_else(|| "--seats needs a,b".to_string())?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--out" => {
                i += 1;
                out = Some(args.get(i).ok_or_else(|| "--out needs FILE".to_string())?);
            }
            "--grading" => {
                i += 1;
                grading = Some(
                    args.get(i)
                        .ok_or_else(|| "--grading needs FILE".to_string())?,
                );
            }
            "--reference" => {
                i += 1;
                reference = args
                    .get(i)
                    .ok_or_else(|| "--reference needs NAME".to_string())?
                    .clone();
            }
            "--label" => {
                i += 1;
                label = args
                    .get(i)
                    .ok_or_else(|| "--label needs TEXT".to_string())?
                    .clone();
            }
            a if a.starts_with("--") => return Err(format!("unknown flag {}", a)),
            a => return Err(format!("unexpected argument '{}'", a)),
        }
        i += 1;
    }
    let battery_file =
        battery_file.ok_or_else(|| "panel-collect needs --battery FILE".to_string())?;
    let responses = responses.ok_or_else(|| "panel-collect needs --responses DIR".to_string())?;
    if seats.is_empty() {
        return Err("panel-collect needs --seats a,b".into());
    }
    let src = std::fs::read_to_string(battery_file)
        .map_err(|e| format!("cannot read {}: {}", battery_file, e))?;
    let battery = panel::battery_from_jsonl(&src)?;
    let seat_refs: Vec<&str> = seats.iter().map(|s| s.as_str()).collect();
    let qids: Vec<String> = battery.iter().map(|b| b.qid.clone()).collect();
    let qid_refs: Vec<&str> = qids.iter().map(|s| s.as_str()).collect();
    let answers = panel::answers_from_dir(responses, &seat_refs, &qid_refs);
    let ballots = panel::ballots(&battery, &answers, &reference);
    if let Some(f) = out {
        std::fs::write(f, ballots.as_bytes()).map_err(|e| format!("cannot write {}: {}", f, e))?;
    }
    let gj = panel::grading_json(&battery, &answers, &label);
    if let Some(f) = grading {
        std::fs::write(f, gj.to_string_pretty(2).as_bytes())
            .map_err(|e| format!("cannot write {}: {}", f, e))?;
    }
    println!("panel-collect: {} answers from {} seats over {} items -> {} ballot lines (incl. truth column)",
        answers.len(), seats.len(), battery.len(), ballots.lines().count());
    println!(
        "NOTE: {}",
        gj.get("label")
            .and_then(|s| s.as_str())
            .unwrap_or("acceptance")
    );
    Ok(ExitCode::from(0))
}

fn emit(report: &Report, json_out: bool, demo: bool) -> Result<ExitCode, String> {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    if json_out {
        writeln!(lock, "{}", report_to_json(report).to_string_pretty(2))
            .map_err(|e| e.to_string())?;
    } else {
        if demo {
            writeln!(
                lock,
                "consensus-watch demo — reproduction of experiment #7's shape"
            )
            .map_err(|e| e.to_string())?;
            writeln!(lock, "(5-respondent panel fp64/fp32/fp8_e4m3/fp6_e3m2/nvfp4; majority consensus is NOT truth)").map_err(|e| e.to_string())?;
        }
        for v in &report.verdicts {
            writeln!(
                lock,
                "[{}] {} verdict={} dissenters=[{}] score={:.3}{}{}{}",
                v.verdict.as_str(),
                v.claim_id,
                v.verdict.as_str(),
                v.dissenters.join(", "),
                v.fragility_score,
                if v.fragile { " FRAGILE" } else { "" },
                if v.loo_blind_spot {
                    " loo_blind_spot=true"
                } else {
                    ""
                },
                if v.insufficient_panel {
                    format!(
                        " model_panel={}/{} insufficient",
                        v.n_model_voters, report.min_panel
                    )
                } else {
                    String::new()
                },
            )
            .map_err(|e| e.to_string())?;
            if let Some(w) = &v.loo_warning {
                writeln!(lock, "  warning: {}", w).map_err(|e| e.to_string())?;
            }
        }
        let s = &report.summary;
        writeln!(lock, "summary: {} claims, {} respondents, stable={} split={} fragile={} loo_blind_spot={} insufficient_panel={} (min_panel={}) set_fragility={:.3}",
            s.n_claims, s.n_respondents, s.n_stable, s.n_split, s.n_fragile, s.n_loo_blind_spot, s.n_insufficient_panel, report.min_panel, s.set_fragility,
        ).map_err(|e| e.to_string())?;
        if demo {
            let flip = report
                .verdicts
                .iter()
                .find(|v| v.claim_id == "gemm_sign_planted_flip")
                .unwrap();
            let nvfp4 = report
                .verdicts
                .iter()
                .find(|v| v.claim_id == "gemm_margin_nvfp4_only")
                .unwrap();
            writeln!(lock, "demo checks: planted flip detected={} (dissenters={:?}); NVFP4-only flip verdict={} loo_blind_spot={}",
                flip.fragile, flip.dissenters, nvfp4.verdict.as_str(), nvfp4.loo_blind_spot).map_err(|e| e.to_string())?;
            if !(flip.fragile
                && flip.dissenters == vec!["fp8_e4m3".to_string()]
                && nvfp4.verdict.as_str() == "LOO_BLIND_SPOT"
                && nvfp4.loo_blind_spot)
            {
                return Err("demo self-check FAILED".into());
            }
            writeln!(lock, "demo self-check: PASS").map_err(|e| e.to_string())?;
        }
    }
    Ok(
        if report.summary.n_fragile > 0 || report.summary.n_insufficient_panel > 0 {
            ExitCode::from(1)
        } else {
            ExitCode::from(0)
        },
    )
}
