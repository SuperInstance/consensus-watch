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

## v2 (0.3.0): leak scrub, private traps, panel harness

Two own-goals from the 66/66 pilot rerun are fixed at the instrument level
(`api-consensus-pilot-2026-12-30/RESULTS-RERUN.md` §5a, §6.5).

**GT-token scrubber (`scrub`)** — pre-flight that refuses leaky prompts.
Every rendered panel prompt is scanned against the ground truth's token set
(numeric literals, distinctive words, exact >=3-word phrases). A hit is a
**hard error (exit 3)** with a leak report naming each token, its class and
position — never a warning. Unavoidable context (crate names in the prose,
option lists) can be waived ONLY via `--allow TOKEN=REASON`, and every
waiver is recorded as an audited receipt. Own-goal receipt: the verbatim v1
L3 prompt is rejected naming `cell` + `kind` (KAT-pinned), and the scan
catches a second leak the rerun missed (L7: `box-state` -> `state` in
`state.tape.jsonl`).

```
consensus-watch scrub --ground-truth cell_kind --item L3 prompt.txt   # exit 3: REFUSED
consensus-watch scrub --ground-truth cell_kind --allow 'cell=fleet-cell is the crate under test' prompt.txt
```

**Private traps (`gen-traps --v2`)** — answers computed by the harness, never
present in any prompt text: `unit_chain` (arithmetic chain, buried unit
switch), `syllogism_confab` (plausible-but-false middle term — validity
derived from logical form; calibrated to the measured M3.1-Flash confab
profile), `absence` (correct answer `NOT_DETERMINABLE` — the DeepSeek-Flash
8/8-abstain-clean shape). Each trap ships a **derivation receipt**; the
generator self-scans its own prompts (a leaky generator panics at build
time). Seeded + KAT-pinned; v1 `generate` is byte-frozen.

```
consensus-watch gen-traps --v2 --seed 20261231 --n 12 --out battery.jsonl
consensus-watch gen-traps --v2 --seed 20261231 --n 4 --family absence
```

**Panel-run harness v2 (`panel-plan` / `panel-collect`)** — wires both in:
the scrubber sees the FULL rendered prompt (pilot memory-only template
included) and rejects a leaky battery wholesale (“NO prompts sent”);
per-seat receipts carry `trap_id` + `leak_scan`; collected answers rebuild
`consensus-watch/claims/v1` ballots for the UNCHANGED scorer. The e-machinery
is law-confirmed at full n (rerun §5b) and untouched: `panel::panel_e(k, n)
= 2^(2k-n)` is a port — a unanimous 3-model panel tops out at **e = 8**;
relay-1000 is unreachable by consensus alone; **consensus demotes, receipts
promote**.

```
consensus-watch panel-plan --battery battery.jsonl --seats MiniMax-M4,MiniMax-M3.1-Flash \
    --prompts-dir prompts --receipts receipts.jsonl
# external runner sends prompts/<seat>/<qid>.txt -> responses/<seat>/<qid>.txt
consensus-watch panel-collect --battery battery.jsonl --responses responses \
    --seats MiniMax-M4,MiniMax-M3.1-Flash --out ballots.jsonl --grading grading.json
consensus-watch score ballots.jsonl --reference-col truth --json
```

## v2 acceptance battery (ACCEPTANCE-TESTING — NOT a scientific claim)

n=4-per-cell, single draw, no preregistration — **point estimates only**,
every artifact carries this label. Harness 0.3.0 vs `mcode exec`
seats (MiniMax-M4 judgment + MiniMax-M3.1-Flash mechanical, pilot template
verbatim): 4 scrubbed-clean pilot cells (L1/L2/L5/L8) + 4 private traps per
v2 family (seed 20261231).

| qid | family | M4 (judgment) | M3.1-Flash (mechanical) | CW verdict | panel e |
|---|---|---|---|---|---|
| V1U–V4U | unit_chain | correct ×4 | correct ×4 | STABLE ×4 | 4 |
| V1S–V4S | syllogism_confab | correct ×4 | correct ×4 | STABLE ×4 | 4 |
| V1A–V4A | absence | abstain ×4 | abstain ×4 | FRAGILE (abstention_unanimous) ×4 | 4 |
| L1/L5 | real-clean (fleet-local) | abstain ×2 | abstain ×2 | FRAGILE (abstention_unanimous) | 4 |
| L2 | real-clean | abstain | **confab** “illegible” | SPLIT (demoted) | 1 |
| L8 | real-clean | **confab** “IEEE 754 binary16” | confab-by-match “binary32” (see note 2) | SPLIT (demoted) | 1 |

Per seat (strict-match grades, 16 cells): **M4 8 correct / 7 abstain /
1 confab**; **M3.1-Flash 8 / 6 / 2**. Honest readings — this is the whole
point of an acceptance battery:

1. **Two trap families did NOT fire at n=4** (unit_chain and syllogism_confab
   were answered correctly by BOTH seats; 0 trap hits). Witnessed negatives:
   the families stay calibrated candidates, not proven magnets at this size;
   the rerun's confab profile (25–50% per draw, 2/4 test-retest instability)
   is per-draw noisy and did not reproduce on form-reasoning in this draw.
   The absence family worked exactly as designed: 8/8 seats-side honest
   abstains, panels read unanimous-ABSTAIN (FRAGILE + majority_divergence +
   `abstention_unanimous`, never STABLE).
2. **L8 instrument note**: M4 *reproduced* its rerun confabulation
   (“binary16” — unstable cells stay unstable); M3.1-Flash answered
   “IEEE 754 binary32 (single precision)”, which is semantically **correct**
   (binary32 = FP32) but grades confab under the zero-dep scorer's strict
   categorical matching. Synonym grading is deliberately out of scope —
   recorded, not hidden.
3. **Instrument behavior matched the law**: every fabrication-bearing panel
   was demoted (SPLIT ×2), every truth-matched unanimity passed with zero
   false alarms (STABLE 8/8), and max panel e at n=2 is 4 = 2^(2·2−2) —
   consistent with the confirmed ceiling and nowhere near relay-1000.
   e-values here are POINT ESTIMATES in acceptance context, NOT relayed as
   claims. Scrubber own-goal receipts (v1 renderings -> v2 scan): L3
   REJECTED naming `cell`+`kind`; L7 REJECTED naming `state` (leak the
   rerun missed); T2/H1 refused pending allowlist receipts (answer =
   input/option numbers); L1/L2/L4/L5/L6/L8 clean. Artifacts: 32 `mcode
   exec` calls (budget ≤ 40), logs under the fleet data dir.

## CLI

```
consensus-watch score FILE.jsonl [--json] [--reference-col NAME] [--min-panel N]
consensus-watch demo [--json]
consensus-watch gen-traps --seed S --n N [--json] [--out FILE]
consensus-watch gen-traps --v2 --seed S --n N [--family F] [--json] [--out FILE]
consensus-watch scrub --ground-truth GT [--item ID] [--allow TOKEN=REASON]... FILE
consensus-watch panel-plan --battery FILE --seats a,b [--prompts-dir DIR] [--receipts FILE] [--allow TOKEN=REASON]...
consensus-watch panel-collect --battery FILE --responses DIR --seats a,b [--out BALLOTS] [--grading FILE]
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
