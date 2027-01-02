# plingdraw — Native Linux (Xubuntu) Rust Reimplementation of RISC OS `!Draw`

`plingdraw` is a native Linux (Xubuntu/X11) Rust desktop vector drawing application reverse-engineered from Acorn RISC OS `!Draw` running in **RPCEmu Extended** on this machine.

## Core Engineering Rules

1. **Work strictly in stages, writing tests as you go.**
   - Every stage must add unit, integration, or golden-render tests (`cargo test`) that pass before moving to the next stage.
   - Never jump ahead to UI polish or unverified features before the current stage's behavioral & data invariants are covered by automated tests.
2. **Use solid, battle-tested Rust GUI & 2D graphics libraries — do NOT build low-level building blocks from scratch.**
   - **Desktop GUI & Windowing:** `eframe` + `egui` (X11/OpenGL backend on Xubuntu; provides menus, toolbars, floating RISC OS-style tool/style palettes, canvas viewport, keyboard/mouse events, clipboard).
   - **2D Vector Geometry & Bézier Math:** `kurbo` (`BezPath`, `Affine`, `Point`, `Rect`, cubic Béziers, arc conversion, stroke expansion, tight bounding boxes, point-to-path hit-testing & nearest-point math). Never write custom cubic Bézier subdivision, flattening, or bounding-box math by hand.
   - **2D Anti-Aliased Vector Rasterization:** `tiny-skia` (CPU SIMD 2D rasterizer supporting both Even-Odd and Non-Zero winding rules, butt/round/square/triangle stroke caps, miter/round/bevel joins, dash patterns, RGBA sprite compositing, and deterministic offscreen PNG export for automated visual regression tests).
   - **Text Shaping & System Fonts:** `cosmic-text` (pure-Rust system font discovery via `fontdb`, layout, and glyph rendering), with its `skrifa` to read the outlines and its `harfrust` for kerning.
   - **Undo / Redo History:** `undo` crate (`Record` / `Edit` command history; do not invent custom undo stacks).
   - **Native File Dialogs & Image Codecs:** `rfd` (`xdg-portal` feature on Xubuntu so no GTK `-dev` C headers are required) and `png` / `image`.
   - **What WE own and write:** RISC OS DrawFile (`,aff`) & Sprite/Template/Messages parsers and serializers, `!Draw` coordinate/unit fidelity (1 Draw unit = 1/640 pt = 1/46080 inch), `!Draw` editing tool state machines, and the `egui` desktop UX.
3. **Copy `!Draw`'s behaviour, oddities included. Record exceptions in [`docs/fixes.md`](docs/fixes.md) and oddities, copied or changed, in [`docs/quirks.md`](docs/quirks.md).**
   - Read both before porting or changing behaviour, and before treating something odd, or a mismatch with a reference file, as a bug. `fixes.md` has the rules for choosing between fixing and copying.
   - Do not fix anything that `quirks.md` lists as copied without asking the user.
   - When you find a mistake or oddity in `!Draw`, add it to the right file in the same commit as the code.

---

## Reverse-Engineering Setup (`~/src/rea` + `rpcemu` MCP)

Claude Code is wired to **two complementary MCP servers** in this workspace:

### 1. `rea` (`~/src/rea`, user-scoped MCP + `reverse-engineer-anything` skill)
- Built from `/home/nick/src/rea` using Node `24.24.0` (`/home/nick/.local/opt/node-v24.24.0-linux-x64/bin/node`).
- CLI wrapper also available at `/home/nick/.local/bin/rea`.
- Use REA tools (`read_file_bytes`, `inspect_file_strings`, `inspect_byte_entropy`, `open_binary`, `analyze_function`, etc.) to inspect `!Draw` binaries, ROM slices, unsqueezed ARM memory dumps, Wimp `Templates,fec`, `Sprites,ff9`, and `Messages`, keeping an Evidence ledger (`observations` vs `inferences` vs `unknowns`).
- **Note on ARM Decompilation (Ghidra):** `!Draw` is a 32-bit ARM RISC OS binary (not BBC BASIC; `!RunImage,ff8` is an Acorn Squeeze-compressed AIF executable loaded at `0x8000`, and RISC OS 5.30 also carries `!Draw` in `ROM530` under `Resources:$.Apps.!Draw`). Once an unsqueezed ARM image is dumped from guest RAM at `0x8000`, REA's `open_binary` with `provider_id: "ghidra"`, `format: "raw-binary"`, `architecture: "arm"`, `entry_point: "0x8000"` can decompile ARM procedures into C pseudocode (requires JDK 25+ and Ghidra 12.2+ configured via `GHIDRA_INSTALL_DIR`).

### 2. `rpcemu` (`/usr/share/rpcemu/mcp/rpcemu_mcp.py`, project `.mcp.json`)
- Python venv: `/home/nick/.rpcemu-mcp/bin/python`
- Configured against machine **`New Machine`** (`/home/nick/RPCEmu/machines/New Machine`):
  - **Guest CLI (`HostCmd`):** `riscos_run(command)` (e.g. copy ROM `!Draw` out of `Resources:$.Apps.!Draw` onto `HostFS::HostFS.$`, launch `!Draw`, inspect modules). *Important:* Boot `New Machine` to the RISC OS desktop first before calling `riscos_run`.
  - **HostFS File I/O:** `riscos_list`, `riscos_read_file`, `riscos_write_file` on `/home/nick/RPCEmu/machines/New Machine/hostfs`.
  - **Live Screen & Mouse/Keyboard (VNC on `127.0.0.1:5900`):** `riscos_screenshot()`, `riscos_click(x, y, button="select"|"menu"|"adjust", count=1|2)`, `riscos_drag(x1, y1, x2, y2, button=...)`, `riscos_send_text`, `riscos_send_key`. Remember RISC OS's middle mouse button (`button="menu"`) opens context/application menus!
  - **Live ARM CPU Debugger (`DebugCmd`):** `riscos_debug_status`, `riscos_debug_registers`, `riscos_debug_disassemble(address, count)`, `riscos_debug_read_memory(address, length)`, `riscos_debug_breakpoint(action, address, condition=...)`, `riscos_debug_watchpoint`, `riscos_debug_trace`, plus `riscos_save_state` / `riscos_load_state` snapshots!

### Key Target Artifacts on This Computer
- **HostFS `!Draw` App Bundle:** `/home/nick/RPCEmu/machines/New Machine/hostfs/!Boot/RO350Hook/Apps/!Draw/`
  - `!RunImage,ff8` — 109,503-byte Acorn Squeeze AIF ARM executable (`0x8000` base; unsqueezed RO=204,308 B, RW=6,088 B, ZI=7,744 B).
  - `Templates,fec` — Wimp window & dialog layout definitions.
  - `Sprites,ff9` & `!Sprites,ff9` — Toolbox icons, pointer shapes, application icon.
  - `Messages` — All menu strings, error messages, help text, and UI tokens.
  - `!Run,feb` & `!Boot,feb` — Launch environment and filetype `0xAFF` (`DrawFile`) registration.
- **RISC OS 5.30 ROM `!Draw`:** Inside `/home/nick/RPCEmu/roms/ROM530` (`Resources:$.Apps.!Draw` when `New Machine` is booted). Extract to HostFS with:
  `riscos_run("Copy Resources:$.Apps.!Draw HostFS::HostFS.$.Public.ROMDraw ~CF~V")`
- **Unsqueezing `!Draw` from Live Guest RAM:**
  1. Boot `New Machine` in RPCEmu Extended to the RISC OS desktop and start `!Draw`.
  2. Use `riscos_debug_pause()`, inspect `0x8000` with `riscos_debug_disassemble("8000", 32)`, and dump `0x8000..0x3d400` to `artifacts/draw_ram_8000.bin` via `riscos_debug_read_memory` (or `rpcemu-debug`), then `riscos_debug_resume()`.
- **Real Acorn Sample DrawFiles (`,aff`):**
  - `/home/nick/RPCEmu/machines/New Machine/hostfs/Documents/UserGuide/DrawTutor/Sign,aff` (472 B: FontTable, Options, 2 Paths, 1 Text)
  - `/home/nick/RPCEmu/machines/New Machine/hostfs/Documents/UserGuide/DrawTutor/Map,aff` (275,088 B: complex multi-object map)

---

## Staged, Test-Driven Roadmap

### Stage 0 — Harness, Binary/Resource Probes & GUI Shell *(Done)*
- Verify `rea` CLI/MCP, `rpcemu` MCP imports, and access to `~/RPCEmu` `!Draw` artifacts.
- Establish `eframe`/`egui` + `kurbo` + `tiny-skia` workspace that compiles and passes `cargo test`.
- **Tests:** `tests/stage0_harness.rs` (verifies local `!Draw` AIF header facts, DrawTutor sample presence, and offscreen `tiny-skia` rasterization smoke test).

### Stage 1 — Acorn DrawFile (`,aff`) Binary Model & Round-Trip Serialization *(Foundation Implemented — Expand Coverage Next)*
- Parse and serialize the RISC OS DrawFile (`0xAFF`) binary format (`Draw` header, 256-bit-aligned / 4-byte-aligned object records, Draw units `1/640 pt`, RISC OS Y-up coordinate system, ColourTrans `0xBBGGRR00` / `0xFFFFFFFF` transparent colors):
  - `0` Font Table, `1` Text, `2` Path (Move `2`, Close `5`, Line `8`, Bézier `6`, End `0`, winding rules, caps/joins/dashes), `5` Sprite, `6` Group, `7` Tagged, `9` Text Area, `11` `!Draw` Options, `12` Transformed Text, `13` Transformed Sprite, `16` JPEG.
- Convert `Path` objects cleanly to/from `kurbo::BezPath`.
- **Tests:** `tests/stage1_drawfile.rs` (parses real `Sign,aff` and `Map,aff` from `~/RPCEmu`, validates object counts/bounds/colors/paths, and tests lossless binary round-trip serialization).

### Stage 2 — High-Fidelity Vector Rendering & Visual Golden Tests
- Done: paths with their caps (`src/stroke.rs`), text, text areas, sprites, JPEGs and tagged objects (`src/render.rs`, `src/jpeg.rs`).
- Render full `DrawDocument` trees (`Path`, `Group`, `Text` via `cosmic-text`, `Sprite` via Acorn `,ff9` decoder) onto `tiny-skia::Pixmap` with accurate Y-up -> screen Y-down affine view transforms, stroke caps/joins/dashes, and winding rules.
- Capture reference screenshots of `Sign,aff` and `Map,aff` in live RISC OS `!Draw` via `riscos_screenshot()` and compare against `plingdraw`'s offscreen PNG output.
- **Tests:** `tests/stage2_render.rs` (pixel/structural golden assertions on rendered `tiny-skia::Pixmap` outputs for winding rules, caps/joins, dashed strokes, text baselines, sprites, and `Sign,aff` / `Map,aff`).

### Stage 3 — Reverse-Engineering `!Draw` Resources & Tool Behavior via REA + RPCEmu *(In progress)*
- Findings: `docs/re-resources-and-formats.md` (files, menus, templates) and `docs/re-draw-binary.md` (code, constants, algorithms, open questions). Disassemble the RAM dump with `tools/re/annotate.py`.
- Done: `Messages` lookup and menu descriptions (`src/messages.rs`), window templates (`src/template.rs`), text entry and editing (`src/text_entry.rs`), style/grid/paper constants, grid snapping, ellipse construction, Sprite decoder (`src/sprite.rs`), line and curve entry (`src/path_entry.rs`), click and box selection (`src/selection.rs`), move, rotate, stretch and the Transform menu (`src/transform.rs`), picking and dragging points in path edit (`src/path_edit.rs`), the path edit menu (`src/path_menu.rs`), rectangle and ellipse entry (`src/shape_entry.rs`), the Select menu's Duplicate to Justify (`src/arrange.rs`), Interpolate and Grade (`src/blend.rs`), typed grid settings (`src/grid.rs`), Convert to path (`src/to_path.rs`), Cut, Copy and Paste (`src/clipboard.rs`), the Style menu (`src/style.rs`), zoom (`src/zoom.rs`), paper sizes and limits (`src/paper.rs`), the window and the settings for new drawings (`src/view.rs`), fonts installed on Linux for the RISC OS ones, and drawing text (`src/fonts.rs`), and text areas (`src/text_area.rs`). Use only fonts that are commonly installed on Linux; do not add or bundle unusual ones.
- Parse `!Draw`'s `Messages`, `Sprites,ff9` (extract toolbox icons as RGBA textures for `egui`!), and `Templates,fec` (recover exact dialogs, menus, grid defaults, zoom limits).
- Inspect live/unsqueezed `!Draw` via `rpcemu` + `rea` to document exact state machines for:
  - Path entry tools: Line, Closed Line, Curve, Closed Curve, Move, Rectangle, Ellipse, Text, Select.
  - Select & Path-Edit modes: marquee select, Stretch/Rotate handles, node selection, snap-to-grid (rectangular & isometric!), add/delete/flatten/curve segment operations.
- **Tests:** `tests/stage3_sprites.rs` and `tests/stage3_resources_and_tools.rs` (tests Acorn Sprite `,ff9` icon decoding from `!Draw/Sprites,ff9`, `Messages` token lookup, grid snapping math — rectangular & isometric — and headless tool state-machine unit tests).

### Stage 4 — Interactive `plingdraw` Desktop GUI (`eframe`/`egui` + `kurbo` + `undo`)
- Done: the scale of the desktop (`src/desktop_scale.rs`), zoom, paper limits, scrolling (bars, wheel, and at the edges during a drag), New, the grid, the Select tool (`src/select_tool.rs`), the Text tool, the line, curve, rectangle and ellipse tools (`src/draw_tool.rs`), editing the points of a path (`src/point_tool.rs`), the toolbox with `!Draw`'s own pictures (`src/toolbox.rs`, `assets/draw/`), drawn again for high resolutions (`src/toolbox_icons.rs`), the Style menu and the style panel (`src/style_menu.rs`), the Object menu and the menu at the pointer (`!Draw`'s Select menu, with Edit for paths and text), the keys (`src/shortcuts.rs`), undo and redo of these (`src/history.rs`), opening and saving DrawFiles (`src/save.rs`), saving parts of a drawing (`src/save_part.rs`), exporting PNGs, SVGs, PDFs and PostScript (`src/export.rs`, `src/svg.rs`, `src/page.rs`, `src/pdf.rs`, `src/eps.rs`), printing (`src/print.rs`), the clipboard shared with other programs (`src/desktop_clipboard.rs`), New window (`src/main.rs`), copies of changes that are not saved (`src/recovery.rs`), several views of a drawing, and opening and inserting DrawFiles, sprites, JPEGs and text (`src/import.rs`, `src/area_check.rs`), with a prompt before changes are lost, in `src/app.rs` and `src/app/` (the document with its history, files, prompts, menus, canvas and input), tested without a window in `tests/stage4_desktop_scale.rs`, `tests/stage4_view.rs`, `tests/stage4_select_menu.rs`, `tests/stage4_drawing_tools.rs`, `tests/stage4_path_edit.rs`, `tests/stage4_saving.rs`, `tests/stage4_views.rs`, `tests/stage4_recovery.rs` and `tests/stage4_export.rs`.
- Wire the tested tool state machines, extracted `!Draw` toolbox icons, RISC OS-inspired style menus (line width, line/fill color palette, cap/join/winding/dash, font size), grid overlay, zoom/pan canvas, and `undo::Record` command history into the native Xubuntu `eframe` window.
- Support opening & saving native DrawFiles (`.aff` / `,aff`), and copy/paste.
- **Tests:** the `tests/stage4_*.rs` files (edit commands, undo and redo, hit-testing, and saving and opening again).

- What differs between Linux, Windows and macOS is in `src/platform.rs` and `src/platform/`, with the same items for each system. Keep `cfg(target_os)` out of other files where possible.

### Stage 5 — Live Parity Verification Against `!Draw` in RPCEmu Extended
- Done: a file with every type of object, saved by the port, loads in the live `!Draw` with no errors and keeps its contents. The steps to repeat it are in `docs/re-draw-binary.md`.
- Cross-verify files created/edited in `plingdraw` by writing them into `HostFS` (`riscos_write_file` / host copy with `,aff` suffix), opening them in RISC OS `!Draw` inside RPCEmu Extended, and checking `riscos_screenshot()` + zero errors!
- **Tests:** `tests/stage5_damaged_files.rs` (files with numbers changed at random), and `tests/stage5_interop.rs` (strict Acorn DrawFile alignment, bounding-box invariant checks, and guest-loadable fixture generation).
