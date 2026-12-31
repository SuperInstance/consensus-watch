# Changelog

All notable changes to `consensus-watch`.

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
