# aeolia-shell — native shell, clock Pill, Expanded Mode, Settings, content, capture and external extras (issues #11-#22)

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
cargo test                        # unit tests (geometry, clock, AppState, Pill content, Golden Matrix + negative proofs)
cargo run -- --self-test          # deterministic Pill/content/panels/Settings/notifications/media/utility/capture/extras fixtures; exits 0 on success
cargo run -- --self-test --frames 2
cargo run -- --matrix              # pure Golden Matrix probe; no window/GPU/network
cargo run -- --matrix --json       # machine-readable report on stdout (pure JSON)
cargo run -- --matrix --json-out target/golden-matrix.json
cargo run -- --matrix --fixture /abs/path/to/fixture.json --json
cargo run -- --screenshot <path>  # ADVISORY real D3D11 back-buffer PNG (issue #27)
cargo run -- --screenshot <path> --frames 2
cargo run -- --diagnose-os        # bounded, honest real-OS adapter probe (issue #27)
cargo run -- --diagnose-os --json # same probe, pure JSON on stdout
cargo run                         # live Pill: visible topmost HWND, 1 s clock timer, message loop
```

The shipped binary is a Windows GUI-subsystem executable. Launching it from
Explorer or the Start Menu opens the island directly; no CMD console window is
allocated. The `--matrix`, `--matrix --json` and `--self-test` commands still
print their reports when invoked from a terminal.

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
   `glass → D2D/DW → (egui skipped) → Present`; Expanded frames receive Win32
   input, run the tab-strip/Today/grid UI, and include egui before Present. The
   swap chain is resized to the measured card geometry on every transition.
6. **Expanded Mode (issue #13).** The Pill body opens on a real `WM_LBUTTONDOWN`
   and on a 150 ms hover timer. Escape, mouse-leave/outside click and the egui
   close button return to the Pill. `lastTab` is restored on reopen. The hotkey
   path is an explicit stub (`OpenSource::HotkeyStub`) for a later OS-integration
   ticket. The tab strip uses the exact working-tree labels/order for the eight
   visible panels plus the pinned grid/Settings controls (source pointers are
   recorded in the Golden Matrix). egui is fed input and drawn only while
   Expanded; Pill remains non-click-through with egui skipped (ADR-0007).
7. **Honest panels.** Today is implemented from deterministic fixtures with the
   exact working-tree strings. The All-panels grid lists all fourteen tabs plus
   the Settings tile and switches one by one. Every other panel reports
   `not implemented in the native build yet` instead of pretending to work. No
   meeting/media/download/weather data is fabricated; weather and next-event
   stay empty under the working-tree defaults (`weatherEnabled: false`,
   `calendarIcalUrl: ''`) and are populated only by recorded external-extras
   fixtures (issue #22).
8. **Measured Expanded geometry.** `src/geometry.rs::expanded_bounds` uses the
   active panel's content height, the 28 px tab strip and 10 px padding, then
   clamps to 72..=420 before applying the same DPI, anchor, drag-offset and
   monitor-clamp rules as the Pill. No giant hardcoded window.
9. **Exact strings.** Clock `HH:MM` with zero-padded 24-hour fields; date
   `d MMM` with an unpadded day and Indonesian CLDR short month names. Source:
   `src/renderer/renderer.ts:247,305-312`. Four deterministic fixtures produce
   `09:41 / 21 Nov`, `00:05 / 5 Mei`, `23:59 / 17 Agu`, `12:00 / 1 Okt`.
10. **Shader adapter.** `build.rs` validates the three supplied source hashes,
   generates DXBC-loadable HLSL as committed artifacts in `generated/`, and
   compiles base + Candy variants with `fxc`. Sources are never edited.
11. **Golden Matrix seam (`aeolia.golden-matrix.v1`).** `fixtures/golden_matrix_pill.json`
    holds 126 rows: the original 107 rows (Pill clock, issue-#13 panels,
    Settings, Pill content, notifications, media, utility, capture and
    Controls), 15 issue-#22 external-extras rows (14 source/state rows and one
    Today integration row), one issue-#23 Calls stub row, and three issue-#24
    capture adapter-failure rows (no window, blank window, no screen).
    `src/golden.rs` recomputes them with the same pure modules; `--matrix` emits
    a machine-readable verdict and `cargo test` proves the probe fails on a
    wrong string, wrong state, wrong geometry, wrong Pill content value or
    malformed fixture. Screenshot evidence is advisory only.
12. **Settings foundation (issue #14).** One native egui Settings surface opens
    from the Expanded Mode gear through the deterministic `OpenSettings`
    intent, inside the one Rust process (no WebView/Electron/Tauri). `src/settings.rs`
    holds the 12-page registry (General + Appearance implemented, ten honest
    stubs for #15), exact working-tree strings/defaults/clamps, and a
    `SettingsStore` adapter. The self-test uses an in-memory store (no HOME
    write); interactive mode uses a local JSON file store that also round-trips
    through the same pure serializer. Settings only emits intents — `AppState`
    is the sole mutator — and geometry edits (`cardWidth`, `islandPosition`,
    `islandStyle`, `islandScale`, `edgeMargin`, `islandOffset` reset,
    `animationMs`) re-apply bounds on the next rendered frame in both Pill and
    Expanded Mode. ADR-0007 holds: Pill is never click-through and keeps 150x36
    with no 39px floor.
13. **Pill content fidelity (issue #16).** `src/pill_content.rs` reproduces the
    working-tree Pill *content and behavior* from pure, fixture-backed inputs:
    battery (`AC`/percent + `ok`/`low`/`full`), companion greeting re-armed on
    every launch (`greetingSeen` and `catIdleCenter` deliberately ignored),
    accessory/eye palette/movement, media marquee (duplicate only on real
    overflow, short/medium/long speed classes, honest empty fallback, no SMTC
    fabrication), mic/cam capsules with exact working-tree titles/hints
    (unknown state is `unknown`/`mixed`, camera stays `unverified` with
    `enabled = null`), meeting detection with 15 s chat grace, and the saved
    bar token order + `islandContent` modes. `AppState` is the sole mutator;
    renderers receive an immutable `PillSnapshot` inside `FrameSnapshot`. The
    self-test prints full Pill state for 23 deterministic steps and exits
    nonzero on any mismatch. Geometry/click-through (ADR-0007) is unchanged.
14. **Capture pipeline (issue #20).** `src/capture.rs` implements the Capture
    panel with the exact working-tree strings (`Capture`,
    `Tangkapan layar & rekaman`, `Ctrl+Shift+S`, Full screen / Area / Window /
    Record screen, `Hasil disimpan ke Pictures/Aeolia`, `Buka folder`, the area
    cancel hint). Full/area/window write **real PNG bytes** through a small
    pure-Rust encoder (PNG signature, IHDR, IDAT, IEND); the self-test reads
    every artifact back and verifies the signature and dimensions. In the
    interactive shell the live Windows GDI adapter (`GetDC(NULL)` +
    `BitBlt(SRCCOPY)` + `GetDIBits`) supplies the pixels, and one desktop
    sample feeds the existing D3D11 glass texture through `UpdateSubresource`
    — raw RGBA bytes, never a base64 frame stream, and no HLSL source change.
    Protected/denied/blank/missing-window frames are reported honestly and
    never produce a fake image. Record screen stays an honest **NO-GO**: no
    MP4/WebM encoder exists and no PNG sequence is ever renamed as a video.
    `AppState` remains the sole mutator; the panel only emits intents.
15. **External extras (issue #22).** `src/extras.rs` records the Open-Meteo
    request URL and weather-code thresholds, the iCal VEVENT unfolding/parse
    contract, the Downloads suffix filter and the 5-minute resume threshold.
    Exact Today weather/agenda strings and service-bar notice/action strings
    are derived from recorded adapter results plus canonical `CoreSettings`
    and the fixture clock. Success, loading/empty and failure states are
    distinct and honest; no live HTTP request, real Downloads folder, OS
    notification or device lock event is used in the gates. The self-test
    walks 14 deterministic steps and the Golden Matrix has 15 `EXTRAS-*`
    rows. Contract details and source conflicts are recorded below.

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

### Optional issue #13 fields (same `aeolia.golden-matrix.v1` schema)

The row shape stays compatible: every new field is optional with a serde
default, so old fixtures still parse and the four PILL-CLOCK rows still pass.

| Field | Where | Meaning |
| --- | --- | --- |
| `interaction.intents` | `fixture` | Deterministic sequence applied by `AppState::apply` before evaluation, e.g. `["Open", "SelectTab(today)", "Close", "Open"]`. Empty for Pill rows. |
| `active_tab`, `persisted_last_tab`, `open_source` | `expected` | Post-transition tab state and how Expanded was opened (`click`/`hover-timer`/`hotkey-stub`). |
| `egui_sequence` | `expected` | egui state after each intent: `MOUNTED`/`SKIPPED` — proves gating across transitions, not one frozen frame. |
| `panel_status`, `stub_text`, `tab_strip_labels`, `grid_labels` | `expected` | Registry assertions: implemented vs honest stub, exact labels/order. |
| `today_strings` | `expected` | Exact fixture-backed Today text (`cal_date`, `cal_city`, `cal_month`, `week_header`, `holiday_agenda`, `task_count`, `tasks_empty`, `weather`, `next_event`). |
| `settings_open`, `settings_page` | `expected` | Settings surface state and active page after the intent sequence. |
| `settings_shell`, `settings_pages` | `expected` | Exact shell strings from `settings.html:10-27` and the 12-page registry with implemented/stub flags. |
| `settings_general`, `settings_appearance` | `expected` | Exact page fingerprints: `page|…`, `section|…`, then `section|label|description|control=value` rows in source order. |
| `core_expect`, `persist_round_trip` | `expected` | Core values after edits, and after an in-memory JSON save/load round-trip (no HOME write). |

### Optional issue #16 Pill fields (same `aeolia.golden-matrix.v1` schema)

Still backward compatible: a missing `pill` block resolves to the honest
default fixture, so the 27 earlier rows keep their exact verdicts.

| Field | Where | Meaning |
| --- | --- | --- |
| `pill` | `fixture` | `battery` (`percent`, `charging`), `companion` (`idle`, `eye_dx`), `media` (`title`, `playing`, `track_width`, `viewport_width`, `duplicated_width`), `mic` (`muted`: bool or `null`, `error_hint`), `cam` (`app`, `code`, `hint`), `meeting` (`titles`, `captures`, `foreground_process`, `foreground_title`, `previous_app`, `grace_until_ms`, `now_ms`, `corroborated`). |
| `pill` | `expected` | Exact assertions on `island_content`, `bar_order`, `tokens`, battery text/expression, greeting, cat position/rail, accessory/eye, mic phase/visibility/dataset/aria/title, camera state/verified/null-enabled, media track/fallback/speed/duplication, meeting app/active, plus full `content_line` and `marks` strings. |

Top-level `source_of_truth` records the oracle files for strings, geometry and
the locale gap. The four migrated `PILL-CLOCK-*` rows keep their original ids,
fixtures and expectations, so existing evidence stays comparable.

### Optional issue #20 capture fields (same `aeolia.golden-matrix.v1` schema)

| Field | Where | Meaning |
| --- | --- | --- |
| `capture` | `fixture` | `backend` (`fixture` or `live`), `capture_dir`, `file_seq`, `area`, `area_cancel`, `window`, `window_missing`/`window_blank`/`window_protected`, `screen_missing`/`screen_denied`, `rotation_deg`, `fixture_width`/`fixture_height`/`fixture_seed`, `glass_width`/`glass_height`. Defaults are inert, so all earlier rows keep their verdicts. Matrix rows leave `capture_dir` empty and never touch the disk. |
| `capture_fingerprint` | `expected` | Exact ordered lines: `capture-panel|...` (all panel strings), `capture-result|...` (mode/outcome/size/file/dir/source/protected/wrote_png), `capture-record|...` (honest NO-GO), `capture-glass|...` (raw-byte origin/hash, `base64=false`), `capture-geometry|...`, plus a `capture-png|` line per written artifact. |

The eight `CAPTURE-*` rows cover full, area and window results, area cancel,
protected-content and denied failures, the live glass sampling seam and the
record-screen NO-GO. A negative proof (`golden_probe_detects_a_lying_capture_fingerprint`)
fails the gate if a row claims a PNG was written in matrix mode or claims video
recording is supported.

### Optional issue #22 external-extras fields (same `aeolia.golden-matrix.v1` schema)

| Field | Where | Meaning |
| --- | --- | --- |
| `extras` | `fixture` | Recorded adapter results only: `weather` (`city`, `attempted`, `http_status`, `body`, `error`), `calendar` (`attempted`, `http_status`, `body`, `error`, `tz_offset_minutes`), `download.observed` (filenames), `resume` (`observed`, `away_minutes`). Defaults are inert (disabled sources, no response, no file, no device event), so all 107 earlier rows keep their verdicts. |
| `extras_fingerprint` | `expected` | Exact ordered lines: `extras-native|...`, `weather-request|...`, `calendar-request|...`, `extras-weather|...`, `extras-weather-display|...`, optional `extras-weather-notice|...`, `extras-calendar|...`, one `extras-calendar-event|...` per event, `extras-calendar-display|...`, `extras-download|...`, optional `extras-download-notice|...`, `extras-resume|...`, optional `extras-resume-notice|...`, `extras-service|...`, then recorded transition lines. |
| `extras_strings` | `expected` | Exact `weather_text` (`calWeather`), `next_event_text` (`calNextEvent`), settings status strings, service-bar text/action/dismiss, `last_download`, `resume_offer`, `notice_lines` (`app|title|body`) and `request_lines`. |

The 15 `EXTRAS-*` rows cover weather success/rain/empty/loading/malformed/offline,
iCal success/empty/failure, Downloads success/empty, resume success/empty/dismiss
and one Expanded Today integration row. Negative proofs
(`golden_probe_detects_a_lying_extras_fingerprint`,
`golden_probe_detects_wrong_extras_strings`) fail the gate on a falsified
request URL, a fabricated resume offer or a wrong weather string.

#### Recorded request/parse contracts and honest gaps

- **Weather request** (`src/main/extras.ts:258-269`):
  `https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code&forecast_days=1&timezone=auto`,
  nine cities from `CITY_COORDS`, unknown city falls back to `Jakarta`, refreshed
  every 10 minutes. The native module records this URL but never fetches it.
- **Weather parse** (`extras.ts:275-283`): `Math.round(temperature_2m ?? 0)`,
  `weather_code ?? 0`, rain for codes `51..=82`, then `Hujan`/`Berawan`/`Cerah`.
  Working-tree empty states `Memuat cuaca…` (never fetched) and
  `Cuaca tidak tersedia` (error) are exact; a rain alert is recorded as
  `Cuaca|Hujan diperkirakan|{city}: {temp}°C. Bawa payung.` only when
  `weatherRainAlert` is on.
- **iCal parse** (`extras.ts:291-310`): line unfolding, `DTSTART`/`SUMMARY` per
  `VEVENT`, UTC basic timestamp `YYYYMMDDTHHMMSSZ`, start sort, 40-event cap.
  Next-event display uses the exact `countdownTo` text (`XjYm lagi`/`Xm lagi`),
  `(Tanpa judul)` fallback, `HH.MM` with the recorded UTC offset, and the
  `Agenda gagal dimuat: ` failure prefix. Refreshed every 10 minutes.
- **Downloads** (`extras.ts:331-345`): `.crdownload`/`.tmp` are ignored and
  `notifyDownloads` gates both `lastDownload` and the recorded
  `Unduhan|Berkas selesai|{filename}` notice. No real folder is watched and no
  file is created, renamed or deleted.
- **Resume** (`extras.ts:384-392`): a lock/suspend followed by unlock/resume
  with `notifyResumeMusic` and at least 5 minutes away records the exact
  `Musik|Lanjutkan musik?|Anda pergi {n} menit. Putar ulang dari panel Music.`
  notice, `Kembali online. Lanjutkan musik?` service text, and the
  `Lanjutkan musik` / `Abaikan` actions. No device event, media playback or
  meeting/app state is claimed.

Source conflicts preserved honestly (actual behavior wins; no user-visible
string was silently rewritten):

1. `src/main/extras.ts:291-292` documents the iCal reader as reading
   `DTSTART/DTEND/SUMMARY`, but the implementation at `:301-308` reads only
   `DTSTART` and `SUMMARY`. The native port matches the implementation; `DTEND`
   stays unread.
2. A malformed weather body throws a V8 `SyntaxError` in the working tree whose
   message text is engine/version dependent. The native port uses the honest,
   deterministic string `invalid JSON response` (not a working-tree user
   string) and still renders the exact `Cuaca tidak tersedia` empty state.
3. `ExtrasState.online` and the 15 s `https://www.google.com/generate_204`
   check (`extras.ts:237-256,367`) are recorded as a timing contract only. The
   native build never claims online/offline state, so the working tree's
   offline gating of the resume accept button is not fabricating a network
   result here; the resume prompt/action strings are recorded without one.
4. Working-tree weather uses `load().prayerCity` (`extras.ts:266`) while the
   Today city caption comes from the same store through `AppState.city`. Since
   `prayerCity` lives in `CoreStore`, not `CoreSettings`, and Settings is out
   of scope for #22, `ExtrasFixture.weather.city` records the request city at
   fetch time (default `Jakarta`) and no second canonical city is introduced.
5. iCal timestamps are parsed only in the UTC basic format accepted by the
   working-tree regex; other formats are skipped rather than guessed, and the
   local `HH.MM` display uses a recorded `tz_offset_minutes` (default 0).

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

### Issue #27: advisory screenshot and honest OS diagnostics

`--screenshot <path> [--frames N]` is the fix for the GDI blind spot:
`CopyFromScreen`/`PrintWindow` cannot read a D3D11 flip-model swap chain, so
this path creates the real island, renders `N` bounded frames (default 1,
cap 16), copies the composed back buffer into a CPU-readable staging texture
BEFORE `Present`, maps it and writes a real PNG with the same encoder the
fixture path uses. It is **advisory evidence only** — never a pixel gate, never
a Golden Matrix assertion, never a parity claim. A mapping/content/empty-frame
failure exits nonzero and writes no misleading file. The temporary window is
hidden, so normal GUI launch behavior (double-click opens the island, no CMD
window) is unchanged.

`--diagnose-os [--json]` reports only states actually observed in this
process. Hotkey registration is a bounded register-then-unregister on a hidden
window with one unlikely combo; DDC/CI is a read-only `GetMonitorBrightness`
query with no write; Clean RAM trims only the diagnostic process itself and is
reversible; media keys are reported `observed: false` because probing them
would send real keystrokes. Every item carries `observed`, `supported`,
`error` and `evidence`. `supported: null` means no safe observation existed —
never a pass. Nothing in this report feeds a gate or a support claim about an
unobserved state.

The five `GEOMETRY-*` Golden Matrix rows and the matching self-test steps
cover `dpi_scale=1.25`, `1.5` and 90/270-degree rotated-monitor geometry,
including a negative-origin monitor clamp. They are **deterministic pure
geometry proofs** computed by `geometry.rs`; they are NOT live Windows DPI or
rotation verification and never claim an OS-reported value.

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
[golden] PASS PILL-CLOCK-001 ... PILL-MEETING-IGNORE-027, PANEL-WATER-003, CAPTURE-FULL-001 ... CAPTURE-RECORD-NOGO-008 (93 rows, 0 failed)
[pill 01 launch] content=clock-robot bar=[clock>cat>battery>media>mic] tokens=[clock>cat] battery=AC/ok greeting=true cat=center/right mic=off/false cam=unverified media=short/plain meeting=-
[pill 15 mic joining] content=clock-robot bar=[clock>cat>battery>media>mic] tokens=[clock>cat>mic] battery=AC/ok greeting=true cat=center/right mic=joining/false cam=unverified media=short/plain meeting=zoom
[pill 23 geometry] 150x36, click_through=false, egui=SKIPPED (ADR-0007 intact)
[step 02 OPEN(click)] mode=Expanded Mode tab=web last_tab=web open=click status=STUB height=54
[step 02] logical=(780,4) 360x92 | egui=MOUNTED | Present(hr=0x00000000)
[step 03 TAB(today)] mode=Expanded Mode tab=today last_tab=today status=IMPLEMENTED height=204
[step 03] logical=(780,4) 360x242 | egui=MOUNTED
[step 04 ALL-PANELS] tab=panels last_tab=today status=IMPLEMENTED height=144 -> 360x182
[step 05 CLOSE] mode=Pill egui=SKIPPED -> 150x36
[step 06 REOPEN(hover)] tab=today last_tab=today open=hover-timer -> 360x242
[capture 01-full] capture-result|mode=full|outcome=ok|supported=true|width=320|height=180|file=000001_Aeolia_20261121_094100.png|dir=aeolia-capture-selftest|source=fixture|protected=false|wrote_png=true
[capture 01-full] PNG verified: 320x180 C:/Users/Lycaon/AppData/Local/Temp/aeolia-capture-selftest/000001_Aeolia_20261121_094100.png
[capture 04-area-cancel] capture-result|mode=area|outcome=cancelled|...|file=-|...|source=overlay|wrote_png=false
[capture 05-protected] capture-result|mode=window|outcome=protected|...|protected=true|wrote_png=false
[capture 09-record-nogo] capture-result|mode=record|outcome=record-no-go|supported=false|file=-|...|wrote_png=false
[capture 10-glass-sample] capture-glass|origin=desktop|sampled=true|base64=false|sample_hash=d8ddb54b3661bf0e|width=64|height=64
[capture] real PNG artifacts (3): 000001/000002/000003_Aeolia_20261121_094100.png (signature + IHDR verified)
[extras 12-resume-success] weather='' calendar='' download='' resume=offered notices=1
[PASS] self-test complete: 4 Pill frames + 23 Pill content + 6 transitions + 12 Settings + 12 notices + 14 media + 15 utility + 11 capture + 9 Controls + 14 Extras steps.
[PASS] Golden Matrix: 107 existing rows + 15 Extras rows = 122, 0 failed.
```

## Non-goals / honest gaps

- **Pill content is fixture-backed, not live OS state (issue #16).** Battery,
  media, mic, camera and meeting signals arrive through Golden Matrix fixtures
  and adapters; no live SMTC media source exists, camera state is always
  `unverified` with `enabled = null`, and a mic read of `null` is painted as
  `unknown`/`mixed` rather than a definite mute state. The greeting is re-armed
  on every launch and ignores `greetingSeen`; `catIdleCenter` is deliberately
  unused. No real Windows audio/camera/foreground-window state is claimed.
- **Only Today and the All-panels grid are real native panels.** The other
  twelve tabs and Settings are honest stubs; their working-tree copy is
  reachable through Golden Matrix source pointers, not displayed as if the
  native panel worked. Ticket #14 owns Settings.
- **Hotkey open is a stub.** `OpenSource::HotkeyStub` exists and is parseable
  by the deterministic transition hook, but no global hotkey is registered;
  that belongs to a later OS-integration ticket. Click and hover timer are
  real Win32 paths.
- **Expanded content height is content-derived, not live text metrics.**
  `PanelId::measured_content_height` reserves rows per panel and the existing
  72..420 clamp is the safety net. A later ticket may feed real egui metrics
  through `UiResult::measured_content_height` without changing state ownership.
- **No video encoder.** Record screen is a permanent honest NO-GO: no MP4/WebM
  is produced and no PNG sequence is renamed as a video. There is also no
  clipboard image auto-paste. Clipboard/notification behaviour on other panels
  is fixture-only. The other ten Settings pages are honest
  stubs in the registry with exact page names and a `SETTINGS_PAGES` extension
  seam for ticket #15. Settings persistence, exact General/Appearance copy and
  geometry edit intents are implemented; Island-page controls for
  `islandPosition`/`edgeMargin`/`animationMs` arrive with that page in #15
  (their intents and persistence already work and are proved by the self-test).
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
- **Capture honesty (issue #20).** Matrix and self-test use deterministic
  fixture pixels, not live desktop pixels, and write PNGs only into the fixed
  temp dir printed by the self-test. The live GDI adapter and the D3D11 glass
  texture refresh only run in the interactive Windows shell; a denial falls
  back to the procedural 64x64 gradient and is reported honestly as not live.
  No auto-paste of a captured image is performed. Shader sources and hashes
  are untouched (ADR-0003/0005).
- **External extras are recorded, never live (issue #22).** No Open-Meteo or
  iCal HTTP request, no real Downloads folder watcher, no OS notification and
  no device lock/suspend/resume event runs in the gates or the interactive
  shell. Notice strings are recorded exactly but never delivered; weather city,
  download filenames and resume durations come only from fixtures. See the
  source-conflict list above for the `DTEND`, V8 error-text, online-check,
  `prayerCity` and timestamp-format gaps.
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
- **Debug-build stack budget (issue #20).** On MSVC with `debuginfo=2`, a single
  monolithic `self_test` function held ~90 large `AppState`/`FrameSnapshot`
  locals and allocated a ~918 KB stack frame, overflowing the default 1 MB
  stack in `RenderHost::new` / `D3D11CreateDeviceAndSwapChain` before any
  capture code ran. The fixture-backed OS-panel walk (issues #17-#20) was moved
  into `self_test_os_panels`, dropping the frame to ~320 KB. `--self-test` now
  exits 0 with only `RUSTFLAGS="-C link-arg=/DEBUG:NONE"`; no `/STACK` linker
  flag or larger thread stack is required.

## Layout

```
native/aeolia-shell/
  Cargo.toml                 pinned deps (egui 0.35.0, egui-directx11 0.13.0, windows 0.62.2)
  build.rs                   hash gate + HLSL adapter + fxc DXBC compilation
  generated/                 committed generated HLSL + SOURCE_HASHES.txt (build artifacts)
  fixtures/                  golden_matrix_pill.json (aeolia.golden-matrix.v1 rows)
  src/main.rs                CLI (--self-test, --matrix/--json/--json-out/--fixture), transition self-test, live loop
  src/app_state.rs           canonical AppState, Intent hook + immutable FrameSnapshot
  src/capture.rs             issue #20 capture state machine, pure PNG encoder, GDI adapters, glass seam
  src/notifications.rs       issue #17 fixture-backed notification banner/service/toast/panel
  src/media.rs               issue #18 fixture-backed media/lyrics/colors/adhan + Music/Sholat
  src/utility.rs             issue #19 fixture-backed Web/Shelf/Clipboard/Timer/Reminders/Water
  src/extras.rs              issue #22 weather/iCal/downloads/resume request+parse contracts and recorded notices
  src/panels.rs              tab registry, exact labels, Today fixture strings, content heights
  src/expanded_ui.rs         egui tab strip / Today / grid; returns intents, owns no state
  src/geometry.rs            pure Pill + measured Expanded geometry, DPI/monitor clamp
  src/clock.rs               exact clock/date strings + id-ID month tables
  src/shell.rs               Win32 HWND / DPI / monitor / click / hover timer / escape
  src/host.rs                shared D3D11 + D2D/DW + egui render host + swap-chain resize
  src/golden.rs              Golden Matrix v1 contract, probe, JSON report + negative proofs
  src/pill_content.rs        pure Pill content adapters (battery/companion/media/mic/cam/meeting/bar order) + fixtures
  src/settings.rs            Settings page registry, exact strings, CoreSettings + JSON stores
```
