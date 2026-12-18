# docs — index

| File | What it is |
|---|---|
| `plan.md` | **The design (final, closed form)** — three channels, one dispatcher, one repo; architecture; the three tasks; the feed engine; trust model; out of scope; open items. |
| `bake-off.md` | **Why Soar** — the S0.75 bake-off: capability pass/fail, coverage of the tool list, the remaining pantry gaps, the runtime check that has since passed (2026-12-18). |
| `status-sample.txt` | Sample `pantry status` report from the x86_64 workstation (2026-12-18) — Soar missing (shown as not installed), apt upgradable set, feeds stub. |

## Verification record

The live Soar check (BAKE-OFF §5) passed on 2026-12-18 in a throwaway `/tmp` prefix:
`soar sync`, `soar install ripgrep`, `soar install pinta`, a forced update failure that left
the previous version intact, and `soar remove` removing only its own links. Nothing was
written outside the prefix; the prefix was removed. (Recorded in `~/Apps/cleaning.md` on the
workstation.)
