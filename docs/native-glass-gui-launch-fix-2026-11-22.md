# Native Glass — GUI launch fix addendum (2026-11-22)

This addendum supersedes only the launch/artifact details of
`docs/native-glass-release-readiness-2026-11-22.md`. The parity, gate, known-issue
and rollout verdicts in that record remain unchanged.

## Problem

Launching the native binary from Explorer or the Start Menu opened a CMD window
first. The binary was a PE **console** subsystem executable even though it also
created the island HWND. Gate commands (`--matrix`, `--self-test`) appeared to be
the only visible result, so the app looked like “just CMD”.

## Root cause and fix

- Root cause: `native/aeolia-shell/src/main.rs` had no `windows_subsystem`
  attribute, so Windows allocated a console for every launch.
- Fix: added `#![windows_subsystem = "windows"]` at `src/main.rs:1`.
- README now states that Explorer/Start Menu launches open the island directly
  and that gate commands still print when invoked from a terminal.

No content, geometry, shader, state-owner, panel or adapter logic changed.

## Verification

| Check | Result |
| --- | --- |
| `cargo build`, `cargo test`, `cargo run -- --matrix`, `cargo run -- --self-test` | all exit 0; 133 tests; 126/126 Golden Matrix rows |
| `cargo run -- --matrix --json` | stdout remains valid JSON; `ok: true` |
| PE subsystem of release binary | `2` = GUI (not `3` = console) |
| PE subsystem of binary embedded in the installer | `2` = GUI |
| Installer gate `build-installer.ps1 -Verify` | exit 0; phases A/B PASS |
| Installer execution / deploy | not performed |

## Revalidated artifacts

| Marker | Value |
| --- | --- |
| Source revision | `469d5d30c96820b1d34978709a2356980db40050` (`469d5d3`) |
| Native tree hash | `d8a2f8cf5b7eb42293edbee76848ea5c39dfc06f` |
| Shader tree hash | `ae9fcefaa7ed4a5927b53bf95ccae07050d052cf` |
| Release binary SHA-256 | `98789a2b05f17121dafbaeaeb2d2778cec0ab5805310753e9cb88bf033ec8d6c` |
| Installer | `AeoliaNative-469d5d3.exe` |
| Installer SHA-256 | `6e5b8e3411b59c6c0228371230c550ae192e371bcf8fed279152e08e514ff4da` |
| Installer size | `2484934` bytes |
| Embedded `VALIDATION.json` SHA-256 | `6b5875a0d4ff730c9122e3479eb55980a606827b0271e9729db3748b11110e6d` |
| Golden Matrix report SHA-256 | `228586a66b012bab96d29b0b5f0a5673de09780a00a2eab4680206c141d49164` |

The previous installer evidence was archived at
`packaging/nsis/archive/d395ca39fd7b/` instead of being silently overwritten.

## Verdict after this fix

- GUI launch without CMD: **fixed and verified**
- Native Content Parity: **GREEN** (unchanged)
- All-AC completion: **NOT GREEN** (unchanged; remaining gaps tracked in issue #27)
- Rollout: **parallel only; no deploy**
