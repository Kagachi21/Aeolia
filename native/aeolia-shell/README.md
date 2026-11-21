# aeolia-shell — native shell and clock Pill (issue #11)

Production native Windows app skeleton for the Dynamic Island migration. This
is **not** the throwaway composition prototype: module names describe the real
runtime, and the self-test is kept so QA can verify without a human or a
visible window.

## Run commands

From `D:/Project/Aeolia/_worktrees/ticket-11-native-shell/native/aeolia-shell`
(Rust is at `C:/Users/Lycaon/.cargo/bin`; prefix `export PATH="/c/Users/Lycaon/.cargo/bin:$PATH"`
if `cargo` is not on PATH):

```bash
cargo build                       # runs the shader adapter + hash gate
cargo test                        # 18 unit tests (geometry, clock, AppState, Golden Matrix)
cargo run -- --self-test          # deterministic Pill self-test; exits 0 on success
cargo run -- --self-test --frames 2
cargo run                         # live Pill: visible topmost HWND, 1 s clock timer, message loop
```

No Electron, WebView2, or Tauri crate is a dependency. The interactive path is
a plain Win32 `GetMessageW` loop; it can be closed by the window close button.
CI/QA should use `--self-test`.

## Achieved behavior

1. **Native process.** One Rust binary, no web runtime. Win32 HWND, D3D11,
   Direct2D/DirectWrite and egui-directx11 only.
2. **Pill shell.** Frameless `WS_POPUP` window, Per-Monitor V2 DPI awareness,
   topmost z-order, and Pill click-through via `WS_EX_LAYERED | WS_EX_TRANSPARENT`
   (plus `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`). The self-test reads back the
   ex-style bits and fails if topmost or click-through is missing.
3. **DPI/monitor-aware geometry.** Pure `src/geometry.rs` mirrors the current
   native source of truth (`src-tauri/src/geometry.rs` / Electron `bounds.ts`):
   Pill logical **150x39**, centre/left/right anchor, `edgeMargin`,
   `islandScale` (`auto` = width/1920 clamped 75–130), drag offset, monitor
   clamp with signed origins, and one logical→physical rounding at the boundary.
4. **One canonical state owner.** `src/app_state.rs` owns state, settings,
   geometry inputs and the clock. It is the only mutator. `src/host.rs` receives
   an immutable `FrameSnapshot` and owns only GPU resources; it never holds
   `AppState`.
5. **Shared render host.** One BGRA-capable D3D11 device and HWND swap chain
   host the supplied HLSL glass pass, D2D/DirectWrite clock+date text, and an
   initialized egui-directx11 renderer. Pill frames run
   `glass → D2D/DW → (egui skipped) → Present`; egui is mounted only in
   Expanded Mode (ticket #03).
6. **Exact strings.** Clock `HH:MM` with zero-padded 24-hour fields; date
   `d MMM` with an unpadded day and Indonesian CLDR short month names. Source:
   `src/renderer/renderer.ts:247,305-312`. Four deterministic fixtures produce
   `09:41 / 21 Nov`, `00:05 / 5 Mei`, `23:59 / 17 Agu`, `12:00 / 1 Okt`.
7. **Shader adapter.** `build.rs` validates the three supplied source hashes,
   generates DXBC-loadable HLSL as committed artifacts in `generated/`, and
   compiles base + Candy variants with `fxc`. Sources are never edited.
8. **Golden Matrix.** `fixtures/golden_matrix_pill.json` holds four rows with
   exact strings, geometry outcomes and state outcomes. `src/golden.rs`
   recomputes them with the same pure modules; unit tests prove the probe fails
   on a wrong string, wrong geometry, or wrong state outcome. The self-test
   prints every row.

## Self-test log highlights (this machine, 2026-11-21)

```
[shader] build status = COMPILED        [shader] candy variant = COMPILED
[window] topmost=true click_through(layered+transparent)=true
[device] driver=HARDWARE feature_level=0xb000  egui renderer initialized=true
[golden] PASS PILL-CLOCK-001 ... PILL-CLOCK-004
[frame N] glass=DRAWN d2d=DRAWN egui=SKIPPED (Pill is click-through) Present(hr=0x00000000)
[PASS] self-test complete: 4 deterministic Pill frames, all stages executed.
```

## Non-goals / honest gaps

- **No Expanded Mode panels.** Ticket #03 owns egui input/widgets; this crate
  only initializes egui and draws Pill frames.
- **No encoder/video, clipboard, auto-paste, notification behaviour or Settings
  UI.** No settings are loaded beyond the geometry defaults needed here.
- **No visual/pixel-parity gate.** The self-test window is hidden and no
  screenshot is compared. Anti-slop/UI findings remain advisory only.
- **Locale data gap.** `toLocaleDateString('id-ID', {month:'short'})` is
  reproduced with an explicit 12-entry CLDR table in `src/clock.rs`. Rust std
  ships no ICU locale data; full locale-data support (other locales, calendar
  variants) is future work. The current default is faithful, including `Mei`,
  `Agu`, `Okt`.
- **Pill height 39 vs settings default 36 (contract conflict flagged).** The
  working-tree default is `pill: {width:150, height:36}` (`src/main/settings.ts:120`).
  The Electron tree deliberately drops `WS_THICKFRAME` (`main.ts:107-109,130`,
  `thinFrame.ts:26-31`) to escape Windows' 39 px `SM_CYMINTRACK` clamp, while a
  throwaway QA probe (`_probe-clickthrough.js`) still observes a 39 px window.
  The Tauri port floors **only the Pill** height at 39
  (`src-tauri/src/geometry.rs:89`, `.max(39)`); the 14 px `mini` notch is not
  floored there. This crate implements the ticket's explicit **effective
  150x39** target via the single `PILL_LOGICAL_HEIGHT` constant, so accepting a
  36 px rule later is a one-line change. Needs one acceptance decision.
- **Click-through policy discrepancy (contract conflict flagged).** Issue #11
  and spec story 17 require Pill click-through; the working tree is unambiguous
  the other way: `syncClickThrough(state)` calls `setClickThrough(state === 'mini')`
  (`src/main/main.ts:356-368`), with the Pill body being the click-to-open target
  and Mic/Cam capsules needing real clicks. This crate follows the ticket
  requirement (Pill = layered + transparent) and flags the divergence for
  acceptance sign-off, so QA asserts one consistent contract rather than
  silently drifting from parity. Live mouse pass-through on a layered swap-chain
  window still needs a human check; the self-test verifies the style bits, not
  the desktop hit result.
- **Swap chain resize / device loss** are out of scope; the self-test keeps a
  fixed 150x39 back buffer while the pure probe verifies alternate geometry
  outcomes.
- **Desktop capture** is not implemented; the glass pass samples the same
  procedural 64x64 gradient the validated prototype used. See ADR-0005.
- **DirectComposition is deferred** (ADR-0005); this is the HWND swap-chain
  baseline.

## Environment findings carried forward from the validated prototype

- Hashes in `shaders/README.md` are of **LF-normalized** content; `build.rs`
  strips `\r` before hashing because the working tree checks the shaders out
  with CRLF on Windows.
- **fxc, not dxc**, produces D3D11-loadable DXBC for `vs_5_0`/`ps_5_0`; the
  production build fails if fxc is unavailable.
- `CreateBitmapFromDxgiSurface` needs `TARGET | CANNOT_DRAW` on this machine
  (the self-test logs which variant worked).
- Shader resource views need an explicit `D3D11_TEX2D_SRV { MipLevels: 1 }`.

## Layout

```
native/aeolia-shell/
  Cargo.toml                 pinned deps (egui 0.35.0, egui-directx11 0.13.0, windows 0.62.2)
  build.rs                   hash gate + HLSL adapter + fxc DXBC compilation
  generated/                 committed generated HLSL + SOURCE_HASHES.txt (build artifacts)
  fixtures/                  golden_matrix_pill.json (machine-readable expected rows)
  src/main.rs                CLI, self-test orchestration, live message loop
  src/app_state.rs           canonical AppState + immutable FrameSnapshot
  src/geometry.rs            pure logical/physical geometry + monitor clamp
  src/clock.rs               exact clock/date strings + id-ID month table
  src/shell.rs               Win32 HWND / DPI / monitor / topmost / click-through
  src/host.rs                shared D3D11 + D2D/DW + egui render host
  src/golden.rs              Golden Matrix parsing + exact-string/geometry probe
```
