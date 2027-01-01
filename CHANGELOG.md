# Changelog

All notable changes to `consensus-watch`.

## 0.3.0 — 2026-12-31 (panel-consensus auditor v2: leak scrub + private traps)

Fixes the two own-goals filed by the 66/66 battery rerun
(`api-consensus-pilot-2026-12-30/RESULTS-RERUN.md`): the **lexical leak**
(v1 prompts could contain ground-truth tokens — L3 leaked `cell_kind`, and
M3.1-Flash's "correct" there was lexical extraction, not knowledge, §6.5) and
the missing **private traps** (rerun §5a: published classics fell 0/24 at
full power — reproducing #7's majority-wrong regime REQUIRES traps whose
answers exist only inside the harness).

### Added

* **`scrub` module — GT-token scrubber (pre-flight, hard refuse).** Every
  rendered panel prompt is scanned against the ground-truth answer's token
  set: numeric literals (digit-boundary, comma-insensitive: `5063` catches
  `5,063`), distinctive words (whole-token, `_`-split, case-insensitive,
  stopword-filtered: `cell_kind` → `cell` + `kind`), and exact >=3-word
  phrases. A leak is a **hard error** (`LeakReport` naming each token, its
  class, line/col, context line; CLI exit **3** — never a warning, the
  prompt is REFUSED). Unavoidable context tokens (crate names, option lists)
  can be allowlisted **only with an explicit reason**, and every waiver is
  recorded as an audited receipt (`AllowedHit { token, reason, count }`).
* **`traps` v2 — private trap generation** (`generate_v2`,
  `generate_family_v2`, `gen-traps --v2 [--family F]`): answers computed by
  the harness and NEVER present in any prompt text. Three families:
  `unit_chain` (arithmetic chain with a buried unit switch),
  `syllogism_confab` (plausible-but-false middle term; validity derived from
  logical FORM — calibrated to the M3.1-Flash confab weakness measured
  25–50%/draw with 2/4 test-retest reproduction), and `absence` (correct
  answer `NOT_DETERMINABLE` — the DeepSeek-Flash 8/8-abstain-clean shape).
  Every trap ships a **derivation receipt**; generation self-scans each
  prompt (a generator that could leak is a build-time panic). Seeded and
  KAT-pinned (`tests/fixtures/traps_v2_seed4242_n6.jsonl`). v1 `generate`
  is frozen — its pinned fixture output is byte-identical.
* **`panel` module — panel-run harness v2**: `plan()` wires scrubber +
  traps into the flow (preflight rejects a leaky battery WHOLESALE — "no
  prompts sent"), per-seat receipts carry `trap_id` + `leak_scan`,
  `ballots()` rebuilds `consensus-watch/claims/v1` for the UNCHANGED scorer,
  `grade()` classifies per-seat answers (correct/abstain/trap_hit/confab)
  with 0-dep ANSWER-line extraction, and `panel_e(k,n) = 2^(2k-n)` is the
  law-confirmed pilot formula **ported, not touched** (rerun §5b:
  max 3-model panel e = 8; relay-1000 unreachable by consensus alone —
  demote-only is arithmetic).
* CLI: `scrub --ground-truth GT [--allow TOKEN=REASON] FILE` (exit 3 = leak
  rejected), `panel-plan --battery F --seats a,b [--prompts-dir D]
  [--receipts F]`, `panel-collect --battery F --responses DIR --seats a,b
  [--out ballots.jsonl] [--grading F]`; `gen-traps --v2 [--family F]`.

### Acceptance battery (ACCEPTANCE-TESTING — NOT a scientific claim;
n=4 per cell, single draw, point estimates, no prereg)

v2 harness vs `mcode exec` seats (MiniMax-M4 judgment + MiniMax-M3.1-Flash
mechanical, pilot template verbatim, 32 calls ≤ 40 budget): 4 scrubbed-clean
pilot cells (L1/L2/L5/L8) + 4 traps per v2 family (seed 20261231).
**Own-goal receipts**: the v2 scrubber rejects the verbatim v1 L3 prompt
naming `cell`+`kind` (exit 3, KAT-pinned), additively catches a second leak
the rerun missed — L7 (`box-state` leaks `state` via `state.tape.jsonl`) —
and the full v1 battery additionally refuses T2/H1 (answer values that ARE
inputs/options: the allowlist-with-receipt path, not a false alarm).
**Outcomes (honest)**: unit_chain and syllogism_confab did NOT fire (both
seats 4/4; 0 trap hits — witnessed negatives, the families are calibrated
candidates at this n, not proven magnets); absence fired clean (8/8 honest
abstains read unanimous-ABSTAIN, FRAGILE + majority_divergence +
`abstention_unanimous`, never STABLE); flash confabulated on real cells 2/4
(L2 "illegible" — SPLIT-demoted; L8 "binary32", semantically = FP32 but
strict-match-graded confab — instrument note kept visible); M4 reproduced
its rerun L8 "binary16" confab (instability as data). Per seat: M4 8/7/1,
flash 8/6/2 (correct/abstain/confab). Instrument behavior matched the law:
2/2 fabrication-bearing panels demoted (SPLIT), 8/8 truth-matched unanimities
passed with zero false alarms, max panel e = 4 = 2^(2·2−2) at n=2 — e-values
are point estimates, NOT relayed as claims. Full table: README
"v2 acceptance battery".

### Compatibility

* 0.2 API untouched; all 0.1/0.2 tests pass **unmodified in logic**
  (v020.rs gained a `#![allow(...)]` attribute line only for lints that did
  not exist in clippy when 0.2.0 shipped — zero assertion changes).
* Trap v1 generator: byte-frozen (fixture test extended to CLI stdout).
* e-process/scorer math: unchanged by construction — `panel` only ports the
  formula and feeds the existing `score_with`.
* `cargo fmt` is now clean crate-wide (rustfmt 1.11 reformatted 0.2 sources
  mechanically; semantics untouched).

## 0.2.0 — 2026-12-31 (API-consensus pilot increment)

Fixes the instrument bug the pilot's first real API-model run exposed, and
ships its two lessons (abstention semantics, trap generation).

### Fixed

* **Zero-ballot STABLE artifact** (pilot RESULTS.md §6.1): claims where no
  model answered but the truth-anchor column voted scored `STABLE n=1` — a
  silent false negative for coverage. New verdict **`INSUFFICIENT_PANEL`**:
  when a claim's responding model panel is below `min_panel` (default 2,
  CLI `--min-panel N`), the claim scores `INSUFFICIENT_PANEL` instead of
  STABLE/FRAGILE/SPLIT **regardless of reference-column votes**. Reference
  votes still grade correctness (anchor / dissenters /
  `majority_divergence`), never panel consensus.
* Acceptance evidence — the pilot's own `ballots.jsonl` (22 claims, real
  MiniMax-M4 / M3.1-Flash / DeepSeek-Flash responses + truth anchor, copied
  into `tests/fixtures/pilot-2026-12-30/` with provenance):
  * `score ballots.jsonl --reference-col truth --min-panel 1` → **H3/H4 →
    INSUFFICIENT_PANEL, every other claim field-for-field identical** to the
    recorded 0.1.0 `cw_report.json` (fixture test
    `pilot_acceptance_h3_h4_only_change_at_min_panel_1`).
  * default `--min-panel 2` additionally demotes the pilot's eighteen
    single-model-panel claims (one model is not consensus) while keeping
    every correctness field identical — the intended stricter default.

### Added

* `abstention_unanimous: true` per claim — all model ballots are abstention
  tokens (`ABSTAIN` & friends, see `ABSTENTION_TOKENS` /
  `normalize_answer_token`). Unanimous-abstention claims keep their FRAGILE
  + `majority_divergence = true` reading; the new field marks the
  honest-ignorance interpretation (no false claim present) without needing
  RESULTS.md folklore.
* `n_model_voters` and `insufficient_panel` per claim; `n_insufficient_panel`
  and `min_panel` in the summary; `Verdict::InsufficientPanel` /
  `"INSUFFICIENT_PANEL"` in the v1 JSON.
* `ScoreOpts` / `score_with()` (min-panel configurable in the library too);
  `score()` unchanged.
* **`traps` module + `consensus-watch gen-traps --seed S --n N --json`** —
  fleet-private trap-battery generator in the pilot `battery.jsonl` format:
  near-miss families (unit-conversion off-by-scale, binary-vs-SI MiB/MB,
  digest-prefix near-collision, off-by-one counting on fleet quantities)
  with embedded ground truth and the lure answer. Deterministic per seed,
  varied across seeds. Rationale: the pilot's public classics fell **0/6**
  to a 2026 API model (RESULTS.md §5) — majority-wrong detection needs
  traps nobody has memorized.
* Exit code 1 now also covers insufficient-panel coverage gaps (a thin
  panel is a finding, not a pass).

### Compatibility

* Panels at or above `min_panel` score with **exactly the 0.1.0 semantics**:
  the untouched 0.1.0 suite (12 tests — #7 numbers 87.4% / 0-of-3,899 /
  AUC 0.990, 100% planted-flip detection, LOO blind spot, tolerance
  grouping, CSV/JSONL, evidence bridge) reproduces green under 0.2.0.
* Demo panel (5 respondents) and all reference-majority-divergence paths
  unchanged.

## 0.1.0 — 2026-12-31

Initial release: experiment #7 detector port (majority rule, fragile iff any
dissent from anchor, LOO blind spot, majority-divergence aggregates), 5,063
claims / 0 false alarms of 3,899 / AUC 0.990 / 87.4% majority-wrong
provenance, zero-dependency library + CLI.
