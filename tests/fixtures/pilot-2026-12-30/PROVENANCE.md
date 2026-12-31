# Fixture provenance — api-consensus-pilot-2026-12-30

Verbatim copies of the API-consensus pilot's real artifacts, used by the
0.2.0 acceptance tests (`tests/v020.rs`). Source: fleet lane
`lanes.api-consensus-pilot`, machine thor, 2026-12-30/31 AKST (quota-walled
3-model panel, 23/66 responses — see
`~/fleet-handoff/data/api-consensus-pilot-2026-12-30/RESULTS.md`).

| file | sha256 | note |
|---|---|---|
| `ballots.jsonl` | `c771799d3d11e167490a3ddeccad4cf7297c27b48831bbc10253d25bde07e085` | real ballots, `consensus-watch/claims/v1`, truth anchor column |
| `cw_report_010_recorded.json` | `343b7aa5bd5c70c6576aebbfe939ccc0c556c544c5d3fe1adf23f6136cfaf4d2` | recorded `consensus-watch 0.1.0` run: `score ballots.jsonl --json --reference-col truth` |

Not modified in any way; regenerate hashes with `sha256sum *`.
