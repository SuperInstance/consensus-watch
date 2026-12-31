# PROVENANCE

## What this crate productizes

`consensus-watch` ports the measured consensus-voting fragility detector of
**experiment #7 (cross-precision consensus voting)** into a zero-dependency
Rust library + CLI.

### Source experiment

* Report: `fleet-handoff/reports/consensus-voting.md` (672 lines), summarized in
  `fleet-handoff/reports/groundbreaking-experiments.md` §7.
* Implementation: **SuperInstance/thor-metal** `consensus-voting/` at commit
  **`d159d40`** ("consensus-voting: add report.md and publish-commit reference";
  detector landed in `0a827f1`). thor-metal is fleet-owned; MIT attribution
  applies.
* Data: `fleet-handoff/data/consensus-voting/` (certificates.json, 5,063 claims;
  detector_summary.csv; claim_class_fragility.csv; dissent_ranking.csv).

### Measured results (transcribed, cited in docs and the `experiment7_fixture_numbers` test)

| quantity | value |
|---|---|
| claims scored | 5,063 (9 classes x 6 precisions: fp64/fp32/fp8_e4m3/fp6_e2m3/fp6_e3m2/nvfp4) |
| detection of known flips | 100% (91/91 PH, 223/223 GEMM; e-value up-rounding 76/80 where anchor doesn't cross) |
| false alarms on robust controls | **0 / 3,899** |
| AUC (margin-ratio predictor of fragility) | 0.990 |
| **majority consensus wrong** (ph_identity battery) | **87.4%** (104/119 claims: consensus disagreed with the exact-Q anchor) |
| NVFP4-only flips invisible to leave-one-out | ~60% |
| dissent ranking | NVFP4 8.2% > E3M2 4.7% > E4M3 4.0% > E2M3 3.9% > FP64 > FP32 |
| GPU validation | CPU NVFP4 vote == real tensor-core GEMV: 2048/2048 sign, 2044/2044 order |

## Ported vs reconstructed (honesty section)

**Ported exactly** from `thor-metal/consensus-voting/assay.py` and
`detector_eval.py`:

* `majority()` — top vote value wins iff `count * 2 > n_voters`, else `"tie"`
  (assay.py `majority`).
* fragile rule — *fragile iff any vote differs from the anchor verdict*
  (assay.py `fragile_rule`, `disagreeing_precisions`).
* leave-one-out predictor — `any_dissent_in_remaining_panel` (detector_eval.py
  `lopo_rows`); the blind-spot warning fires when exactly one respondent
  deviates, because holding that respondent out erases all dissent. This is the
  mechanism behind the measured "NVFP4-only flips ~60% invisible to LOO".
* consensus-vs-anchor divergence — `consensus_agrees_with_anchor` /
  `majority_wrong_rate` (assay.py, detector_eval.py §1); surfaced here as
  `majority_divergence` per claim and `majority_divergence_rate` per set.
* set-level `set_fragility` = n_fragile / n_claims, the experiment's
  `fragile_rate` per claim class.

**Reconstructed** (generalizations not present in the experiment — marked here
for honesty):

* Continuous per-claim `fragility_score = n_dissent / n_voters`. The experiment
  used binary `fragile` labels plus a continuous `margin_ratio` AUC predictor
  that requires numeric decision margins; generic multi-model claims have no
  margin, so the dissent fraction is this crate's continuous stand-in.
* The verdict vocabulary STABLE / SPLIT / FRAGILE / LOO_BLIND_SPOT (the
  experiment emitted `fragile` + `consensus==tie` + LOPO tables).
* Generalization of "precision" to "respondent" and of numeric decision values
  to digest / int / float-with-tolerance / categorical claims.
* Tie handling without a reference: all voters counted as dissenting
  (fragility_score 1.0, verdict SPLIT).

The 5,063-claim corpus itself is **not replayed** by this crate (it is
GPU-bound); the `experiment7_fixture_numbers` test transcribes its measured
numbers and re-derives 104/119 = 0.874 and 105/119 = 0.882 from the published
per-class CSV.

## Relationship to fleet-evidence

consensus-watch 0.1.0 is **zero-dependency and does not link fleet-evidence**.
The `evidence_bridge` module emits JSON lines in fleet-evidence's `Measurement`
wire shape (`{"kind","subject","value","note"}`, see `fleet-evidence/src/tape.rs`)
so a 0.2.0 release can convert fragility counts into anytime-valid e-values on
hash-chained tapes (frontier-program.md P2: the honesty pipeline).

## Program context

This crate is **P2 of `fleet-handoff/reports/frontier-program.md`**: "every
quest PASS/FAIL carries an anytime-valid e-value; consensus-voting fragility
detector (experiment #7 ...) becomes a crate (`consensus-watch`) that scores
multi-model claims."

## 0.2.0 increment (API-consensus pilot)

The 0.2.0 semantics (`INSUFFICIENT_PANEL`, `abstention_unanimous`,
min-panel gating) and the trap generator were specified from the fleet's
**api-consensus-pilot-2026-12-30** run
(`fleet-handoff/data/api-consensus-pilot-2026-12-30/RESULTS.md`, §5
interpretation rules, §6.1 the zero-ballot STABLE instrument bug, §5 the
0/6 stale-public-traps measurement and the e = 8 panel ceiling).

* Acceptance fixture: `tests/fixtures/pilot-2026-12-30/` — verbatim copies
  of the pilot's `ballots.jsonl` and the recorded 0.1.0 `cw_report.json`
  (hashes in that directory's `PROVENANCE.md`). The pilot data is
  fleet-owned, quota-collected real model output; no values were edited.
* Trap batteries are **synthetic and generated** (SplitMix64 stream from
  the battery seed) — the embedded ground truths are construction-truth, as
  in the pilot's tier-2 items; nothing is transcribed from the public trap
  literature (which the pilot measured as stale: 0/6).
* 0.1.0 reproduction guarantee: the 0.1.0 test suite runs unmodified under
  0.2.0 and the pilot fixture re-scores field-for-field identically except
  the demoted verdicts the fix intends.
