# Native Glass — Release Readiness (single final delivery record)

Issue: Kagachi21/Aeolia#26 — "16 Release readiness". Ticket: `impl-ticket-16`.
Worktree: `D:/Project/Aeolia/_worktrees/ticket-26-release`, branch
`ticket/26-release-readiness`, clean at `c246a47` before and after verification.
Scope: documentation and verification only. **No deploy, no installer execution,
no replacement of the installed app, no issue closure, and no push were performed
by this ticket.** No HLSL, native source, installer bytes, or packaging script was
changed.

This is the single final delivery record: it pins the exact tested revision and
tree hashes, the gate commands and exit codes, the detected OS and smoke scope,
the exact artifact identity, the known issues, the rollout statement, and the
two-line verdict.

Post-record GUI launch fix: see
`docs/native-glass-gui-launch-fix-2026-11-22.md`. It supersedes only the launch
and installer artifact identity; parity, gates, known issues and rollout verdict
remain unchanged.

## 1. Exact tested revision and source tree

| Item | Exact value |
| --- | --- |
| `git rev-parse HEAD` | `c246a4707d2e5dcb5bca0dbe4105728af52a337e` (`c246a47`) |
| Working branch | `ticket/26-release-readiness` |
| `integration/native-glass` ref | `c246a4707d2e5dcb5bca0dbe4105728af52a337e` (same commit) |
| Validated native source pin (`VALIDATED_SOURCE.json`) | `d395ca39fd7bfaf9b794c90f30268325ebbb2e0f` (`d395ca39fd7b`) — source-neutral packaging commits after it (`fc021d0`, `c246a47`) do not change the native/shader trees |
| `git rev-parse HEAD:native/aeolia-shell` | `42296028ca20bbfa014f687ed47d0a2da3378c3f` |
| `git rev-parse HEAD:shaders` | `ae9fcefaa7ed4a5927b53bf95ccae07050d052cf` |

Both tree hashes equal the values pinned in `packaging/nsis/VALIDATED_SOURCE.json`,
so the `-Verify` gate reports no `VALIDATED SOURCE DRIFT`.

Ticket branch merge points on `integration/native-glass` (merge commit → source branch / subject):

| Ticket | Merge commit | Source branch / subject |
| --- | --- | --- |
| 11 | `436ae6b` | `ticket/11-native-shell` — native shell and clock Pill |
| 12 | `b39c388` | `ticket/12-golden-matrix` — Golden Matrix harness |
| 13 | `15f4750` | `ticket/13-expanded-mode` — Expanded Mode, Today, all-panels |
| 14 | `11f050a` | `ticket/14-settings-foundation` — Settings foundation |
| 15 | `8d659c6` | `ticket/15-settings-complete` — all 12 Settings pages |
| 16 | `8798d09` | `ticket/16-pill-content` — Pill content fidelity |
| 17 | `a635cbe` | `ticket/17-notifications` — notifications end to end |
| 18 | `369ba14` | `ticket/18-media` — media, lyrics, colors, adhan |
| 19 | `9828d97` | `ticket/19-utility-panels` — utility panels A |
| 20 | `84bf188` | `ticket/20-capture` — capture pipeline |
| 21 | `75ac79d` | `ticket/21-controls` — Controls and OS integration |
| 22 | `87f1955` | `ticket/22-external` — external extras |
| 23 | `b94c778` | `ticket/23-honest-stubs` — honest Deck and Calls stubs |
| 24 | `d395ca3` | `ticket/24-full-matrix` — full Golden Matrix coverage |
| 25 | `c246a47` | `ticket/25-nsis` — NSIS parallel rollout (final integration commit) |

Toolchain: `rustc 1.100.0 (0ef1bc386 2026-11-09)`,
`cargo 1.100.0 (3acc79c0c 2026-11-05)`,
`RUSTFLAGS="-C link-arg=/DEBUG:NONE"`,
`PATH=/c/Users/Lycaon/.cargo/bin:$PATH`,
`CARGO_TARGET_DIR=/tmp/aeolia-ticket26-target` (isolated, to avoid stale locks),
no `/STACK` flag, no repo build-config change.

## 2. Specification reference

| Reference | Repo path | Role |
| --- | --- | --- |
| Issue #10 — Native Content Parity spec | Expressed in-tree as the Golden Matrix contract in `native/aeolia-shell/README.md:150-168` ("the single evidence seam for Native Content Parity (issue #10, ADR-0004)", `README.md:152-153`), the fixture `native/aeolia-shell/fixtures/golden_matrix_pill.json`, and the parity report `native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md`. There is no separate standalone "issue #10 spec" file in this tree; this is the authoritative in-repo expression. | Acceptance matrix definition |
| ADR-0002 | `docs/adr/0002-native-content-parity.md` | Native content parity, not pixel parity |
| ADR-0004 | `docs/adr/0004-native-content-parity-evidence.md` | Golden Matrix is the single evidence seam |
| ADR-0005 | `docs/adr/0005-native-runtime-boundaries.md` | Runtime boundaries; HLSL build adapter; DirectComposition deferred |
| ADR-0006 | `docs/adr/0006-native-packaging-and-rollout.md` | Unpacked NSIS, manual updates, parallel rollout; Windows 10 1809+ / Windows 11 gate |
| ADR-0007 | `docs/adr/0007-clickthrough-and-geometry-oracle.md` | Click-through and geometry follow the working tree (Pill not click-through) |
| ADR-0001 / ADR-0003 | `docs/adr/0001-native-replacement.md`, `docs/adr/0003-supplied-hlsl-source-of-truth.md` | Background: native replacement boundary; supplied HLSL as glass source of truth (relevant to shader hashing in §5) |

**ADR-0009 does not exist in this repository.** The tree contains ADR-0001 through
ADR-0007 only (`docs/adr/`). The assignment referenced ADR-0009, but no such file
is present at `c246a47`; it was not invented and no content was attributed to it.
All ADRs actually used are listed above.

## 3. Gate results — exact commands and exit codes

All cargo gates were run from `native/aeolia-shell` with the environment in §1:

```
export PATH=/c/Users/Lycaon/.cargo/bin:$PATH
export RUSTFLAGS="-C link-arg=/DEBUG:NONE"
export CARGO_TARGET_DIR=/tmp/aeolia-ticket26-target
cd native/aeolia-shell
```

| Gate | Command | Exit | Evidence |
| --- | --- | --- | --- |
| Build | `cargo build` | **0** | `Finished dev profile`; `build.rs` source-hash gate passed (LF-normalized SHA-256 for all three shaders reported OK); 36 pre-existing `unused`/`unused BOOL` warnings only, no errors |
| Unit + negative proofs | `cargo test` | **0** | `test result: ok. 133 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` |
| Golden Matrix | `cargo run -- --matrix` | **0** | `[golden] schema=aeolia.golden-matrix.v1 fixture=embedded rows=126 passed=126 failed=0 ok=true` |
| Composition/self-test | `cargo run -- --self-test` | **0** | `[PASS] self-test complete` (4 Pill + 23 Pill-content + 6 transitions + 12 Settings + 12 notifications + 14 media + 15 utility + 12 capture + 9 Controls + 14 Extras + 2 honest stubs); `[PASS] ... Golden Matrix: exact strings, geometry and state outcomes (126 rows)`; dishonest-state and fabricated-success paths are rejected |

Installer gate — exact command (run with `powershell.exe` from the worktree root;
the script resolves its own paths via `$PSScriptRoot`):

```
powershell.exe -NoProfile -ExecutionPolicy Bypass -File packaging/nsis/build-installer.ps1 -Verify
```

Exit **0**. Output: pinned revision `d395ca39...` (packaging HEAD `c246a47...`),
native tree `42296028...` matches, shader path pinned, `[gate] phase A ... PASS`,
`[gate] phase B ... PASS`, `[verify] installer=AeoliaNative-d395ca39fd7b.exe
size=2485521 pe_mz=True`, 7-Zip reports `Type = Nsis`, `SubType = NSIS-3 Unicode`,
embedded `VALIDATION.json` entry listed (archive listing only, no install), and
`[verify] PASS: revision, hashes, sizes and PE header are consistent.`

Composition self-test: the native shell `--self-test` gate above passed fresh in
this session (exit 0). A **new interactive/render smoke was NOT run in this
session**: the live loop (`run_interactive()`) is an unbounded GUI message loop
with no frame-bounded CLI option (`src/main.rs:2399-2424`), and no usable
composited-screenshot capture exists on this host (see §6/known issues). The
honest render evidence is the advisory live-render log from ticket #24
(`native/aeolia-shell/artifacts/screenshots/advisory-live-render-log-2026-11-22.txt`),
captured on this same Windows 11 build 26100 host against the same native/shader
tree hashes: `driver=HARDWARE feature_level=0xb000 glass=COMPILED`, Pill frames
`glass=DRAWN d2d=DRAWN egui=SKIPPED ... Present(hr=0x00000000)`, swap chain resized
to 360x146, Expanded frames `egui=MOUNTED ... Present(hr=0x00000000)` on 15
consecutive frames. This log is advisory and is not a pixel gate.

## 4. Smoke verification and OS scope

Detected OS (read-only, `Get-CimInstance Win32_OperatingSystem` and
`HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion`):

| Field | Value |
| --- | --- |
| Caption | Microsoft Windows 11 IoT Enterprise LTSC |
| Version / BuildNumber | `10.0.26100` / `26100` |
| DisplayVersion | `24H2` |
| CurrentBuild.UBR | `26100.9974` |
| Architecture | 64-bit |
| Registry ProductName string | "Windows 10 IoT Enterprise LTSC 2024" — this is the LTSC SKU branding; the kernel/build `26100` is Windows 11 24H2, not Windows 10 1809 |

Result: **Windows 11 smoke — verified on this host.** All deterministic gates in
§3 ran to completion on Windows 11 build `26100.9974`, and the advisory live-render
log from #24 (same host, same tree) shows a real D3D11/D2D/egui render with
successful `Present`.

**Windows 10 1809+ (build 17763) smoke — NOT VERIFIED here.** No Windows 10 1809+
environment is available in this workspace, so no claim of Windows 10 coverage is
made. ADR-0006 names Windows 10 1809+ and Windows 11 as the initial gate; only the
Windows 11 half was exercised. This is a real, open AC gap (see §6) and is the
principal reason the all-AC verdict is not green.

## 5. Exact artifact identity

All hashes recomputed in this session from the committed tree / on-disk artifacts
and independently confirmed.

| Artifact | Exact value |
| --- | --- |
| Matrix report | `native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md` — SHA-256 `228586a66b012bab96d29b0b5f0a5673de09780a00a2eab4680206c141d49164` |
| Installer | `packaging/nsis/AeoliaNative-d395ca39fd7b.exe` — SHA-256 `1752ba8f3976c77a82213279e243b422d69253d8e49fe189a1f1e050c0650c4c`, size `2485521` bytes, UTC `2026-11-22T00:32:07Z` |
| Embedded `VALIDATION.json` | SHA-256 `f715eba50801ad0e874766524797b58d641b98206df2b0f0316467c4c2dc1972` (extracted from the installer with `7z e -so ... VALIDATION.json \| sha256sum`, no install) |
| Release binary | `AeoliaNative.exe` — SHA-256 `8850e9ab70cda6a207af25b10fcc9365f48b8a8eef46a67e82770e292e081dbd`, size `8272384` bytes |
| Shader source (LF-normalized, per ADR-0003/`build.rs`) | `shaders/LiquidGlassRefraction.hlsl` `5f696fd0bb33a18f35fa6c5d1bf2e55fbe219bb2956cd28d0c1bf21fdf77c9b3`; `shaders/GlassGPU.hlsl` `f47e9e091b7a0be6ee29d6f67b6a13a9e64a1f0f623ccfe3d77b52ad8bfd8f5b`; `shaders/CandyGlass.hlsli` `4679d73f6773e2335dc4942f33a7a49516555e80ae901f26cd2954a4428eb38e` |
| Generated D3D11 HLSL (build artifacts, unchanged) | `native/aeolia-shell/generated/glass_d3d11.hlsl` `27c304af9dc292ac06088022fc3974847693fad4768c9bf53883061d108167e1`; `.../glass_d3d11_candy.hlsl` `f979e97a4b398da8ed9cba6baaca29809afd5fdba1eb5b7c3f477a82bb2503f3` |
| NSIS | `v3.04`, `makensis.exe` at `C:\Users\Lycaon\AppData\Local\electron-builder\cache\nsis-3.0.4.1\nsis-3.0.4.1-w8az6\Bin\makensis.exe` |
| 7-Zip (payload inspection only) | `26.02 (x64)`, `C:\Program Files\7-Zip\7z.exe` |

Authoritative machine-readable evidence: `packaging/nsis/build-record-d395ca39fd7b.json`
(all markers, `stale_artifact_gate: pass`, `deployed_to_active_app: false`) and
`packaging/nsis/LATEST.json` (active pointer). The same markers are embedded in
the installer. Gate commands/verdicts: `packaging/nsis/gate-evidence-2026-11-22.md`.

Note on working-copy noise: running the gates caused `build.rs` to rewrite
`native/aeolia-shell/generated/SOURCE_HASHES.txt`, `glass_d3d11.hlsl` and
`glass_d3d11_candy.hlsl` with EOL-only (LF→CRLF) working-copy noise.
`git diff --word-diff=porcelain` on these files is empty, confirming no content
change. They are **excluded** from the commit. No shader or source file was edited.

## 6. Known issues (evidence, owner/status, severity)

Reused verbatim from the #24 parity report §8
(`native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md`), plus the
Windows 10 smoke gap established in §4 of this record. "Accepted NO-GO /
Deferred / Fixture-covered" means intentionally out of scope; "Open" means a real
limitation that remains. None are Critical/Important regressions introduced by
this release-readiness ticket.

| Issue | Evidence | Owner | Status | Severity |
| --- | --- | --- | --- | --- |
| Encoder/video NO-GO: no MP4/WebM encoder; no PNG sequence renamed as video | `src/capture.rs:69,491`; row `CAPTURE-RECORD-NOGO-008`; shell `README.md:391-393` | Native runtime / OS adapters | **Accepted NO-GO** | Accepted (not a regression) |
| Windows 10 1809+ smoke not verified | §4 of this record; ADR-0006 names the 1809+/Win11 gate; only Win11 `26100.9974` present | QA / release | **Open, unverified** | High for all-AC completeness; not a parity regression |
| OS DPI / rotation 125%/150% and rotated monitors not verified; matrix/self-test at `dpi_scale=1.0`, `rotation_deg=0` | `src/capture.rs:275`; #24 report §8; self-test `dpi=1.00` | Geometry / render host | **Open** — PMv2 multi-monitor and `WM_DPICHANGED` unverified here | Medium |
| SMTC / media title is window-title fixture only; no real media session or song position | `src/media.rs:50`; rows `MEDIA-TITLE-001`, `PILL-MEDIA-FALLBACK-018`; shell `README.md:372-378` | OS adapter (media) | **Open, out of scope**; honest fallback preserved | Low/Medium |
| Protected-content capture: GDI returns black for protected/DRM surfaces; live behavior not empirically validated | `src/capture.rs:66,533`; row `CAPTURE-PROTECTED-005`; #24 report §8 | Native runtime / QA | **Fixture-covered**; live behavior unvalidated | Medium |
| DDC/CI unsupported default; real Get/SetMonitorBrightness not exercised in gates | `src/controls.rs:103-110,531`; row `BRIGHTNESS-UNSUPPORTED-002` | OS adapter (display) | **Honest default** | Low |
| External fixture-only contracts: no live Open-Meteo/iCal HTTP, Downloads watcher, OS notification or device lock event | `src/extras.rs`; rows `EXTRAS-*`; shell `README.md:227-278,424-430` | External adapters | **Recorded contracts only** | Low |
| Screenshot capture unavailable (advisory only); render proven by log, no pixel gate | #24 report §6; `artifacts/screenshots/advisory-live-render-log-2026-11-22.txt` | QA | **Open, advisory**; no pixel gate by design (ADR-0002/0004) | Low |
| Hotkey open is a stub (`OpenSource::HotkeyStub`); no global hotkey registered | shell `README.md:383-386`; `src/app_state.rs` | OS integration | **Open, out of scope** | Low |
| DirectComposition deferred; HWND swap-chain baseline only | ADR-0005; shell `README.md:431-432` | Render host | **Deferred by design** | Low |
| Locale data gap: `id-ID` short months via explicit CLDR table, not full ICU | `src/clock.rs`; ADR-0002 locale gap | Clock/content | **Open, non-blocking**; default fixtures faithful (`Mei`, `Agu`, `Okt`) | Low |

No data was invented: every entry above is grounded in the #24 report §8 or in
the OS detection recorded in §4. Pixel parity was never in scope (ADR-0002/0004),
so no pixel-level claim is made.

## 7. Rollout statement

Per ADR-0006 and `packaging/nsis/README.md`: rollout remains **parallel only**.
The installer installs side-by-side to `%LOCALAPPDATA%\Programs\AeoliaNativeParallel`
with a Start Menu shortcut `Aeolia Native (Parallel)`. There is **no MSIX/Store
identity** (no `AppxManifest`, no `AppUserModelID`, no registry writes, no file
association). There is **no automatic replacement**: Electron/Tauri remains the
active path, updates are manual by running a new verified installer, and the
existing app is never uninstalled, upgraded, replaced, or signalled. **No deploy
was performed by this ticket** — the installer was neither run nor installed, and
the user's active application was not touched.

## 8. Final verdict

Native Content Parity: **GREEN**

All-AC completion: **NOT GREEN**

Rationale: parity is green because all four cargo gates, the installer `-Verify`
gate, and the deterministic composition self-test exit 0 on the exact pinned
revision and tree hashes, with all 126 Golden Matrix rows passing. All-AC
completion is not green because real acceptance gaps remain unverified or are
accepted out of scope: Windows 10 1809+ smoke was not verified (§4), DPI/rotation
125%/150% and rotated monitors were not verified, live SMTC/media-session and
protected-content capture behavior is unvalidated, external-service contracts are
fixture-only, no usable visual screenshot evidence exists, and the encoder/video
NO-GO, hotkey stub, DirectComposition deferral and id-ID CLDR locale gap remain
as recorded in §6. The two lines must not be blurred: parity green does not imply
full acceptance. Do not close issue #26 on the strength of this record alone.

## Delivery checklist (source branches, spec, matrix report, installer, hashes)

- Source branches: `ticket/11-native-shell` … `ticket/25-nsis`, merged into
  `integration/native-glass`, final integration commit `c246a47` (merge list §1).
- Spec: issue #10 as expressed in `native/aeolia-shell/README.md:150-168` +
  ADR-0002/0004/0005/0006/0007 (ADR-0009 referenced but absent — §2).
- Matrix report: `native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md`
  (SHA-256 `228586a6…1464`).
- Installer: `packaging/nsis/AeoliaNative-d395ca39fd7b.exe`
  (SHA-256 `1752ba8f…c4c`, `2485521` bytes).
- Hashes: full identity table in §5; build record
  `packaging/nsis/build-record-d395ca39fd7b.json`, pointer `packaging/nsis/LATEST.json`.
