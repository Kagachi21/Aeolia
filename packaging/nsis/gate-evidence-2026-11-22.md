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

## 4. Gate verdicts

| Check | Result |
| --- | --- |
| `build-installer.ps1 -SkipBuild` (full build) | exit 0; `[gate] phase A ... PASS`, `phase B ... PASS`, `stale_artifact_gate=pass` |
| `build-installer.ps1 -SkipBuild -Verify` | exit 0; revision/report/binary/installer markers, size, PE header and embedded payload all PASS |
| Stale **revision** fixture (temp dir, fake sha + wrong matrix hash) | exit 1: `STALE ARTIFACT BLOCKER: ... revision 1111... does not match d395ca...; matrix report sha256 ... does not match ...` |
| Wrong **binary hash** fixture (temp dir, revision/report correct, zeroed binary sha) | exit 1: `STALE ARTIFACT BLOCKER: ... binary sha256 0000... does not match freshly built 8850e9...` |

The gate checks the `LATEST.json` pointer **and every** `build-record-*.json`,
and compares each record's revision, matrix-report hash, binary hash and
installer byte hash against the current validated state before writing
anything. Stale evidence is therefore a release blocker, not an overwrite.

## 5. Verdict

**GREEN.** A real NSIS installer was built from the validated source revision,
its exact size/timestamp/SHA-256 and source/binary markers are recorded in
`build-record-d395ca39fd7b.json` + embedded `VALIDATION.json`, the stale-artifact
gate is proven to block contradictory evidence, and the manual side-by-side
update path is documented in `README.md`. No installer execution, no deploy, no
MSIX/Store identity, no changes to shader/source/runtime architecture.
