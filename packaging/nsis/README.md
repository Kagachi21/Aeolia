# Aeolia Native (Parallel) — NSIS side-by-side installer

Issue #25, per ADR-0006 (unpacked NSIS, manual installer updates, parallel
rollout first). This directory builds an **isolated, side-by-side** native
build. It is deliberately **not** a deployment mechanism for the active app.

## What this installer does and does not do

| | |
| --- | --- |
| Install location | `%LOCALAPPDATA%\Programs\AeoliaNativeParallel` only |
| Start Menu entry | `Aeolia Native (Parallel)` |
| Registry writes | **none** (no uninstall key, no app registration, no file/protocol association) |
| MSIX / Store / package identity | **none required, none created** |
| Existing app | never uninstalled, replaced, upgraded, or associated with |
| Auto-replacement | **none** — updates are manual, by running a new installer |
| Uninstaller | removes only the parallel folder and its own Start Menu shortcut |

The installer writes no `AppxManifest`, sets no `AppUserModelID`, and never
touches the existing app's files, registry keys or shortcuts. The two builds
coexist so they can be compared directly.

## Validated artifact (built 2026-11-22, not installed by this ticket)

| Marker | Value |
| --- | --- |
| Source revision | `469d5d30c96820b1d34978709a2356980db40050` (`469d5d3`) |
| Installer | `AeoliaNative-469d5d3.exe` |
| Installer SHA-256 | `6e5b8e3411b59c6c0228371230c550ae192e371bcf8fed279152e08e514ff4da` |
| Installer size / UTC | `2484934` bytes / `2026-11-22T01:11:47Z` |
| Binary (embedded) | `AeoliaNative.exe` — SHA-256 `98789a2b05f17121dafbaeaeb2d2778cec0ab5805310753e9cb88bf033ec8d6c`, `8272384` bytes; PE subsystem `2` (GUI, no CMD window) |
| Embedded `VALIDATION.json` SHA-256 | `6b5875a0d4ff730c9122e3479eb55980a606827b0271e9729db3748b11110e6d` |
| Golden Matrix report SHA-256 | `228586a66b012bab96d29b0b5f0a5673de09780a00a2eab4680206c141d49164` (`native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md`) |
| Toolchain | `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`, `RUSTFLAGS="-C link-arg=/DEBUG:NONE"`, NSIS `v3.04` |

Authoritative machine-readable evidence: `build-record-469d5d3.json`
(all markers) and `LATEST.json` (active pointer). The same markers are embedded
in the installer as `VALIDATION.json`. See `gate-evidence-2026-11-22.md` and
`docs/native-glass-gui-launch-fix-2026-11-22.md` for the exact commands and
verdicts. The previous installer evidence is archived in
`archive/d395ca39fd7b/`.

## Manual install / update (no MSIX or Store identity needed)

### 1. Verify the SHA-256 before running anything

PowerShell:

```powershell
Get-FileHash -Algorithm SHA256 .\AeoliaNative-469d5d3.exe
```

Git Bash:

```bash
sha256sum AeoliaNative-469d5d3.exe
```

The result must equal the `installer.sha256` in `build-record-469d5d3.json`
(and `installer_sha256` in `LATEST.json`). If it differs, **do not run the
installer** — treat it as a tampered or stale artifact. Optionally confirm the
payload without installing:

```powershell
& "C:\Program Files\7-Zip\7z.exe" l .\AeoliaNative-469d5d3.exe VALIDATION.json
& "C:\Program Files\7-Zip\7z.exe" e -so .\AeoliaNative-469d5d3.exe VALIDATION.json
```

The extracted `VALIDATION.json` must hash to the value in the table above
(`embedded_validation_json.sha256` in the build record). This proves the
installer carries the validated binary's markers.

### 2. Install side by side

Run the verified installer. It installs only to
`%LOCALAPPDATA%\Programs\AeoliaNativeParallel` and creates the Start Menu
shortcut `Aeolia Native (Parallel)`. It does not replace or signal the
existing app. administrator rights are not required (`RequestExecutionLevel user`).

### 3. Launch and compare

Start **Aeolia Native (Parallel)** from the Start Menu, then start the existing
app the way you normally do. Both run at once. Compare clock/Pill content,
Expanded Mode, panels and behavior; the native build's parity gate is the
Golden Matrix report referenced above (content parity, not pixel parity —
ADR-0002/0004).

### 4. Update manually

There is no updater and no auto-replacement. To update: obtain a newly built,
revision-stamped installer, verify its SHA-256 against its build record, then
run it. It overwrites only the files in the parallel folder and its own
shortcut; the existing app is never touched. Keep the old installer/build
record only while you still want to roll back.

### 5. Remove only the parallel copy

Run `%LOCALAPPDATA%\Programs\AeoliaNativeParallel\Uninstall.exe`, or use
Settings → Apps → **Aeolia Native (Parallel)** → Uninstall. This removes only
the parallel folder and its Start Menu shortcut. The existing app is unchanged.

## Rebuilding (stale artifacts are release blockers)

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1 -SkipBuild -Verify
```

`build-installer.sh` is a Git Bash wrapper around the same PowerShell script.
The build uses `RUSTFLAGS="-C link-arg=/DEBUG:NONE"` and an isolated
`CARGO_TARGET_DIR` (`%TEMP%\aeolia-ticket25-target` by default); override with
`MAKENSIS_PATH`, `SEVENZIP_PATH` or `CARGO_TARGET_DIR` if needed. No repo build
config is changed and no shader source is edited.

`VALIDATED_SOURCE.json` pins the validated native source target (revision
`d395ca39fd7bfaf9b794c90f30268325ebbb2e0f`, native tree
`42296028ca20bbfa014f687ed47d0a2da3378c3f`, shader tree and matrix-report
hash). The gate compares evidence to **this pin, not to packaging HEAD** — a
packaging-only commit (such as the one that adds the installer) never makes a
correctly built installer look stale. It separately fails with
`VALIDATED SOURCE DRIFT` if the current `HEAD:native/aeolia-shell` or
`HEAD:shaders` tree no longer matches the pin.

Before building a **different** source revision, explicitly archive or remove
the prior `LATEST.json`, every `build-record-*.json` and every
`AeoliaNative-*.exe` for another revision, then update `VALIDATED_SOURCE.json`
to that revision's `git rev-parse <rev>:native/aeolia-shell` tree hash (and
shader/report hashes). The build script checks both the `LATEST.json` pointer
and **all** revision-stamped records: if any recorded revision, matrix-report
hash, binary hash or installer byte hash contradicts the pinned validated
state, it fails with `STALE ARTIFACT BLOCKER` instead of silently overwriting
evidence. `-Verify` performs the same checks without building, plus PE-header
and embedded-payload verification.

**The ticket build did not run the installer and did not deploy to the active
application.**
