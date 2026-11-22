# NSIS parallel rollout — build and gate evidence (2026-11-22)

Issue #25 / ADR-0006. Worktree `D:/Project/Aeolia/_worktrees/ticket-25-nsis`,
branch `ticket/25-nsis`, clean at `d395ca39fd7bfaf9b794c90f30268325ebbb2e0f`
before and after the build. **No installer was run and no deploy was performed.**

## 1. Read-only tool discovery

`makensis` was not on PATH and no Program Files NSIS directory existed, but a
complete NSIS 3.04 was found in electron-builder's local cache (no install, no
network, no package manager used):

| Tool | Path | Version |
| --- | --- | --- |
| makensis.exe | `C:\Users\Lycaon\AppData\Local\electron-builder\cache\nsis-3.0.4.1\nsis-3.0.4.1-w8az6\Bin\makensis.exe` | `v3.04` (`makensis.exe -VERSION`) |
| 7z.exe (full, NSIS-capable) | `C:\Program Files\7-Zip\7z.exe` | `26.02 (x64)` |

The cache NSIS has `Include/MUI2.nsh`, `Plugins/`, `Stubs/` (13 stubs). The
standalone `7za.exe` bundled with electron-builder **cannot** decode NSIS
archives (`Cannot open the file as archive` / `Unsupported archive type`), so
`Find-SevenZip` in `build-installer.ps1` prefers the full `7z.exe`.

## 2. Validated build

```
REV=d395ca39fd7bfaf9b794c90f30268325ebbb2e0f
RUSTC=rustc 1.100.0 (0ef1bc386 2026-11-09)
CARGO=cargo 1.100.0 (3acc79c0c 2026-11-05)
RUSTFLAGS=-C link-arg=/DEBUG:NONE
CARGO_TARGET_DIR=/tmp/aeolia-ticket25-target   (= C:\Users\Lycaon\AppData\Local\Temp\aeolia-ticket25-target)
cargo build --release --manifest-path native/aeolia-shell/Cargo.toml
```

Exit 0 (`Finished release profile`; only pre-existing `unused BOOL` warnings).
`build.rs` source-hash gate passed and fxc compiled base + Candy DXBC. No
shader/source architecture change; no new repo-wide build flag; no `/STACK`.

| Marker | Value |
| --- | --- |
| Binary | `aeolia-shell.exe`, `8272384` bytes |
| Binary SHA-256 | `8850e9ab70cda6a207af25b10fcc9365f48b8a8eef46a67e82770e292e081dbd` |
| Matrix report SHA-256 | `228586a66b012bab96d29b0b5f0a5673de09780a00a2eab4680206c141d49164` |

Generated `native/aeolia-shell/generated/*` and `SOURCE_HASHES.txt` showed the
known EOL-only noise and were **not staged**.

## 3. Installer build and integrity

Command (authoritative, with the committed script):

```
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1 -SkipBuild
```

| Marker | Value |
| --- | --- |
| Installer | `AeoliaNative-d395ca39fd7b.exe` |
| Installer SHA-256 | `1752ba8f3976c77a82213279e243b422d69253d8e49fe189a1f1e050c0650c4c` |
| Installer size | `2485521` bytes |
| Installer UTC timestamp | `2026-11-22T00:32:07Z` |
| PE header | `MZ` (`pe_mz=true`); 7-Zip reports `Type = Nsis`, `SubType = NSIS-3 Unicode` |
| NSIS | `v3.04`, path in §1 |
| Embedded `VALIDATION.json` SHA-256 | `f715eba50801ad0e874766524797b58d641b98206df2b0f0316467c4c2dc1972` |

`-SkipBuild` reuses the exact binary from §2 (the script also supports a full
rebuild without the flag). The installer embeds `AeoliaNative.exe` (the binary
above) and `VALIDATION.json`, plus a Start Menu shortcut named exactly
`Aeolia Native (Parallel)` and an uninstaller limited to the parallel folder.
No registry writes, file associations, MSIX/Store identity, or app replacement.

Payload inspection **without installing**:

```
7z l .\AeoliaNative-d395ca39fd7b.exe VALIDATION.json
7z e -so .\AeoliaNative-d395ca39fd7b.exe VALIDATION.json | sha256sum
```

The extracted bytes hash to
`f715eba50801ad0e874766524797b58d641b98206df2b0f0316467c4c2dc1972`, equal to
both the staged file and `embedded_validation_json.sha256` in the build record.
That record plus the in-payload `VALIDATION.json` are the source/binary markers
proving the installer carries the validated build (`VALIDATION.json` contains
source revision, short revision, binary hash/size, matrix-report hash, UTC
build timestamp and toolchain).

## 4. Pinned validated-source target (self-reference fix)

The first gate implementation used `git rev-parse HEAD` as the validated
revision, which was self-referential: after the packaging commit advanced HEAD
from `d395ca3` to `59c9810`, `-Verify` falsely reported the correct installer as
stale. Fixed by pinning the target in `VALIDATED_SOURCE.json` (committed alongside
the scripts):

| Pinned field | Value |
| --- | --- |
| `source_revision` | `d395ca39fd7bfaf9b794c90f30268325ebbb2e0f` |
| `native_tree_path` / `native_tree_hash` | `native/aeolia-shell` / `42296028ca20bbfa014f687ed47d0a2da3378c3f` |
| `shader_tree_path` / `shader_tree_hash` | `shaders` / `ae9fcefaa7ed4a5927b53bf95ccae07050d052cf` |
| `matrix_report_sha256` | `228586a66b012bab96d29b0b5f0a5673de09780a00a2eab4680206c141d49164` |

`git rev-parse HEAD:native/aeolia-shell` is identical (`42296028…`) at
`d395ca3` and at packaging HEAD `59c9810`, confirming the packaging commit is
source-neutral. `-Verify` compares evidence to the pin, not to packaging HEAD,
and separately fails with `VALIDATED SOURCE DRIFT` if the current native or
shader tree no longer matches the pin. No installer rebuild was needed: only
gate logic changed, the binary/installer bytes are unchanged.

## 5. Gate verdicts

| Check | Result |
| --- | --- |
| `build-installer.ps1 -SkipBuild -Verify` from committed tree (`HEAD=59c9810`) | exit 0; pinned revision `d395ca3`, native tree `42296028…` matches; phases A and B PASS; PE + embedded payload PASS |
| Stale **revision** fixture (temp dir, fake sha + wrong matrix hash) | exit 1: `STALE ARTIFACT BLOCKER: ... revision 1111... does not match d395ca...; matrix report sha256 ... does not match ...` |
| Wrong **matrix-report hash** fixture (revision/binary correct, zeroed report hash) | exit 1: `STALE ARTIFACT BLOCKER: ... matrix report sha256 0000... does not match 228586a6...` |
| Wrong **binary hash** fixture (revision/report correct, zeroed binary sha) | exit 1: `STALE ARTIFACT BLOCKER: ... binary sha256 0000... does not match freshly built 8850e9...` |
| Native **source drift** (`-CurrentNativeTreeHash 0000…`) | exit 1: `VALIDATED SOURCE DRIFT: current HEAD:native/aeolia-shell tree 0000... does not match pinned validated tree 42296028...` |

The gate checks the `LATEST.json` pointer **and every** `build-record-*.json`,
and compares each record's revision, matrix-report hash, binary hash and
installer byte hash against the pinned validated state before writing anything.
Stale evidence is therefore a release blocker, not an overwrite; packaging-only
commits are explicitly not.

## 6. Verdict

**GREEN.** A real NSIS installer was built from the validated source revision,
its exact size/timestamp/SHA-256 and source/binary markers are recorded in
`build-record-d395ca39fd7b.json` + embedded `VALIDATION.json`, the stale-artifact
gate is proven to block contradictory evidence, and the manual side-by-side
update path is documented in `README.md`. No installer execution, no deploy, no
MSIX/Store identity, no changes to shader/source/runtime architecture.

## 7. Revalidation after GUI-subsystem fix (2026-11-22)

Sections 1–6 describe the original `d395ca3` installer. After the launch fix,
the validated source target moved to
`469d5d30c96820b1d34978709a2356980db40050` with native tree
`d8a2f8cf5b7eb42293edbee76848ea5c39dfc06f`; shader tree and Golden Matrix
report hash are unchanged. Previous installer evidence was archived under
`archive/d395ca39fd7b/` rather than overwritten.

| Marker | Value |
| --- | --- |
| Release binary | SHA-256 `98789a2b05f17121dafbaeaeb2d2778cec0ab5805310753e9cb88bf033ec8d6c`, `8272384` bytes, PE subsystem `2` (GUI) |
| Installer | `AeoliaNative-469d5d3.exe`, SHA-256 `6e5b8e3411b59c6c0228371230c550ae192e371bcf8fed279152e08e514ff4da`, `2484934` bytes |
| Embedded `VALIDATION.json` | SHA-256 `6b5875a0d4ff730c9122e3479eb55980a606827b0271e9729db3748b11110e6d` |
| Build record | `build-record-469d5d3.json`; `LATEST.json` points to it |
| Gate | `build-installer.ps1 -Verify` exit 0; phases A/B PASS; embedded binary also PE subsystem `2` |

All four native gates were re-run at the fixed revision and remained green:
`cargo build`, `cargo test` (133 passed), `cargo run -- --matrix` (126/126), and
`cargo run -- --self-test`. The installer was again **not executed** and no
deploy was performed. See `docs/native-glass-gui-launch-fix-2026-11-22.md`.

## 8. Re-pin and rebuild after native source change (aefa2a2, 2026-11-22)

Commit `aefa2a28b365d4df8d67b12dee4893d3d23b3f26` changed
`native/aeolia-shell` (advisory D3D11 screenshot, deterministic DPI/rotation
matrix and honest OS diagnostics), so the `469d5d3` pin was stale. Work was
done in the main worktree `D:/Project/Aeolia/dynamic-island` on branch
`integration/native-glass` at that commit. Unrelated uncommitted QA/generated
files were left untouched and unstaged.

Before changing the pin, all prior `469d5d3` evidence was archived under
`packaging/nsis/archive/469d5d3/` (`LATEST.json`,
`build-record-469d5d3.json`, `AeoliaNative-469d5d3.exe` and a copy of this
evidence file). Nothing was deleted.

### 8.1 Pinned validated source

| Pinned field | Value |
| --- | --- |
| `source_revision` | `aefa2a28b365d4df8d67b12dee4893d3d23b3f26` |
| `source_revision_short` | `aefa2a2` |
| `native_tree_path` / `native_tree_hash` | `native/aeolia-shell` / `e9dbe8cacaee46fee90e05c22814c6fbce3b2a94` |
| `shader_tree_path` / `shader_tree_hash` | `shaders` / `ae9fcefaa7ed4a5927b53bf95ccae07050d052cf` (unchanged) |
| `matrix_report_path` | `native/aeolia-shell/reports/golden-matrix-full-2026-11-22.md` (unchanged commit) |
| `matrix_report_sha256` | `228586a66b012bab96d29b0b5f0a5673de09780a00a2eab4680206c141d49164` |

`matrix_report_sha256` is the byte hash of the checked-out report file that
the build gate actually reads. With `core.autocrlf=true` this worktree file has
CRLF line endings (138 CR bytes) and hashes to `228586a6…`; the committed git
blob is LF-normalized and hashes to `b3d64900…`. The file is clean in git and
unchanged between `469d5d3` and `aefa2a2`, so the report hash itself did not
change. `VALIDATED_SOURCE.json` records this explicitly.

### 8.2 Authoritative build

```
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1
```

(with `D:/Project/Aeolia/dynamic-island/packaging/nsis` as the script
directory; the build script resolves the repo root itself). Exit 0.

The script reported: pin revision and native tree match
`git rev-parse aefa2a2:native/aeolia-shell`, shader tree matches, report hash
matches, phase A PASS (no prior records after archiving), `cargo build
--release` finished with only pre-existing warnings, `build.rs` shader source
gate passed with FXC compiling base + Candy DXBC, phase B PASS, NSIS `v3.04`
compiled `AeoliaNative-aefa2a2.exe`. No shader source or repo build config was
edited; generated HLSL/`SOURCE_HASHES.txt` EOL noise was not staged.

| Marker | Value |
| --- | --- |
| Release binary | SHA-256 `2e2a50ec68603bda48ce6f9a8f1b3e4e22993cbc015840e2d8668cd3eecae008`, `8337408` bytes |
| Installer | `AeoliaNative-aefa2a2.exe`, SHA-256 `2e99609945bc2ea1e5dd2df5d5e3f04eeff8bdff2a0b604513d95fc12abe59a0`, `2496096` bytes, `2026-11-22T08:40:15Z` |
| Installer type | PE/MZ; 7-Zip `Type = Nsis`, `SubType = NSIS-3 Unicode` |
| Embedded `VALIDATION.json` | SHA-256 `f85d87855dd3fc7d84de35bd798b0c1aef670feec48bd905e5f616da29f64a88`, `1275` bytes |
| Build record / pointer | `build-record-aefa2a2.json`; `LATEST.json` points to that record and to the `aefa2a2` installer |

### 8.3 Gate and payload verification

```
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build-installer.ps1 -SkipBuild -Verify
```

Exit code `0`. Output: pin/native tree/report OK, phase A PASS (1 record),
binary hash `2e2a50ec…` / `8337408` bytes, phase B PASS, installer
`AeoliaNative-aefa2a2.exe` size `2496096`, `pe_mz=True`, 7-Zip lists the
embedded `VALIDATION.json`, and `[verify] PASS`.

Independent payload inspection **without installing** (7-Zip extract to a temp
directory outside the repo):

| Check | Result |
| --- | --- |
| Embedded `AeoliaNative.exe` | `8337408` bytes; SHA-256 `2e2a50ec68603bda48ce6f9a8f1b3e4e22993cbc015840e2d8668cd3eecae008` (matches build record and staged release binary) |
| Embedded PE header | `pe_sig=0x00004550`, `machine=0x8664`, `magic=0x20B` (PE32+), subsystem field at optional-header offset read as `2` (GUI, no CMD window) |
| Embedded `VALIDATION.json` | `1275` bytes; SHA-256 `f85d87855dd3fc7d84de35bd798b0c1aef670feec48bd905e5f616da29f64a88` (matches build record); contents carry the `aefa2a2` revision, binary hash/size, report hash and toolchain |

Tooling note: the Bash tool refused to invoke `powershell.exe` with the message
`Command blocked for security: Invoking PowerShell from Bash bypasses PowerShell
security checks; use the PowerShell tool instead`; the PowerShell tool was used
for both build and verify. After the build's full success output, that tool also
printed `命令被安全策略拦截，但 Sandbox 未返回具体资源，无法安全重试。请调整安全规则后重试。
Do NOT retry this command or attempt equivalent alternatives.` No command was
retried after that message; the build artifacts were independently checked and
the `-SkipBuild -Verify` gate subsequently exited 0.

### 8.4 Verdict

**GREEN.** The re-pinned installer is backed by the validated `aefa2a2` native
source, the stale evidence is archived rather than deleted, the authoritative
build and `-SkipBuild -Verify` gate passed, and the embedded binary is GUI
subsystem 2 with matching hashes. The installer was **not executed**, no
installer run or deployment to the active app was performed, and the parallel,
side-by-side/no-MSIX/no-registry design is unchanged.
