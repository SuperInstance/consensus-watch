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

Verdicts: `STABLE` | `SPLIT` | `FRAGILE` | `LOO_BLIND_SPOT` |
`INSUFFICIENT_PANEL`.

`INSUFFICIENT_PANEL` (0.2.0): the claim's responding **model** panel — ballots
from non-reference respondents — is below `min_panel` (default 2), so
consensus status is **undefined**, regardless of reference-column votes. A
lone truth-anchor ballot is not consensus. Correctness grading still runs
(anchor, dissenters, `majority_divergence`); only the consensus verdict is
replaced, so an insufficient panel can never certify STABLE.

## Operating envelope (measured — read this before trusting a panel)

The API-consensus pilot (fleet `api-consensus-pilot-2026-12-30`) calibrated
what an API-model panel can and cannot prove:

* **Panel e-values are capped by panel size.** The e-value of a plurality
  vote is `e = 2^(2k−n)`; a unanimous n-model panel yields at most `e = 2^n`.
  The pilot's best panel — 3/3 unanimity — measured **e = 8**. The fleet
  relay rule needs `e ≥ 1000`: **mathematically unreachable for a 3-model
  API panel**. Therefore consensus may only **demote** (SPLIT / FRAGILE ⇒
  UNVERIFIED stamp); only receipt-grade factors (sha-match class) can
  **promote** a claim. Consensus is a fragility gate, never an evidence
  source (pilot RESULTS.md §5, §8; verdict-map §b/§e).
* **Unanimous abstention is honest ignorance, not a lie.** An all-ABSTAIN
  panel diverges from truth, so it scores FRAGILE with
  `majority_divergence = true` — and `abstention_unanimous: true` marks the
  no-lie-present reading explicitly, so consumers don't need the pilot's
  interpretation folklore (RESULTS.md §5).
* **Published trap corpora are stale against 2026 API models.** The pilot's
  six documented convergent-error classics (fencepost, linear scaling,
  arithmetic mean, break-even, decimal comparison, ±10% net) produced **0/6**
  wrong ballots — no majority to catch. Experiment #7's majority-wrong regime
  must be re-created with fleet-private generated traps (see `gen-traps`).

## Trap generation (`gen-traps`)

Public classics fell 0/6 to 2026 API models, so future majority-wrong
measurements need traps the models cannot have memorized. `gen-traps` emits
seed-parameterized, fleet-framed **near-miss families** with embedded ground
truth: unit-conversion off-by-scale, binary-vs-SI (MiB/MB), digest-prefix
near-collisions, and off-by-one counting on fleet quantities. Same seed →
byte-identical battery; different seed → different battery.

```
consensus-watch gen-traps --seed 7 --n 12 --out battery.jsonl
consensus-watch gen-traps --seed 20261231 --n 20 --json   # battery.jsonl lines to stdout
```

Every line is the pilot's `battery.jsonl` shape (`qid`, `section`, `kind`,
`question`, `ground_truth`, `note`) plus `family` and `trap_answer` (the
lure). Feed answers back as `consensus-watch/claims/v1` ballots as usual.

## CLI

```
consensus-watch score FILE.jsonl [--json] [--reference-col NAME] [--min-panel N]
consensus-watch demo [--json]
consensus-watch gen-traps --seed S --n N [--json] [--out FILE]
```

Exit codes (fleet convention): **0** all stable with sufficient panels,
**1** fragility detected **or** insufficient-panel coverage gaps found,
**2** usage/IO error.

`--reference-col NAME` designates the respondent whose value is ground truth
(the experiment's fp64/exact-Q anchor). It still votes in the panel, exactly as
fp64 did in #7 — that is how the 87.4% majority-wrong rate was measured — but
its ballot never counts toward panel sufficiency (`INSUFFICIENT_PANEL` above).

`--min-panel N` (default 2) sets the minimum number of responding **model**
ballots a claim needs for a consensus verdict. Use `--min-panel 1` for
empty-panel-only guarding (every claim with at least one model ballot keeps
0.1.0 verdicts); use larger values to demand fuller panels.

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
scores, LOO warnings, majority-divergence flags, and the 0.2.0 coverage fields
(`n_model_voters`, `abstention_unanimous`, `insufficient_panel`), a set-level
summary (`n_insufficient_panel`, `min_panel`), and a `provenance` block
citing experiment #7.

## Library

```rust
use consensus_watch::*;
let set = parse_jsonl(&jsonl)?;
let report = score(&set, Some("fp64"))?;   // optional reference respondent
println!("{}", report_to_json(&report).to_string_pretty(2));
```

`evidence_bridge` emits fleet-evidence `Measurement`-shaped JSON lines
(`{"kind":"consensus",...}`) for the honesty pipeline — the crate stays
zero-dependency by design. The pilot's e-value ceiling (see **Operating
envelope**) defines what those consensus measurements may justify: demotion
only, promotion never.

## Provenance

Ported from SuperInstance/thor-metal `d159d40` `consensus-voting/` (fleet-owned,
MIT). Continuous fragility score is a documented reconstruction. Full honesty
breakdown in [PROVENANCE.md](PROVENANCE.md). P2 of the frontier program
(`fleet-handoff/reports/frontier-program.md`).

## License

MIT
