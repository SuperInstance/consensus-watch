# consensus-watch

**Majority consensus is NOT truth — and we measured it.** In experiment #7
(SuperInstance/thor-metal `d159d40`), 5,063 cross-precision claims were scored
by a 6-format voting panel. Majority consensus was **wrong on 87.4%** of the
pythagorean-hodograph battery, while a dissent-based fragility detector caught
**100% of known flips** (91/91 PH, 223/223 GEMM) with **0 false alarms in
3,899** robust controls (AUC 0.990). Leave-one-out cross-validation is blind to
**~60% of NVFP4-only flips** — a lone dissenter is a signal, never noise.

`consensus-watch` turns that measured detector into a zero-dependency Rust
library + CLI for scoring multi-model claims: **N respondents x M claims**, each
claim a digest-string, integer, float-with-tolerance, or categorical value.

## What it does

For every claim it reports:

* **unanimity/split analysis** — plurality consensus (`count*2 > n` wins, else
  `tie`), dissenters by name;
* **fragility** — *fragile iff any vote differs from the anchor* (the ported
  experiment rule); anchor = your reference/ground-truth respondent when given,
  else the consensus itself;
* **leave-one-out stability** — with a first-class `LOO_BLIND_SPOT` verdict and
  `loo_warning` when exactly one respondent deviates (the measured NVFP4
  caveat);
* **majority-truth divergence** — when a reference column is supplied, every
  claim where the majority disagrees with ground truth is flagged, and the set
  gets a `majority_divergence_rate` (the 87.4% finding as an output, not a
  footnote);
* a continuous `fragility_score` per claim and `set_fragility` per set.

Verdicts: `STABLE` | `SPLIT` | `FRAGILE` | `LOO_BLIND_SPOT`.

## CLI

```
consensus-watch score FILE.jsonl [--json] [--reference-col NAME]
consensus-watch demo [--json]
```

Exit codes (fleet convention): **0** all stable, **1** fragility detected,
**2** usage/IO error.

`--reference-col NAME` designates the respondent whose value is ground truth
(the experiment's fp64/exact-Q anchor). It still votes in the panel, exactly as
fp64 did in #7 — that is how the 87.4% majority-wrong rate was measured.

`demo` reproduces the experiment's shape: a 5-respondent panel
(fp64/fp32/fp8_e4m3/fp6_e3m2/nvfp4) with a planted flip (detected, dissenter
named) and an NVFP4-only flip (`LOO_BLIND_SPOT` emitted with the ~60%
warning), plus a unanimous STABLE baseline and a two-deviant FRAGILE case.

## Input formats

JSONL `consensus-watch/claims/v1` — one ballot per line:

```json
{"schema": "consensus-watch/claims/v1"}
{"claim_id": "gemm_sign_0001", "respondent": "fp64",  "kind": "categorical", "value": "pos"}
{"claim_id": "gemm_sign_0001", "respondent": "nvfp4", "kind": "categorical", "value": "neg"}
```

`kind` is one of `digest` (exact string), `int`, `float` (optional `tolerance`,
default 1e-9), `categorical`. CSV convenience shape:
`claim_id,respondent,kind,value[,tolerance]` with header row.

## Output

`consensus-watch/v1` JSON report: per-claim verdicts, dissenters, fragility
scores, LOO warnings, majority-divergence flags, set-level summary, and a
`provenance` block citing experiment #7.

## Library

```rust
use consensus_watch::*;
let set = parse_jsonl(&jsonl)?;
let report = score(&set, Some("fp64"))?;   // optional reference respondent
println!("{}", report_to_json(&report).to_string_pretty(2));
```

`evidence_bridge` emits fleet-evidence `Measurement`-shaped JSON lines
(`{"kind":"consensus",...}`) for the honesty pipeline — 0.1.0 stays
zero-dependency by design; the e-value integration lands in 0.2.0.

## Provenance

Ported from SuperInstance/thor-metal `d159d40` `consensus-voting/` (fleet-owned,
MIT). Continuous fragility score is a documented reconstruction. Full honesty
breakdown in [PROVENANCE.md](PROVENANCE.md). P2 of the frontier program
(`fleet-handoff/reports/frontier-program.md`).

## License

MIT
