# aeolia-shell — native shell and clock Pill (issue #11)

Production native Windows app skeleton for the Dynamic Island migration. This
is **not** the throwaway composition prototype: module names describe the real
runtime, and the self-test is kept so QA can verify without a human or a
visible window.

## Run commands

From the `native/aeolia-shell` directory of this worktree
(Rust is normally at `C:/Users/Lycaon/.cargo/bin`; prefix `export PATH="/c/Users/Lycaon/.cargo/bin:$PATH"`
if `cargo` is not on PATH):

```bash
cargo build                       # runs the shader adapter + hash gate
cargo test                        # unit tests (geometry, clock, AppState, Golden Matrix + negative proofs)
cargo run -- --self-test          # deterministic Pill self-test; exits 0 on success
cargo run -- --self-test --frames 2
cargo run -- --matrix              # pure Golden Matrix probe; no window/GPU/network
cargo run -- --matrix --json       # machine-readable report on stdout (pure JSON)
cargo run -- --matrix --json-out target/golden-matrix.json
cargo run -- --matrix --fixture /abs/path/to/fixture.json --json
cargo run                         # live Pill: visible topmost HWND, 1 s clock timer, message loop
```

The `--matrix` path is the reusable gate for later tickets: it loads the
fixture, recomputes every row with the same pure modules the runtime uses and
exits nonzero on any mismatch, malformed fixture or unsupported schema. It
never creates a window, device or network request. `cargo test` still runs the
same assertions in-process, including the negative proofs.

No Electron, WebView2, or Tauri crate is a dependency. The interactive path is
a plain Win32 `GetMessageW` loop; it can be closed by the window close button.
CI/QA should use `--self-test`.

## Achieved behavior

1. **Native process.** One Rust binary, no web runtime. Win32 HWND, D3D11,
   Direct2D/DirectWrite and egui-directx11 only.
2. **Pill shell.** Frameless `WS_POPUP` window, Per-Monitor V2 DPI awareness,
   topmost z-order, and a layered ex-style (`WS_EX_LAYERED`, plus
   `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) with **no `WS_EX_TRANSPARENT`**: the
   Pill receives mouse events and is the click-to-open target. The self-test
   reads back the ex-style bits and fails if topmost or layered is missing, or
   if the window is transparent (click-through).
3. **DPI/monitor-aware geometry.** Pure `src/geometry.rs` mirrors the current
   native source of truth (`src-tauri/src/geometry.rs` / Electron `bounds.ts`):
   Pill logical **150x36**, centre/left/right anchor, `edgeMargin`,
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
8. **Golden Matrix seam (`aeolia.golden-matrix.v1`).** `fixtures/golden_matrix_pill.json`
   holds the four PILL-CLOCK rows under the generalized v1 row contract.
   `src/golden.rs` recomputes them with the same pure modules; `--matrix` emits
   a machine-readable verdict and `cargo test` proves the probe fails on a
   wrong string, wrong state, wrong geometry or malformed fixture. Screenshot
   evidence is advisory only.

## Golden Matrix contract (`aeolia.golden-matrix.v1`)

The fixture is the single evidence seam for Native Content Parity (issue #10,
ADR-0004). It is pure JSON: no live network, no wall-clock, no GPU. The schema
string is enforced by `src/golden.rs`; an unknown schema is a hard failure.

### Row fields

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Stable unique key, e.g. `PILL-CLOCK-001`. Never reuse an id for different behavior. |
| `panel` | yes | User-visible surface under test, e.g. `Pill`, `Expanded/Controls`. |
| `source_pointer` | yes | Working-tree location that is the oracle (`file:line`). Existing probe results are prior art: cross-check them, do not copy blindly. |
| `trigger` | yes | Deterministic trigger/frame description (fixed clock, settings, monitor, DPI). |
| `fixture` | yes | Pure inputs: `clock`, `settings`, `monitor`, `dpi_scale`. |
| `expected` | yes | Exact `clock_text`/`date_text`, `mode`, `click_through`, `egui`, `logical_rect`, `physical_rect`. |
| `probe` | yes | Command QA runs for this row. |
| `evidence` | no | Advisory pointer (`screenshot`, `note`). Never compared; a missing file is not a failure. |

Top-level `source_of_truth` records the oracle files for strings, geometry and
the locale gap. The four migrated `PILL-CLOCK-*` rows keep their original ids,
fixtures and expectations, so existing evidence stays comparable.

### Adding rows in a later ticket

1. Keep schema `aeolia.golden-matrix.v1` unless the row shape itself changes;
   if it does, bump the schema and migrate every row explicitly.
2. Append a row with a new stable `id` and the exact working-tree text in
   `expected`. Derive values from the source pointer, not from probe output.
3. Make `fixture` fully deterministic (fixed clock, monitor and DPI). No live
   service or wall-clock may decide the result.
4. Run `cargo test` and `cargo run -- --matrix --json`. The report must show
   `ok: true` and `failed_rows: 0`.
5. For a negative check use `--fixture` with a synthetic file in a temp dir;
   never edit committed rows to fake a failure.

### Machine-readable output

`--json` writes one JSON object to stdout; `--json-out <path>` writes the same
object to a file. With `--json`, stdout contains only JSON (status chatter goes
to stderr). Shape:

```json
{
  "schema": "aeolia.golden-matrix.v1",
  "fixture": "embedded",
  "total_rows": 4,
  "passed_rows": 4,
  "failed_rows": 0,
  "ok": true,
  "rows": [
    {
      "id": "PILL-CLOCK-001",
      "panel": "Pill",
      "source_pointer": "src/renderer/renderer.ts:305-312",
      "probe": "cargo test golden_matrix_rows_pass",
      "passed": true,
      "failures": [],
      "evidence": { "screenshot": "evidence/PILL-CLOCK-001.png", "note": "advisory" }
    }
  ]
}
```

`ok` is the gate. It is false on any row mismatch, unreadable/malformed fixture
or unsupported schema; in a parse-error case `error` is set and `rows` is
empty. The CLI exits `1` then, and `0` only when `ok` is true.

### Evidence is advisory, not a pixel gate

`evidence.screenshot` may point to a capture produced by a human/QA tool. The
harness echoes it into the JSON report for traceability but never opens,
decodes, compares or gates on the image. A path that does not exist is fine.
Pixel/visual parity remains out of scope (ADR-0004); anti-slop/UI findings stay
advisory unless they change recorded content or behavior.

### Negative self-proof

`cargo test` includes synthetic in-memory fixtures that deliberately break one
thing at a time: wrong string, wrong state outcome, wrong geometry outcome,
malformed JSON and unsupported schema. Each test asserts the failing field is
named in the failure detail; none mutates a production row.

## Self-test log highlights (this machine, 2026-11-21)

```
[shader] build status = COMPILED        [shader] candy variant = COMPILED
[window] topmost=true layered=true click_through=false no_activate=true tool_window=true thick_frame=false
[geometry] initial physical LogicalRect { x: 885, y: 4, width: 150, height: 36 }
[device] driver=HARDWARE feature_level=0xb000  egui renderer initialized=true
[golden] PASS PILL-CLOCK-001 ... PILL-CLOCK-004
[frame N] mode=Pill click_through=false egui_input=false egui_render=SKIPPED clock=... | glass=DRAWN d2d=DRAWN egui=SKIPPED (egui only in Expanded Mode) Present(hr=0x00000000)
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
- **Mini/notch behavior is out of scope for ticket #11.** The working-tree
  click-through contract gates it on the `mini` state only and is recorded in
  ADR-0007, "Click-through and geometry oracle follow the working tree"
  (`docs/adr/0007-clickthrough-and-geometry-oracle.md`): Pill and Expanded are
  **not** click-through, so no `WS_EX_TRANSPARENT` is set. Cross-process hit
  testing is not asserted here; the self-test verifies ex-style bits and the
  150x36 client height, not the desktop hit result.
- **Swap chain resize / device loss** are out of scope; the self-test keeps a
  fixed 150x36 back buffer while the pure probe verifies alternate geometry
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
  fixtures/                  golden_matrix_pill.json (aeolia.golden-matrix.v1 rows)
  src/main.rs                CLI (--self-test, --matrix/--json/--json-out/--fixture), self-test, live loop
  src/app_state.rs           canonical AppState + immutable FrameSnapshot
  src/geometry.rs            pure logical/physical geometry + monitor clamp
  src/clock.rs               exact clock/date strings + id-ID month table
  src/shell.rs               Win32 HWND / DPI / monitor / topmost / click-through
  src/host.rs                shared D3D11 + D2D/DW + egui render host
  src/golden.rs              Golden Matrix v1 contract, probe, JSON report + negative proofs
```
