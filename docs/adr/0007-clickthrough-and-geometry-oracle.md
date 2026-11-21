# 0007-clickthrough-and-geometry-oracle.md

# Click-through and geometry oracle follow the working tree

Native Content Parity uses the current working tree as the oracle for click-through and geometry. `src/main/main.ts:356-368` and `src-tauri/src/events.rs:102-106` gate click-through on the `mini` state only; Pill and Expanded Mode receive mouse events. Therefore the native Pill must not use `WS_EX_TRANSPARENT`. The old ticket/spec statement that Pill is click-through is superseded.

Native geometry uses the settings values as the logical geometry oracle: Pill 150x36 and, in the future mini/notch ticket, the painted strip 64x14. The observed 39px Electron/Tauri window is a legacy platform artifact, not a native parity gate. Windows does not impose a universal 39px floor on frameless windows; `SM_CYMINTRACK` applies to framed tracking and can be overridden through the min/max info path, and the Electron tree deliberately removes `WS_THICKFRAME`.

Region-level click-through through `WM_NCHITTEST` returning `HTTRANSPARENT` is not accepted as a route to other applications because it only forwards to windows in the same thread. Any future click-through path must be verified across processes, not inferred solely from style bits.
