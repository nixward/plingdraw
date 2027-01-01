# RISC OS `!Draw` Static Resources & DrawFile (`,aff`) Format Specification

> **Evidence Scope & Methodology**
> This document records static reverse-engineering findings from the shipped RISC OS `!Draw` application bundle (`/home/nick/RPCEmu/machines/New Machine/hostfs/!Boot/RO350Hook/Apps/!Draw/`) and Acorn `DrawTutor` sample corpus (`/home/nick/RPCEmu/machines/New Machine/hostfs/Documents/UserGuide/DrawTutor/`) on this machine, inspected via `rea@7.1.0` and deterministic byte-level structural parsers.
> **Observed Facts** (backed by SHA-256 digests, REA Evidence IDs, and exact hexadecimal file offsets) are strictly separated from **Inferences & Follow-Ups** (section 7).

---

## 1. Corpus Inventory, SHA-256 Digests & REA Evidence

### 1.1 Audited Artifact Digests

| Group | File Name | Size (Bytes) | SHA-256 Digest | Role / Format |
|---|---|---:|---|---|
| `!Draw` App | `!Boot,feb` | 140 | `f9e50c84f2ad3a5d1e1dbad768571ea63f8757d4dd04518cd364880767fac419` | Obey boot script (`File$Type_AFF DrawFile`, `!Sprites`) |
| `!Draw` App | `!Help` | 157 | `3e0cdc8a47fc06edf8d796480b00709144e968ed782638b9a664f729dc261fd3` | Plain-text application overview |
| `!Draw` App | `!Run,feb` | 678 | `a89ecd439e3ad86be109670581f70b8d259638b5bb331d158f71a458df88341a` | Obey launch script (`WIMPSlot -min 288K`, `CLib 5.34`, `ColourPicker 0.15`) |
| `!Draw` App | `!RunImage,ff8` | 109,503 | `689aaa3c134c33e4744579feae7a6c4cd0b9aa00d5b3984eb322a11b60bdc0fa` | Acorn Squeeze-compressed 32-bit ARM AIF executable (`0xFF8`) |
| `!Draw` App | `!Sprites,ff9` | 1,532 | `479014fcc9fdd3b3a16ec172e4d0dd1b593953fbb66e9058f43fb9e78db84bd7` | Acorn Sprite file (`0xFF9`): Wimp iconbar & `0xAFF` filer icons (4 sprites) |
| `!Draw` App | `Messages` | 19,464 | `07073cdc1ab3fa493c351441d7a677fb8f84523ce5605efd652d3852943e135a` | Acorn MessageTrans token dictionary (`_Version:1.47 (30-Oct-26)`, 358 lines) |
| `!Draw` App | `Sprites,ff9` | 12,212 | `cd1975413476d602fe7afb978e93366d267a34d7652ea87c46af2e75185d0aed` | Acorn Sprite file (`0xFF9`): pointer, dash previews, toolbox icons (24 sprites) |
| `!Draw` App | `Templates,fec` | 6,106 | `f01a9e71c734bade3b21cceeb0860e788330fa732f6e83764dcfa59d43342183` | Acorn Wimp Template file (`0xFEC`): 13 window & dialog definitions |
| `DrawTutor` | `Sign,aff` | 472 | `6a9d7c246ff56857780eaa2ddbd0e04bf22415d9a15c2ec3a4c0f3057a13abd1` | Acorn DrawFile (`0xAFF`): hazard sign tutorial drawing (5 objects) |
| `DrawTutor` | `Map,aff` | 275,088 | `443c2c680fa7530bbbcc94ace4df1dad7f31eed7984f43c96719645bad4bd765` | Acorn DrawFile (`0xAFF`): Hardley Lake map (506 objects recursively) |
| `DrawTutor` | `Horse,ff9` | 112,184 | `0f5622ce04b039dc4bb3f3bcb500f1b010284f93ffd06ac06d84e1d5d7204169` | Acorn Sprite file (`0xFF9`): `horse` (`400×560`, Mode 27 4bpp greyscale) |
| `DrawTutor` | `LakeView,ff9` | 108,440 | `f9f3235937c66c67635f15e14a84dea4d3080e34a77bd2ef3eab51fed435f3c3` | Acorn Sprite file (`0xFF9`): `lakeview` (`542×398`, Mode 27 4bpp greyscale) |
| `DrawTutor` | `MapText` | 936 | `7d1a83a3461dbebea115edca6fefa11b6d9b9eedba1b7531d6ba667a51f05ffb` | Standalone `!Draw` TextArea markup source (`\! 1`, embedded in `Map,aff`) |

### 1.2 `!RunImage,ff8` AIF Header & REA Entropy / String Evidence

- **REA Byte-Entropy Evidence** (`ev_9728785abe18bc1cafce85516f6530dd9c23140da5096d82440e66ad931fae35`, 4,096-byte blocks):
  - Overall file entropy: **`7.7763` bits/byte** (`109,503` bytes).
  - High-entropy compressed run: offsets `0..102400` (`0x00000..0x19000`, 25 blocks, entropy `7.2607..7.7654`), carrying the Acorn `squeeze`-compressed RO+RW payload.
  - Low/medium-entropy tail: block `102400..106496` (`5.5963`) and final block `106496..109503` (`6.0433`), holding the Squeeze dictionary table and ARM self-decompression stub.
- **Observed 128-Byte ARM AIF Header (`0x00..0x44`):**

| Offset | Field | Raw Word (LE) | Decoded Meaning |
|---|---|---|---|
| `+0x00` | `CompressBL` | `0xEB006A2E` | `BL +0x1A8B8` -> file offset `0x1A8C0` (guest RAM `0x228C0`: Acorn Squeeze unpacker) |
| `+0x04` | `RelocBL` | `0xE1A00000` | `MOV R0, R0` (`NOP` — non-relocatable absolute image at `0x8000`) |
| `+0x08` | `ZeroInitBL` | `0xEB00000C` | `BL +0x30` -> file offset `0x00040` (guest RAM `0x8040`: AIF zero-init loop) |
| `+0x0C` | `EntryBL` | `0xEB00C3F6` | `BL +0x30FDC` -> unsqueezed offset `0x30FEC` (guest RAM `0x38FEC`: C runtime entry) |
| `+0x10` | `ExitInstr` | `0xEF000011` | `SWI OS_Exit` (`0x11`) |
| `+0x14` | `ROSize` | `0x00031E14` | `204,308` bytes Read-Only code/rodata (`0x8000..0x39E14`) |
| `+0x18` | `RWSize` | `0x000017C8` | `6,088` bytes Read-Write initialized data (`0x39E14..0x3B5DC`) |
| `+0x1C` | `DebugSize` | `0x00000000` | `0` bytes (stripped) |
| `+0x20` | `ZISize` | `0x00001E40` | `7,744` bytes Zero-Initialized BSS (`0x3B5DC..0x3D41C`; total image = `218,140` B) |
| `+0x24` | `DebugType` | `0x00000000` | None |
| `+0x28` | `ImageBase` | `0x00008000` | Standard RISC OS application base `0x8000` |
| `+0x2C` | `Workspace` | `0x00000000` | `0` |
| `+0x30` | `AddrMode` | `0x00000020` | `32` (32-bit addressing mode clean AIF flag!) |
| `+0x34..0x3F` | `DataBase/Rsv` | `0x00000000` | `0, 0, 0` |
| `+0x40` | `ZeroInitCode` | `0xE1A00000` | `MOV R0, R0`, followed by `SUB R12, LR, PC` (`0xE04EC00F`), etc. |

- **REA File-Strings Evidence on `!RunImage,ff8`** (`ev_0bdaed1788d1f8ed834a2df002a1755b180d41db4afc4107929057011ad4aed7`):
  - Direct uncompressed tail strings: `"Not enough memory"` at `+109172` (`0x1AA74`, Squeeze unpacker OOM error) and `"rcc 5.13"` at `+109488` (`0x1ABB0`, Norcroft/Castle ARM C compiler signature).
  - Reversed literal fragments inside the Squeeze backward bitstream expose key internal format strings before decompression:
    - Choices file serialization keys (`+77584..+77745`): reversed `"Choices file for Draw"`, `"Toolbox:1:%d"`, `"PaperLimits:"`, `"Orientation:%"`, `"GridOption"`, `"Grid...:%c"`, `"GridColour:"`, `"ZoomLock:%"`, `"UndoSize"`.
    - Default TextArea template fragments (`+58190..+58244`): reversed `"\F 0 Trinity.Medium 12"`, `"\F 1 Corpus.Medium 12"`, `"\AD/\L12"`.
    - Runtime module checks (`+101442..+101716`): reversed `RMEnsure UtilityModule 3...`, `CallASWI 0.02 RMLoad System:Modules.CallASWI`, `FPEmulator 4.03 RMLoad System:Modules.FPEmulator` (confirming ARM FPA floating-point usage!), `SharedCLibrary`.
    - Internal C symbol/debug strings (`+102395..+102411`): reversed `"draw_obj_findText..."`.

- **REA Evidence on `Templates,fec`**:
  - Byte-entropy (`ev_606e7f216c3a7ab92d36105422023f8cb0bf1d795b3b1097e60b11c2ac27af58`, 1,024-byte blocks): overall entropy **`4.8770` bits/byte** (blocks `4.1934..5.2702`), confirming uncompressed structured binary records + ASCII indirected string pools.
  - File-strings (`ev_e612db1db3c5d42ae3e684e6d692936c7cab75c875d7d9f6c5e010d1881cb54e`): 141 UTF-8/ASCII strings starting with the 13 sorted directory names at offsets `28..316` (`choices`, `close`, `dboxfile_db`, `fileInfo`, `magnifier`, `NumPoint`, `pane`, `paper`, `printerInfo`, `progInfo`, `quit`, `text`, `xfer_send`).

- **Launch Environment (`!Boot,feb` & `!Run,feb`):**
  - Registers filetype `0xAFF` as `DrawFile` (`Set File$Type_AFF DrawFile`), double-click run alias `/<Obey$Dir>`, and print alias `/<Obey$Dir> -print`.
  - Requires RISC OS `3.10+`, `SharedCLibrary 5.34+`, `ColourPicker 0.15+`, `<Wimp$ScrapDir>`, and `WIMPSlot -min 288K`.

---

## 2. Complete `Messages` Specification (`19,464` Bytes, `358` Lines)

### 2.1 File Format & Character Encoding
- Line-delimited `Token:Value` dictionary (`\n` LF line endings, 358 lines total), divided into:
  1. **UI, Error & Menu Tokens** (lines `1..158`)
  2. **`#{HelpTokens}` Interactive Help** (lines `160..352`, using escapes that the Help application expands: `\S` = `"Click SELECT to "`, `\A` = `"Click ADJUST to "`, `\R` = `"Move the pointer right to "`, `\T` = `"This is the "`, `\s` = `"SELECT"`, `\a` = `"ADJUST"`, `\d` = `"Drag ADJUST to "`, `\w` = `"window"`, `|m` / `|M` = newline, `|!|K` = character `0x8B`, the Shift arrow, `^` = `"Ctrl-"`)
  3. **`#{DictTokens}` Module Help & Version** (lines `354..358`): `_Version:1.47 (30-Oct-26)`, `*Desktop_Draw`.
- **Acorn Latin-1 Special Bytes (14 bytes total across file):**
  - `0x8B` (4 occurrences at `0x0E08`, `0x152C`, `0x1554`, `0x1565`): Acorn system-font **Shift up-arrow glyph `⇧`** (e.g. `⇧F1`, `⇧F3`, `^⇧F3`, `^⇧PRINT`).
  - `0xD7` (10 occurrences at `0x0EC2..0x0EFE`, `0x0FDA..0x0FE3`): Latin-1 multiplication sign **`×`** (`1 × 4`, `×1`, `×2`, `×3`, `×4`).

### 2.2 Complete Menu Trees & UI Hierarchy

In RISC OS `!Draw` menu syntax, `,` separates sibling items, `|` places a horizontal separator rule before the next item, and a leading `>` indicates that clicking/sliding opens a dialog box or save box.

#### A. Iconbar Menu (`Draw00` / `DrawM1`)
- Title: **`Draw`** (Iconbar sprite: `BarIcon` = `!draw`)
  1. `>Info` -> opens `progInfo` window template
  2. `Choices...` -> opens `choices` dialog template
  3. `Quit` -> quits (or opens `quit` confirmation dialog if `DrawQ1`/`DrawQ2` modified drawings exist)

#### B. Main Drawing Window Menu (`MenuD0` / `MenuD1`, Help `D0..D8`)
- Title: **`Draw`**
  1. **`Misc`** (`MenuM0` / `MenuM1`, Help `D00..D07`)
     - `>Info` (opens `progInfo`)
     - `>File` (opens `fileInfo`)
     - `New view` (opens second window onto same document)
     - `Paper limits` -> **`Paper limits`** (`MenuP0` / `MenuP1`, or `MenuP2` inside `Choices` without `Reset`):
       - `Show`, `Reset` | `Portrait`, `Landscape` | `A0`, `A1`, `A2`, `A3`, `A4`, `A5`
     - `>Print    PRINT` (opens `printerInfo` copies dialog)
     - `Zoom lock   ^L` (locks zoom to powers of 2)
     - `Undo        F8`
     - `Redo        F9`
  2. **`Save`** (`MenuSv0` / `MenuSv1`, Help `D10..D14`; default filenames `FileDr..FileTc`)
     - `>File            F3` (default name `DrawFile`, filetype `0xAFF`)
     - `>Selection      ⇧F3` (default name `Selection`, filetype `0xAFF`)
     - *(separator)*
     - `>Sprites        ^F3` (default name `Sprite`, filetype `0xFF9`, all sprites in drawing)
     - `>Text area     ^⇧F3` (default name `TextArea`, exports single selected TextArea source)
     - `>PostScript ^⇧PRINT` (default name `PostScript`, EPSF export)
     - `>JPEG Image     ^F3` *(note: shares label `^F3` in `MenuSv1`; default name `JPEGImage`)*
  3. **`Style`** (`MenuS0` / `MenuS1`, Help `D20..D2c`)
     - `Line width` -> **`Line width`** (`MenuLW0`/`MenuLW1`): `Thin` (`0` = 1 device pixel hairline), `0.25`, `0.5`, `1`, `2`, `4`, `(num)` *(writable numeric entry in points)*
     - `>Line colour` -> ColourPicker (`MenuCl1: Line colour`, supports Transparent/"None")
     - `>Fill colour` -> ColourPicker (`MenuCl2: Fill colour`, supports Transparent/"None")
     - `Line pattern` -> **`Line pattern`** (`MenuLP0`/`MenuLP1`): `None`, `pat1`, `pat2`, `pat3`, `pat4` *(rendered using 100×10 1bpp sprites from `Sprites,ff9`)*
     - `Join` -> **`Join`** (`MenuLJ0`/`MenuLJ1`): `Mitred` (0), `Round` (1), `Bevelled` (2)
     - `Start cap` (`MenuLCs`) -> `Butt` (0), `Round` (1), `Square` (2), `Triangle` (3) -> **`Cap`** (`MenuLC2`/`MenuLC3`):
       - `Width` (`MenuLG1`) -> `×1`, `×2`, `×3`, `×4`, `(num)` *(multiples of stroke width)*
       - `Height` (`MenuLG2`) -> `×1`, `×2`, `×3`, `×4`, `(num)` *(multiples of stroke width)*
     - `End cap` (`MenuLCe`) -> identical subtree to `Start cap`
     - `Winding rule` -> **`Winding rule`** (`MenuLR0`/`MenuLR1`): `Non-zero` (0), `Even-odd` (1)
     - *(separator)*
     - `Font name` -> **`Fonts`** (`MenuF0`/`MenuF1`): `System Font`, plus up to ~24 installed RISC OS outline font entries (`D280..D28n`)
     - `Font size` (`MenuLG3`) -> `8`, `10`, `12`, `14`, `20`, `(num)` *(sets both width & height in points)*
     - `Font height` (`MenuLG2`) -> `8`, `10`, `12`, `14`, `20`, `(num)` *(sets Y height independently in points for condensed/expanded text)*
     - `>Text colour` -> ColourPicker (`MenuCl4: Text colour`)
     - `>Background` -> ColourPicker (`MenuCl5: Background`, anti-aliasing hint colour)
  4. **`Enter`** (`MenuEn0` / `MenuEn1`, Help `D30..D38`)
     - `Line         ^F9` (open/closed straight path entry)
     - `Curve        ^F8` (open/closed Bézier curve path entry)
     - `Ellipse`
     - `Rectangle`
     - `Text         ^F7` (also `TAB` per `D34`)
     - *(separator)*
     - `Move` (starts a new subpath inside current path!)
     - `Complete  RETURN` (finishes active path/shape)
     - `Auto-close` (toggles open vs closed completion for Line/Curve entry)
     - `Abandon      ESC` (discards active path/shape in progress)
  5. **`Select    F6`** (`MenuSe0` / `MenuSe1`, Help `D40..D4g`; clicking `Select` itself switches to Select mode)
     - `Select all   ^A` (also `F5` in Select mode per `D40`)
     - `Clear        ^Z` (also `⇧F6` per `D41`)
     - `Duplicate    ^D`
     - `Cut          ^X`
     - `Copy         ^C` (also `F7` per `D44`)
     - `Paste        ^V`
     - `Delete       ^K` (also `⇧F8`, `DELETE`, `BACKSPACE` per `D46`)
     - `Front        ^F` (also `^F4` per `D47`)
     - `Back         ^B` (also `^⇧F4` per `D48`)
     - *(separator)*
     - `Group        ^G` (also `F4` per `D49`)
     - `Ungroup      ^U` (also `⇧F4` per `D4a`)
     - `Edit         ^E` (also `^F6` per `D4b`: enters Path-Edit mode on selected path, or opens `text` edit dialog `D4b0` on selected text line!)
     - *(separator)*
     - `Snap to grid ^S` (also `⇧F5` per `D4c`)
     - `Justify      ^J` (also `^F5` per `D4d`) -> **`Justify`** (`MenuSJ0`/`MenuSJ1`): `Left`, `Centre`, `Right` | `Top`, `Middle`, `Bottom` *(aligns objects within selected group)*
     - `Interpolate` -> **`Gradations`** (`MenuSG0`, writable integer count; morphs open/unfilled or stroked paths between 2 matching paths in a group)
     - `Grade` -> **`Gradations`** (`MenuSG0`, writable integer count; morphs geometry + colour/style gradation between 2 matching paths in a group)
     - `Convert to path` (converts selected outline-font `Text` line(s) into `Path` objects; fails with `DrawT` on System Font)
  6. **`Transform`** (`MenuSe2` / `MenuSe3`, Help `D50..D54`)
     - `Rotate` -> **`Angle`** (`MenuSA0`, writable degrees; clicking menu item applies current angle)
     - `X scale` -> **`X scaling`** (`MenuSX0`, writable factor)
     - `Y scale` -> **`Y scaling`** (`MenuSY0`, writable factor)
     - `Line scale` -> **`Line scaling`** (`MenuSL0`, writable stroke-width scale factor)
     - `Magnify` -> **`Magnify`** (`MenuSM0`, writable uniform X + Y + stroke-width scale factor)
  7. **`>Zoom`** (opens `magnifier` `N : D` zoom dialog; see section 2.3 for keyboard/mouse zoom shortcuts)
  8. **`Grid`** (`MenuGD0` / `MenuGD1`, Help `D70..D79`; clicking `Grid` item directly toggles `Show`)
     - `Show       F1` (omits shortcut in `Choices` variant `MenuGD2`)
     - `Lock      ⇧F1`
     - `Auto adjust` (automatically halves/doubles visible minor grid points at high/low zoom)
     - *(separator)*
     - `Colour` -> 16-colour Wimp palette submenu (`D73?`)
     - *(separator)*
     - `Inch` -> **`MenuGrI`**: `1 × 4` (1 in major, 4 subdivisions = 1/4 in), `1 × 16` (1/16 in), `1 × 5` (1/5 in), `1 × 10` (1/10 in), `Spacing` -> **`Inch spacing`** (`MenuGsI`, writable float), `Subdivision` -> **`Subdivisions`** (`MenuGr1`, writable int)
     - `cm` -> **`MenuGrC`**: `1 × 2` (1 cm major, 0.5 cm minor), `1 × 10` (1 mm minor), `Spacing` -> **`cm spacing`** (`MenuGsC`), `Subdivision` -> **`Subdivisions`** (`MenuGr1`)
     - `Inch (y only)` -> same `MenuGrI` presets applied vertically only (preserving X spacing, or setting isometric Y step)
     - `cm   (y only)` -> same `MenuGrC` presets applied vertically only
     - *(separator)*
     - `Rectangular`
     - `Isometric` (triangular 60°/120° isometric grid; `DrawGr: Rectangular,Isometric`)
  9. **`Toolbox  ^F1`** (toggles `pane` toolbox child window)

#### C. Path-Edit Mode Menu (`MenuEd0` / `MenuEd1`, Help `EDIT0..EDIT9`)
Replaced onto the `Select`/`Edit` slot when editing an individual path's nodes/segments:
1. `Change to curve  ^F8` (converts selected straight segment to cubic Bézier)
2. `Change to line   ^F9` (converts selected curve segment to straight line)
3. `Change to move` (takes the segment out, splitting the subpath in two; see `re-draw-binary.md`)
4. `Add point         F7` (also `^C` or `COPY` per `EDIT3`: subdivides current segment at midpoint)
5. `Delete segment    ^K` (also `⇧F8`, `DELETE`, `BACKSPACE` per `EDIT4`)
6. `Flatten join` (co-aligns tangent / collinearizes join between this segment and next)
7. `Open path` (separates the ends of a closed subpath, moving the last one)
8. `Close path` (moves the end of the subpath to its start)
9. `>Enter coordinate  F5` (opens `NumPoint` exact X/Y coordinate dialog in inches or cm)
10. `Snap to grid      ^S` (also `⇧F5` per `EDIT9`: snaps all points in current path to nearest grid point)

#### D. Startup Mode List (`MenuMo0` / `MenuMo1` in `Choices`)
`Lines` (0), `Closed lines` (1), `Curves` (2), `Closed curves` (3), `Rectangles` (4), `Ellipses` (5), `Text` (6), `Select` (7).

### 2.3 Mouse Gestures & Undocumented Shortcuts Revealed by `#{HelpTokens}`

| Context | Input Gesture / Key | Exact `!Draw` Behavior (Source Token) |
|---|---|---|
| Zooming | `^Q` / `^W` / `^D` / `^R` | Zoom out (`^Q`), Zoom in (`^W`), Reset 1:1 (`^D`), Toggle previous zoom factor (`^R`) (`D6`) |
| Zooming | `Shift + Adjust` drag / double-click | Drag zoom marquee box to zoom in; double-click `Shift+Adjust` to zoom out (`D6`, `HelpZ1`) |
| Paper Limits | `Ctrl + Select` or `Ctrl + Adjust` click/drag | Click to move paper limits; drag to resize outer or inner printable margins (`D03`) |
| Entry Tools | Click `Adjust` while in Line/Curve/Rect/Ellipse | Immediately enters **Path-Edit mode** on the last/selected path (`HelpP1`, `HelpR1`, `HelpE1`) |
| Entry Tools | Double-click `Select` / `RETURN` / `ESC` | Finishes final point & completes object (`Select` double-click or `RETURN`); abandons object (`ESC`) (`HelpP3`, `HelpT2`). For text, `RETURN` really starts another line; see `re-draw-binary.md` |
| Select Mode | Double-click `Select` | Cycles selection downward to overlapping **lower** z-order object (`HelpM2`) |
| Select Mode | Click/drag `Adjust` or `Shift + Select` | Marquee capture / toggles individual object membership in selection (`HelpM2`) |
| Path-Edit | Click `Select` on empty canvas | Leaves Path-Edit mode (`HelpM1`) |
| Path-Edit | Click `Adjust` on segment/node | Selects path element (`HelpM1`) |
| Path-Edit | Drag `Shift + Adjust` on Bézier handle | Moves the control points either side of a node together (`HelpM1`: *"move control points in pairs"*). They keep their angle and length ratio, and are not mirrored; see `re-draw-binary.md` |

### 2.4 Diagnostic, Validation & Error Tokens

- **DrawFile Structural Validator (`Chk00` = `"%s at location 16_%X"`):**
  - Header/File: `ChkH1` (*not a Draw file*), `ChkH2` (*version number too high* — major > 201), `ChkF3` (*object sizes inconsistent with file size*), `ChkU1` (*unknown object type*).
  - Object bounds/size: `ChkB1` (*bbox coordinates in wrong order*, i.e. `x0 > x1` or `y0 > y1`), `ChkO1` (*size too small*), `ChkO2` (*size too large*), `ChkO3` (*size not a multiple of 4*), `ChkO4` (*object data larger than specified size*), `ChkC1` (*bad character in string*).
  - FontTable (`0`): `ChkF1` (*more than one font table*), `ChkF2` (*font table appears after text object(s)*).
  - Path (`2`): `ChkP1` (*path must start with a move*), `ChkP2` (*invalid tag*), `ChkP3` (*does not contain any line or curve elements*), `ChkP4` (*extra data present at end of path object*).
  - Sprite (`5`): `ChkS1` (*sprite definition size inconsistent with object size*).
  - Text (`1`) & TextArea (`9`/`10`): `ChkT1` (*bad text style word*), `ChkT2` (*missing end marker `0` in text columns*), `ChkT3` (*actual column count != specified `\! <n>` or header*), `ChkT4` (*non-zero reserved words in text area*).
- **Numeric Limits (`DrawO`, `DrawO1`):** Overflow checks report maximum scale factor (`DrawO`) and maximum coordinate (`DrawO1`) formatted to `%.2f`.
- **TextArea Markup Parser (`Text00..TextV2`):** Documents the exact backslash commands supported by `!Draw` TextArea objects (see section 5.2 Type 9): `\! <version>` (must be first, `TextC1`/`TextV1`), `\F<digit> <FontName> <size> [width]` (`TextF1..TextF6`), `\A<code>` (`L`, `R`, `C`, or `D` = Left, Right, Centre, Double/full-justify, `TextA1`), `\D<cols>` (at most one `\D` column-count command, `TextD1`), `\L<leading>`, `\P<para_space>`, `\V<vertical_move>` (`TextV2`), `\C` / `\B` colour commands, `\<digit>` font switch, and mandatory trailing newline (`TextN1`).

---

## 3. Acorn Sprite (`,ff9`) Binary Layout & Lossless RGBA8 Decoding

### 3.1 Sprite Area File Header vs In-Memory Area vs DrawFile Type 5

> **Critical Offset Bias Rule:** An in-memory RISC OS Sprite Area begins with a 16-byte header (`+0: total_size`, `+4: sprite_count`, `+8: first_sprite_offset = 16`, `+12: free_offset`). When saved to a `,ff9` file on disk, **word `+0` (`total_size`) is omitted**, leaving a **12-byte file header**, while `first_sprite_offset` (`16`) and `free_offset` (`file_size + 4`) retain their in-memory values! Conversely, inside a DrawFile **Type 5 (`Sprite`)** object, there is **no Sprite Area header at all** — the 44-byte Sprite Control Block begins immediately at object offset `+24` (`0x18`).

| File Offset (`,ff9`) | Area Offset | Type | Field | Observed Values |
|---|---|---|---|---|
| `0x00` | `+0x04` | `u32` | `sprite_count` | `4` (`!Sprites,ff9`), `24` (`Sprites,ff9`), `1` (`Horse,ff9`, `LakeView,ff9`) |
| `0x04` | `+0x08` | `u32` | `first_offset` | `16` in `!Draw`'s files -> first sprite starts at `file_offset = first_offset - 4 = 12` (`0x0C`). Nine files on the disc have a larger value |
| `0x08` | `+0x0C` | `u32` | `free_offset` | Always `file_len + 4` (`1536`, `12216`, `112188`, `108444`) |

### 3.2 44-Byte Sprite Control Block (SCB)

Every sprite record at `sp_off` begins with 44 bytes (`11 × u32` little-endian):

| SCB Offset | Type | Field | Meaning & Invariants |
|---|---|---|---|
| `+0x00` | `u32` | `next_offset` | Byte stride from `sp_off` to next SCB (`sp_off + next_offset`), 4-byte aligned |
| `+0x04` | `[u8; 12]` | `name` | Lowercase ASCII name, NUL-padded (`0x00`) to 12 bytes |
| `+0x10` | `u32` | `width_words_m1` | Row stride in 32-bit words minus 1 (`row_stride_bytes = (width_words_m1 + 1) * 4`) |
| `+0x14` | `u32` | `height_rows_m1` | Image height in scanlines minus 1 (`height_px = height_rows_m1 + 1`, top-to-bottom) |
| `+0x18` | `u32` | `first_bit` | Bit index (`0..31`) of leftmost pixel in first word of each row (`0` in all `!Draw` sprites, but not in some others on the disc) |
| `+0x1C` | `u32` | `last_bit` | Inclusive bit index (`0..31`) of highest used bit in last word of each row |
| `+0x20` | `u32` | `image_offset` | Byte offset from `sp_off` to pixel data (`0x2C` = no palette; `> 0x2C` = palette present) |
| `+0x24` | `u32` | `mask_offset` | Byte offset from `sp_off` to mask data (`mask_offset == image_offset` means **no mask**, fully opaque!) |
| `+0x28` | `u32` | `mode_word` | Screen mode number or RISC OS 3.5+ mode specifier (see section 3.5) |
| `+0x2C..image_offset` | `[(u32, u32); N]` | `palette` | Optional palette: `N = (image_offset - 44) / 8` entries (`(flash_c1, flash_c2)` in `0xBBGGRRxx` format) |

**Exact Pixel Width Formula:**
$$\text{total\_used\_bits\_per\_row} = (\text{width\_words\_m1} \times 32) + (\text{last\_bit} + 1) - \text{first\_bit}$$
$$\text{width\_px} = \frac{\text{total\_used\_bits\_per\_row}}{\text{bpp}}$$

### 3.3 Complete Sprite Inventories

#### A. `!Sprites,ff9` (`1,532` Bytes, 4 Sprites)

| # | File Offset | Size | Name | Dimensions (`W×H`) | Stride | `lbit` | Mode (`bpp`, DPI) | Palette | Image Off (`Bytes`) | Mask Off (`Bytes`) |
|---:|---:|---:|---|---|---:|---:|---|---|---|
| 0 | `0x000C` | 724 B | `!draw` | `34 × 17` | 20 B | 7 | Mode 12 (`4bpp`, 90×45) | 0 B (Wimp16) | `+0x2C` (340 B) | `+0x180` (340 B) |
| 1 | `0x02E0` | 384 B | `file_aff` | `34 × 17` | 20 B | 7 | Mode 12 (`4bpp`, 90×45) | 0 B (Wimp16) | `+0x2C` (340 B) | None (`+0x2C`) |
| 2 | `0x0460` | 260 B | `sm!draw` | `18 × 9` | 12 B | 7 | Mode 12 (`4bpp`, 90×45) | 0 B (Wimp16) | `+0x2C` (108 B) | `+0x98` (108 B) |
| 3 | `0x0564` | 152 B | `small_aff` | `18 × 9` | 12 B | 7 | Mode 12 (`4bpp`, 90×45) | 0 B (Wimp16) | `+0x2C` (108 B) | None (`+0x2C`) |

*Note on Mode 12 Aspect Ratio:* Mode 12 has `xeig=1, yeig=2` (`90×45` dpi: 1 pixel = `2×4` OS units, i.e. double-height scanlines!). On a square-pixel modern display (`egui`), Mode 12 icons (`34×17`, `18×9`) must be doubled vertically to **`34×34`** and **`18×18`** to match their square RISC OS desktop appearance.

#### B. `Sprites,ff9` (`12,212` Bytes, 24 Sprites)

| # | File Offset | Size | Name | `W×H` | Stride | `lbit` | Mode (`bpp`, `xeig,yeig`) | Palette | Image (`Bytes`) | Mask (`Bytes`) | Purpose in `!Draw` |
|---:|---:|---:|---|---|---:|---:|---|---|---|---|---|
| 0 | `0x000C` | 180 B | `crosshairs` | `17×17` | 8 B | 1 | Mode 26 (`2bpp`, `1,1`) | 0 B | `+0x2C` (136 B) | None | Precision drawing cursor (hotspot `(8,8)`) |
| 1 | `0x00C0` | 364 B | `pat1` | `100×10` | 16 B | 3 | Mode 0 (`1bpp`, `1,2`) | 0 B | `+0x2C` (160 B) | `+0xCC` (160 B) | Menu preview: short dash (5px on, 4px off) |
| 2 | `0x022C` | 364 B | `pat2` | `100×10` | 16 B | 3 | Mode 0 (`1bpp`, `1,2`) | 0 B | `+0x2C` (160 B) | `+0xCC` (160 B) | Menu preview: medium dash (10px on, 8px off) |
| 3 | `0x0398` | 364 B | `pat3` | `100×10` | 16 B | 3 | Mode 0 (`1bpp`, `1,2`) | 0 B | `+0x2C` (160 B) | `+0xCC` (160 B) | Menu preview: long dash (18px on, 18px off) |
| 4 | `0x0504` | 364 B | `pat4` | `100×10` | 16 B | 3 | Mode 0 (`1bpp`, `1,2`) | 0 B | `+0x2C` (160 B) | `+0xCC` (160 B) | Menu preview: chain dot-dash (18px, 5px, 4px, 5px) |
| 5 | `0x0670` | 364 B | `none` | `100×10` | 16 B | 3 | Mode 0 (`1bpp`, `1,2`) | 0 B | `+0x2C` (160 B) | `+0xCC` (160 B) | Solid line preview (90px solid bar on row 4) |
| 6 | `0x07DC` | 588 B | `tb_line_o` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Open Line (unpressed, custom AA palette) |
| 7 | `0x0A28` | 588 B | `ptb_line_o` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Open Line (pressed, custom AA palette) |
| 8 | `0x0C74` | 588 B | `tb_line_c` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Closed Line (unpressed, custom AA palette) |
| 9 | `0x0EC0` | 588 B | `ptb_line_c` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Closed Line (pressed, custom AA palette) |
| 10 | `0x110C` | 588 B | `tb_curv_o` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Open Curve (unpressed, custom AA palette) |
| 11 | `0x1358` | 588 B | `ptb_curv_o` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Open Curve (pressed, custom AA palette) |
| 12 | `0x15A4` | 588 B | `tb_curv_c` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Closed Curve (unpressed, custom AA palette) |
| 13 | `0x17F0` | 588 B | `ptb_curv_c` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Closed Curve (pressed, custom AA palette) |
| 14 | `0x1A3C` | 588 B | `tb_move` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Subpath Move (unpressed, blue+cyan AA) |
| 15 | `0x1C88` | 588 B | `ptb_move` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Subpath Move (pressed, blue+cyan AA) |
| 16 | `0x1ED4` | 588 B | `tb_elli` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Ellipse (unpressed, custom AA palette) |
| 17 | `0x2120` | 588 B | `ptb_elli` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Ellipse (pressed, custom AA palette) |
| 18 | `0x236C` | 460 B | `tb_rect` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | **0 B (Wimp16)** | `+0x2C` (416 B) | None | Toolbox: Rectangle (unpressed, indices `0,1,2,3,4,8`) |
| 19 | `0x2538` | 460 B | `ptb_rect` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | **0 B (Wimp16)** | `+0x2C` (416 B) | None | Toolbox: Rectangle (pressed, indices `0,1,2,3,4,8`) |
| 20 | `0x2704` | 588 B | `tb_text` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Text (unpressed, 16-shade greyscale AA) |
| 21 | `0x2950` | 588 B | `ptb_text` | `32×26` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | 16 (128 B) | `+0xAC` (416 B) | None | Toolbox: Text (pressed, 16-shade greyscale AA) |
| 22 | `0x2B9C` | 524 B | `tb_select` | `32×30` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | **0 B (Wimp16)** | `+0x2C` (480 B) | None | Toolbox: Select arrow (unpressed, `0,1,2,4,8,15`) |
| 23 | `0x2DA8` | 524 B | `ptb_select` | `32×30` | 16 B | 31 | Mode 20 (`4bpp`, `1,1`) | **0 B (Wimp16)** | `+0x2C` (480 B) | None | Toolbox: Select arrow (pressed, `0,2,3,4,8,15`) |

#### C. `DrawTutor` Standalone & Embedded Sprites (`Horse,ff9` & `LakeView,ff9`)

| File | File Offset | SCB Size | Name | `W×H` | Stride | `lbit` | Mode (`bpp`, DPI) | Palette | Image (`Bytes`) | Mask |
|---|---:|---:|---|---|---:|---:|---|---|---|---|
| `Horse,ff9` | `0x000C` | 112,172 B | `horse` | `400×560` | 200 B (`w_m1=49`) | 31 | Mode 27 (`0x1B`: `4bpp`, 90×90) | 16 (`0x00000010..0xFFFFFF10` linear greyscale) | `+0xAC` (112,000 B) | None |
| `LakeView,ff9` | `0x000C` | 108,428 B | `lakeview` | `542×398` | 272 B (`w_m1=67`) | 23 | Mode 27 (`0x1B`: `4bpp`, 90×90) | 16 (`0x00000010..0xFFFFFF10` linear greyscale) | `+0xAC` (108,256 B) | None |

> **Observed Byte-Identity:** `Horse,ff9[12..112184]` is byte-for-byte identical to `Map,aff[0x00CF74..0x0285A0]` (Type 5 object at `0x00CF5C` + 24), and `LakeView,ff9[12..108440]` is byte-for-byte identical to `Map,aff[0x028650..0x042DDC]` (Type 5 object at `0x028638` + 24). Note `LakeView,ff9` exercises non-word-aligned right-edge bit truncation (`last_bit = 23`, discarding 8 bits = 2 nibbles at the end of every 272-byte row!).

### 3.4 Mode Word Decoding & Lossless Bitplane-to-RGBA8 Specification

Implemented in `src/sprite.rs`. The rules below were checked against every `,ff9` file on the
HostFS disc and the RISC OS Open [Format Of Sprite](https://riscosopen.org/wiki/documentation/show/Format%20Of%20Sprite)
and [Sprite Mode Word](https://riscosopen.org/wiki/documentation/show/Sprite%20Mode%20Word) pages.

1. **Mode Word Classification (`mode_word: u32`) — Do NOT Test Bit 0 Alone!**
   - Extract `sprite_type = (mode_word >> 27) & 0x0F`.
   - **Old Screen Mode Number (`sprite_type == 0`, i.e. `mode_word < 256`):** Can be **even OR odd** (e.g. `Mode 27 = 0x1B` in `Horse,ff9` and `LakeView,ff9`!). Lookup `(bpp, xeig, yeig)` from standard RISC OS screen mode table:
     - `1bpp` (`xeig, yeig`): Mode `0` (`1,2`), `4` (`2,2`), `18` (`1,1`), `23` (`1,1`), `25` (`1,1`), `29` (`1,1`), `33` (`1,2`), `37` (`1,2`), `41` (`1,2`), `44` (`1,2`), `50` (`2,2`).
     - `2bpp` (`xeig, yeig`): Mode `1` (`2,2`), `5` (`3,2`), `8` (`1,2`), `11` (`1,2`), `19` (`1,1`), `26` (`1,1`), `30` (`1,1`), `34` (`1,2`), `38` (`1,2`), `42` (`1,2`), `45` (`1,2`), `51` (`2,2`).
     - `4bpp` (`xeig, yeig`): Mode `2` (`3,2`), `9` (`2,2`), `12` (`1,2`), `14` (`1,2`), `16` (`1,2`), `17` (`1,2`), `20` (`1,1`), `22` (`0,1`), `27` (`1,1`), `31` (`1,1`), `35` (`1,2`), `39` (`1,2`), `43` (`1,2`), `46` (`1,2`), `48` (`2,1`), `52` (`2,2`).
     - `8bpp` (`xeig, yeig`): Mode `10` (`3,2`), `13` (`2,2`), `15` (`1,2`), `21` (`1,1`), `24` (`1,2`), `28` (`1,1`), `32` (`1,1`), `36` (`1,2`), `40` (`1,2`), `47` (`2,1`, but librosprite has `2,2`; not confirmed in RISC OS), `49` (`2,1`), `53` (`2,2`).
     - Pixel DPI: `xdpi = 180 >> xeig`, `ydpi = 180 >> yeig` (`eig=1` -> `90 dpi`).
   - **New RISC OS 3.5+ Mode Word (`sprite_type != 0` and `(mode_word & 1) == 1`):**
     - `xdpi = (mode_word >> 1) & 0x1FFF`, `ydpi = (mode_word >> 14) & 0x1FFF`.
     - `sprite_type`: `1` -> `1bpp`, `2` -> `2bpp`, `3` -> `4bpp`, `4` -> `8bpp`, `5` -> `16bpp` (`0b0_BBBBB_GGGGG_RRRRR` 1:5:5:5 RGB), `6` -> `32bpp` (`0x00BBGGRR`). Types `7`–`10` (CMYK, 24bpp, JPEG, 5:6:5) and RISC OS 5 mode words (type field `15`) are not decoded; none occur on the disc.
     - **Important Mask Difference:** Old-mode (`sprite_type == 0`) masks have the **same `bpp` and `row_stride`** as the image (`0` = transparent, any other value = opaque). New-mode (`sprite_type >= 1`) masks are **1bpp** (`1` = opaque, `0` = transparent), or **8bpp alpha** when bit 31 of the mode word is set. Their rows start at bit 0 and are padded to a whole word.

2. **Bit-Order Within Scanlines:**
   - Rows are stored **top-to-bottom** (`y = 0 .. height_px - 1`), each `row_stride = (width_words_m1 + 1) * 4` bytes.
   - Within each row, pixels are packed **LSB-first** inside little-endian 32-bit words starting at bit offset `first_bit`:
     - For `bpp <= 8`, pixel `x` starts at `bit_pos = first_bit + x * bpp`, inside byte `bit_pos >> 3` at shift `bit_pos & 7`, mask `(1 << bpp) - 1`. (For `4bpp`, low nibble `byte & 0x0F` is the left pixel, high nibble `byte >> 4` is the right pixel!)

3. **Palette & Colour Mapping to `RGBA8`:**
   - **Case 1 — Embedded Palette (`image_offset > 44`):** Each of the `N = (image_offset - 44) / 8` palette entries consists of two 32-bit ColourTrans words `(c1, c2)`. Use `c1`: `R = (c1 >> 8) & 0xFF`, `G = (c1 >> 16) & 0xFF`, `B = (c1 >> 24) & 0xFF` (ignore low byte `c1 & 0xFF`, which is `0x00` or `0x10` GCOL/tint flag). Note that **14 of the 18 toolbox sprites in `Sprites,ff9` have unique custom anti-aliased 16-colour palettes** that MUST be honored per sprite!
   - **Case 2 — No Embedded Palette (`image_offset == 44`):**
     - **`4bpp` (`tb_rect`, `ptb_rect`, `tb_select`, `ptb_select`, `!draw`, `file_aff`, `sm!draw`, `small_aff`):** Map indices `0..15` through the **Standard RISC OS Wimp 16-Colour Desktop Palette**:
       `0: #FFFFFF`, `1: #DDDDDD`, `2: #BBBBBB`, `3: #999999`, `4: #777777`, `5: #555555`, `6: #333333`, `7: #000000`, `8: #004499` (Wimp Dark Blue), `9: #EEEE00` (Yellow), `10: #00CC00` (Green), `11: #DD0000` (Red), `12: #EEEEBB` (Cream), `13: #558800` (Olive), `14: #FFBB00` (Orange), `15: #00BBFF` (Wimp Light Blue/Cyan — verified on `tb_select`'s cyan-outlined dark-blue pointer arrow!).
     - **`2bpp`:** The Wimp greys `#FFFFFF`, `#BBBBBB`, `#777777`, `#000000`. Pointer sprites such as `crosshairs` are different: the pointer hardware makes index `0` transparent and has its own colours for the rest, so code drawing a pointer must handle that itself. The colours `!Draw` uses are unknown.
     - **`1bpp` (`pat1..pat4`, `none` with 1bpp mask):** Mask bit `0` -> `RGBA(0,0,0,0)`; mask bit `1` & image bit `1` -> foreground (`#000000FF`); mask bit `1` & image bit `0` -> background (`#FFFFFFFF`).
     - **`8bpp` VIDC1 default:** With `bN` as bit `N` of the pixel, each channel is a 4-bit value times `0x11`: `R = b4 b2 b1 b0`, `G = b6 b5 b1 b0`, `B = b7 b3 b1 b0`. This equals the explicit 256-entry palette stored in 12 sprites on the disc.
   - **Case 3 — `8bpp` with 16 or 64 entries:** The low 4 or 6 bits of the pixel select an entry, then `b4` replaces the top bit of red, `b6 b5` the top two bits of green and `b7` the top bit of blue.
   - Palettes of any other unexpected length are ignored.

---

## 4. Acorn Wimp `Templates,fec` Complete Layout (`6,106` Bytes)

### 4.1 Binary Structure

Implemented in `src/template.rs`, and tested on all 38 template files on the disc.

- **File Header (`0x0000..0x0010`, 16 bytes):**
  - `+0x00`: `font_data_offset: i32 = -1` (`0xFFFFFFFF`, no outline font table in `Templates,fec`). Otherwise fonts run from there to the end of the file, 48 bytes each: width and height in sixteenths of a point, then a 40-byte name. Icons number them from 1
  - `+0x04..0x10`: `reserved: [u32; 3] = [0, 0, 0]`
- **Template Directory (`0x0010..0x014C`, `13 × 24` bytes + 4-byte `0x00000000` terminator at `0x0148`):**
  - Each 24-byte entry: `data_offset: u32`, `data_size: u32`, `entry_type: u32` (`1` = Wimp Window), `identifier: [u8; 12]` (CR `0x0D`-terminated, NUL-padded ASCII).
- **Window Definition Record (`data_offset .. data_offset + data_size`):**
  - `+0x00..0x58` (**88 bytes**): Standard `Wimp_CreateWindow` block (`vis_area: [i32; 4]`, `scroll: [i32; 2]`, `behind: i32`, `window_flags: u32`, `colours: [u8; 8]`, `work_area: [i32; 4]`, `title_flags: u32`, `work_area_flags: u32`, `sprite_area: u32`, `min_width: u16`, `min_height: u16`, `title_data: [u8; 12]`, `num_icons: u32`).
  - `+0x58 .. +0x58 + 32 * num_icons`: Array of **32-byte** `Wimp_Icon` blocks (`bbox: [i32; 4]` in window work-area OS units where `(0,0)` is top-left and Y is negative downward!, `icon_flags: u32`, `icon_data: [u8; 12]`).
  - **Indirected Data Resolution (`icon_flags & 0x100 != 0`):** In a `.fec` file, `icon_data` holds `(text_rel_offset: i32, valid_rel_offset: i32, buffer_len: u32)`, where positive offsets are **byte offsets relative to the start of that window's 88-byte record** (`-1` = null pointer), pointing to CR/NUL-terminated strings in the record's trailing string pool!

### 4.2 Directory of All 13 Window Templates

| # | Dir Off | Data Off | Size | Identifier | Title | Visible Size (OS u) | Flags | Icons | Purpose in `!Draw` |
|---:|---:|---:|---:|---|---|---|---:|---:|---|
| 0 | `0x0010` | `0x014C` | 1,434 B | `choices` | `"Draw choices"` | `728 × 556` | `0x85000012` | 28 | Startup defaults dialog (`Iconbar -> Choices...`) |
| 1 | `0x0028` | `0x06E6` | 262 B | `close` | `"Draw"` | `736 × 276` | `0x84000012` | 4 | Unsaved-drawing close prompt (`Save` / `Discard` / `Cancel`) |
| 2 | `0x0040` | `0x07EC` | 223 B | `dboxfile_db` | `"File"` | `458 × 132` | `0x84000052` | 3 | File load / insert by pathname dialog (`File name`, `OK`) |
| 3 | `0x0058` | `0x08CB` | 434 B | `fileInfo` | `"About this file"` | `550 × 248` | `0x84000012` | 8 | Document info (`Name`, `File size`, `Number of objects`, `Modified`) |
| 4 | `0x0070` | `0x0A7D` | 420 B | `magnifier` | `"Magnifier"` | `272 × 128` | `0x84000012` | 7 | Zoom ratio `M : D` dialog (`Draw -> Zoom`) |
| 5 | `0x0088` | `0x0C21` | 523 B | `NumPoint` | `"New coordinates"` | `520 × 236` | `0x84000012` | 9 | Exact point entry (`x`, `y`, `Inches`/`Centimetres`, `OK`/`Cancel`) |
| 6 | `0x00A0` | `0x0E2C` | 572 B | `pane` | `"<Untitled>"` | `64 × 476` | `0x80040032` | 9 | Floating left-hand **Toolbox** child pane (9 sprite buttons) |
| 7 | `0x00B8` | `0x1068` | 323 B | `paper` | `"<Untitled>"` | `840 × 584` | `0xFF000002` | 7 | Main **Drawing Canvas** window + 7 UI colour config dummy icons! |
| 8 | `0x00D0` | `0x11AB` | 287 B | `printerInfo` | `"Print"` | `432 × 160` | `0x84000052` | 5 | Print dialog (`Copies` default `"1"`, `Print` button) |
| 9 | `0x00E8` | `0x12CA` | 520 B | `progInfo` | `"About this program"` | `622 × 248` | `0x84000052` | 10 | App Info (`Draw`, `Object based drawing program`, `© Acorn Computers Ltd, 1993`) |
| 10 | `0x0100` | `0x14D2` | 220 B | `quit` | `"Draw"` | `736 × 276` | `0x84000012` | 3 | Quit confirmation with modified files (`Discard` / `Cancel`) |
| 11 | `0x0118` | `0x15AE` | 197 B | `text` | `"Text"` | `478 × 84` | `0x86200052` | 2 | Edit existing Text object string (`255`-byte writable field + `OK`) |
| 12 | `0x0130` | `0x1673` | 359 B | `xfer_send` | `"Save as"` | `274 × 188` | `0x84200052` | 7 | Drag-and-drop Save As dialog (draggable filetype sprite + `File name:` + `OK`) |

> **Architectural Observation:** Grid spacing/subdivision, Rotate angle, X/Y/Line scaling, Magnify factor, Gradations, Line width `(num)`, Triangle cap `(num)`, and Font size `(num)` do **not** have standalone dialog templates in `Templates,fec` — in RISC OS `!Draw`, they are **writable Wimp leaf submenus** constructed dynamically from the `Messages` tokens (`MenuGsI`, `MenuGsC`, `MenuGr1`, `MenuSA0`, `MenuSX0`, `MenuSY0`, `MenuSL0`, `MenuSM0`, `MenuSG0`, `MenuSN`).

### 4.3 Key Template Icon Layouts & Hidden UI Constants

1. **Main Drawing Window (`paper`, `@0x1068`, `840×584` OS units = `420×292` px @ 90 dpi):**
   - Standard top-level scrollable window (`wflags = 0xFF000002`: title bar, close, back, toggle-size, vertical & horizontal scrollbars, adjust-size), `work_area = (0, -1024)..(1280, 0)`, `wabg = 0` (white canvas background), `work_area_btype = 10` (`Click/Drag/Double-click` mouse reporting).
   - **Hidden UI Colour Table (`Icons 0..6`):** `!Draw` stores its seven canvas overlay colours as **7 dummy icons inside `paper`**, encoding the Wimp desktop colour index (`0..15`) in bits `28..31` (`bg` nibble) of `icon_flags` (and deleting these icons when opening a view):
     - `Icon[0]` `"skeletoncol"` (`flags=0x2700603D`, `bg=2`): **`#BBBBBB`** (Mid-Light Grey — rubber-band / skeleton drag preview)
     - `Icon[1]` `"endpointcol"` (`flags=0xF700603D`, `bg=15`): **`#00BBFF`** (Light Blue / Cyan — path anchor / endpoint square handles)
     - `Icon[2]` `"beziercol"` (`flags=0xE700603D`, `bg=14`): **`#FFBB00`** (Orange — cubic Bézier off-curve control handles)
     - `Icon[3]` `"highlightco"` (`flags=0xB700603D`, `bg=11`): **`#DD0000`** (Red — currently active/selected path node in Path-Edit mode)
     - `Icon[4]` `"gridcol"` (`flags=0x8700603D`, `bg=8`): **`#004499`** (Dark Blue — default grid points/crosses)
     - `Icon[5]` `"bboxcol"` (`flags=0xB700603D`, `bg=11`): **`#DD0000`** (Red — selection bounding box, stretch handle, and rotate handle)
     - `Icon[6]` `"papermargin"` (`flags=0x1700603D`, `bg=1`): **`#DDDDDD`** (Light Grey — paper limits & printable margin outline)

2. **Toolbox Child Pane (`pane`, `@0x0E2C`, `64×476` OS units = `32×238` px @ 90 dpi):**
   - Borderless pane window (`wflags = 0x80040032`), stacked vertically top-to-bottom (`x = 0..64`, `y = 0..-476`). Note that **Icons 5, 6, 7 are ordered out-of-Y-sequence** in the icon array — sort by Y coordinate for visual order:
     1. `y =   0 .. -52` (`32×26` px): `Icon[0]` `stb_line_o,ptb_line_o` — **Open Line**
     2. `y = -52 ..-104` (`32×26` px): `Icon[1]` `stb_line_c,ptb_line_c` — **Closed Line**
     3. `y =-104 ..-156` (`32×26` px): `Icon[2]` `stb_curv_o,ptb_curv_o` — **Open Curve**
     4. `y =-156 ..-208` (`32×26` px): `Icon[3]` `stb_curv_c,ptb_curv_c` — **Closed Curve**
     5. `y =-208 ..-260` (`32×26` px): `Icon[4]` `R5,3;stb_move,ptb_move` — **Move (new subpath)** *(momentary push button `R5,3`, not sticky mode!)*
     6. `y =-260 ..-312` (`32×26` px): `Icon[7]` `stb_elli,ptb_elli` — **Ellipse**
     7. `y =-312 ..-364` (`32×26` px): `Icon[6]` `stb_rect,ptb_rect` — **Rectangle**
     8. `y =-364 ..-416` (`32×26` px): `Icon[5]` `stb_text,ptb_text` — **Text**
     9. `y =-416 ..-476` (`32×30` px): `Icon[8]` `stb_select,ptb_select` — **Select** *(4px taller at bottom: `32×30` px)*

3. **Magnifier / Zoom Dialog (`magnifier`, `@0x0A7D`, `272×128` OS units):**
   - Two 3-digit writable numeric fields (`buf_len=4`, validation `a0-9;Pptr_write`): `Icon[0]` numerator (`x=64..124`) and `Icon[1]` denominator (`x=144..204`), separated by `:` (`Icon[6]`), flanked by Up/Down spinner buttons (`Icons 2,3` on left for numerator; `Icons 4,5` on right for denominator).
   - While `magnifier` buffers allow up to 3 digits (`1..999` in general or clamped in code), note that `choices` (`@0x014C`, `Icons 8, 9`) has **`buf_len=2`** with default text `"8"` : `"8"` (confirming single-digit `1..8 : 1..8` startup zoom range, i.e. `1:8` = 12.5% to `8:1` = 800% in Choices!).

4. **Exact Point Coordinates Dialog (`NumPoint`, `@0x0C21`, `520×236` OS units):**
   - `Icon[1]` (`x` writable float, `buf_len=12`, valid `a0-9.\-eE+;Pptr_write`, default `"1.0"`), `Icon[2]` (`y` writable float), radio group (`esg=1`) `Icon[4]` `"Centimetres"` / `Icon[3]` `"Inches"`, plus `Icon[0]` `"OK"` and `Icon[5]` `"Cancel"`.

5. **Choices Dialog (`choices`, `@0x014C`, `728×556` OS units, 28 icons):**
   - Group box `"New diagram settings"` (`Icon[19]`/`Icon[1]`):
     - `Mode selection`: display field `Icon[13]` (placeholder `"Closed paradox"`) + popup arrow `Icon[14]` (`sgright,pgright` -> opens `MenuMo1`)
     - `Show the toolbox` checkbox `Icon[18]` (`Soptoff,opton`)
     - `Paper limits`: display field `Icon[27]` (placeholder `"Moonscape, K2"`) + popup arrow `Icon[5]` (-> opens `MenuP2`)
     - `Grid`: display field `Icon[6]` (`"Rectangular"`) + popup arrow `Icon[7]` (-> opens `MenuGD2`)
     - `Zoom`: numerator `Icon[8]` (`"8"`, up/down `Icons 25,24`), `:` `Icon[26]`, denominator `Icon[9]` (`"8"`, up/down `Icons 23,22`), `Lock` checkbox `Icon[4]`
     - `Undo buffer`: writable 4-digit integer `Icon[10]` (`"9999"`, valid `A0-9`, `buf_len=5`) + `"kilobytes"` (`Icon[21]`, up/down `Icons 3,2`)
   - Action buttons: `Cancel` (`Icon[16]`) and default `Set` (`Icon[0]`).

---

## 5. Acorn DrawFile (`,aff` / `0xAFF`) Binary Format & `DrawTutor` Census

### 5.1 Coordinate System, Colour Words & File Header (40 Bytes)
- **Units & Axes:** Signed 32-bit integers (`i32`, little-endian) in **Draw units**, where **`1 pt = 640 Draw units`**, **`1 OS unit = 256 Draw units`**, **`1 inch = 46,080 Draw units`** (`72 × 640`), **`1 cm = 18,144 Draw units`** (as `!Draw` rounds it). Origin `(0, 0)` is **bottom-left (Y-up)**!
- **ColourTrans Words (`u32`):** `0xBBGGRR00` (byte 0 = `0x00` reserved/flag, byte 1 = `R`, byte 2 = `G`, byte 3 = `B`); **`0xFFFFFFFF`** = **Transparent (`None`)**.
- **40-Byte File Header (`0x00..0x28`):**
  - `+0x00..0x04`: Magic `b"Draw"` (`0x77617244`)
  - `+0x04..0x08`: `major_version: u32 = 201` (reject if `> 201` per `ChkH2`)
  - `+0x08..0x0C`: `minor_version: u32 = 0`
  - `+0x0C..0x18`: `creator_id: [u8; 12]` — space-padded ASCII, `b"Draw        "` in both `Sign,aff` and `Map,aff`
  - `+0x18..0x28`: `root_bbox: (x0, y0, x1, y1)` (`4 × i32`) — union bounding box of all drawable objects

### 5.2 Exact Binary Layout of Every DrawFile Object Type

Every object starts on a **4-byte boundary** with `object_type: u32` (`+0x00`) and `object_size: u32` (`+0x04`, total byte length including header, multiple of 4). **All object types EXCEPT Type 0 (`FontTable`) have a 16-byte bounding box `(x0, y0, x1, y1)` at `+0x08..+0x18`!**

#### Type `0` — `FontTable` (**No Bounding Box!**)
- `+0x00`: `type = 0`, `+0x04`: `size`
- `+0x08..size`: Repeated entries of `(font_id: u8, font_name_ascii_nul_terminated: [u8])`. Terminated and padded to a 4-byte boundary with `0x00` bytes (`font_id == 0` signals padding). Font ID `0` in `Text` objects always means the bitmap **System Font** (never listed in `FontTable`).

#### Type `1` — `Text` (`52 + padded_str_len` Bytes)
- `+0x00..0x18`: `type = 1`, `size`, `bbox: [i32; 4]`
- `+0x18` (`24`): `fill_colour: u32` (text foreground `0xBBGGRR00`)
- `+0x1C` (`28`): `bg_hint_colour: u32` (anti-aliasing background colour hint, typically `0xFFFFFF00`)
- `+0x20` (`32`): `text_style: u32` (bits `0..7` = `font_id: u8`; bits `8..31` = `0`, validated by `ChkT1`)
- `+0x24` (`36`): `x_size: u32` (em-width in Draw units, e.g. `7680` = `12.0 pt`)
- `+0x28` (`40`): `y_size: u32` (em-height in Draw units, e.g. `7680` = `12.0 pt`)
- `+0x2C` (`44`): `baseline_x: i32` (left baseline origin X in Draw units)
- `+0x30` (`48`): `baseline_y: i32` (baseline origin Y in Draw units)
- `+0x34..size` (`52..`): NUL-terminated Latin-1 string, zero-padded to 4-byte alignment.

#### Type `2` — `Path`
- `+0x00..0x18`: `type = 2`, `size`, `bbox: [i32; 4]`
- `+0x18` (`24`): `fill_colour: u32` (`0xFFFFFFFF` = unfilled)
- `+0x1C` (`28`): `outline_colour: u32` (`0xFFFFFFFF` = unstroked)
- `+0x20` (`32`): `outline_width: u32` (Draw units; **`0` = "Thin" 1-pixel device hairline**)
- `+0x24` (`36`): `path_style: u32` bitfield:
  - Bits `0..1`: **Join** (`0` = Mitred, `1` = Round, `2` = Bevelled)
  - Bits `2..3`: **End cap** (`0` = Butt, `1` = Round, `2` = Square, `3` = Triangle)
  - Bits `4..5`: **Start cap** (`0` = Butt, `1` = Round, `2` = Square, `3` = Triangle)
  - Bit `6` (`0x40`): **Winding rule** (`0` = Non-Zero, `1` = Even-Odd)
  - Bit `7` (`0x80`): **Dashed flag** (`1` = dash pattern header immediately follows at `+0x28`)
  - Bits `8..15`: Reserved (`0x00`)
  - Bits `16..23`: **Triangle cap width** (`u8`, in **1/16ths of `outline_width`**! Note: both `Sign,aff` and `Map,aff` store `0x10 = 16` -> `16/16 = ×1` stroke width default!)
  - Bits `24..31`: **Triangle cap length** (`u8`, in **1/16ths of `outline_width`**! Note: both `Sign,aff` and `Map,aff` store `0x20 = 32` -> `32/16 = ×2` stroke width default!)
- **Optional Dash Pattern (`+0x28`, present iff bit 7 of `path_style` is `1`):**
  - `dash_start: i32` (offset into pattern in Draw units)
  - `dash_count: u32` (`K` elements)
  - `dash_elements: [i32; K]` (alternating on/off lengths in Draw units)
- **Path Element Stream (immediately after `path_style` or `dash_elements`, until End tag `0`):**
  - `tag = 2` (**Move**): followed by `(x: i32, y: i32)` (12 bytes total; starts a new subpath)
  - `tag = 8` (**Line**): followed by `(x: i32, y: i32)` (12 bytes total)
  - `tag = 6` (**Cubic Bézier**): followed by `(x1, y1, x2, y2, x3, y3): [i32; 6]` (28 bytes total)
  - `tag = 5` (**Close subpath**): no coordinates (4 bytes total)
  - `tag = 0` (**End of path**): in disk files, last 4-byte word of the object (`pos == off + size`).

#### Type `5` — `Sprite`
- `+0x00..0x18`: `type = 5`, `size`, `bbox: [i32; 4]` (sprite image stretches to fill `(x0, y0)..(x1, y1)`)
- `+0x18..size`: Single **Acorn Sprite Control Block** + optional palette + pixel data + optional mask (`next_offset == size - 24`, validated by `ChkS1`).

#### Type `6` — `Group`
- `+0x00..0x18`: `type = 6`, `size`, `bbox: [i32; 4]`
- `+0x18..0x24` (`24..36`): `group_name: [u8; 12]` (space-padded `0x20` in `Map,aff`: `b"            "`)
- `+0x24..size` (`36..`): Concatenated child DrawFile objects (recursively parsed until `off + size`).

#### Type `9` — `TextArea` & Type `10` — `TextColumn` (Present in `Map,aff` at `0x042EA0`!)
- `+0x00..0x18`: `type = 9`, `size`, `bbox: [i32; 4]`
- `+0x18..`: One or more **Type `10` (`TextColumn`)** records, each **24 bytes** (`type = 10`, `size = 24`, `col_bbox: [i32; 4]`), terminated by a 32-bit zero word **`0x00000000`** (`ctag == 0`, validated by `ChkT2`).
- Immediately after the `0x00000000` column terminator (**16-byte footer + text**):
  - `+0`: `reserved_0: u32 = 0`, `+4`: `reserved_1: u32 = 0` (must be `0` per `ChkT4`)
  - `+8`: `default_fg_colour: u32` (`0x00000000` in `Map,aff`)
  - `+12`: `default_bg_colour: u32` (`0xFFFFFF00` in `Map,aff`)
  - `+16..end`: NUL-terminated `!Draw` markup source text (`\! 1\n...`), 0-padded to 4-byte boundary.

#### Type `11` — `!Draw` `Options` (**Exact 88-Byte Decode in `Sign,aff` & `Map,aff`**)

> **CRITICAL BINARY FORMAT FINDING — ARM FPA Mixed-Endian `f64` at `+0x20..+0x28`:**
> Words `+0x20` and `+0x24` store `grid_spacing` as a **64-bit ARM FPA (`FPEmulator`) mixed-endian IEEE-754 `double`**: `+0x20..+0x24` holds the **most-significant 32-bit word** (sign, 11-bit exponent, upper 20 mantissa bits) in little-endian (`0x3FF00000`), and `+0x24..+0x28` holds the **least-significant 32-bit word** (lower 32 mantissa bits) in little-endian (`0x00000000`)!
> In Rust, decode with:
> ```rust
> let hi = u32::from_le_bytes(buf[0x20..0x24].try_into().unwrap());
> let lo = u32::from_le_bytes(buf[0x24..0x28].try_into().unwrap());
> let grid_spacing = f64::from_bits(((hi as u64) << 32) | (lo as u64)); // -> 1.0
> ```
> Using `f64::from_le_bytes(buf[0x20..0x28])` directly yields `5.299808824e-315` (corrupt subnormal)!

| Offset | Type | Field | `Sign,aff` (`@0x0040`) | `Map,aff` (`@0x0078`) | Meaning / Encoding |
|---|---|---|---:|---:|---|
| `+0x00` (0) | `u32` | `object_type` | `11` | `11` | `!Draw` Options tag |
| `+0x04` (4) | `u32` | `object_size` | `88` | `88` | Fixed 88 bytes (`22 × 4` B) |
| `+0x08..0x18` | `[i32; 4]` | `bbox` | `[0, 0, 0, 0]` | `[0, 0, 0, 0]` | Unused zero bounding box (ignored in document bounds) |
| `+0x18` (24) | `u32` | `paper_size` | `0x00000500` | `0x00000500` | `0x100`=A0, `0x200`=A1, `0x300`=A2, `0x400`=A3, **`0x500`=A4**, `0x600`=A5 |
| `+0x1C` (28) | `u32` | `paper_limits` | `0x00000110` | `0x00000110` | Bit 0 (`0x01`)=show limits (`0`), Bit 4 (`0x10`)=landscape (`1`), Bit 8 (`0x100`)=default printer margins (`1`) |
| `+0x20` (32) | `u32` | `grid_spacing_fpa_hi` | `0x3FF00000` | `0x3FF00000` | ARM FPA `f64` high word -> **`1.0`** major grid unit |
| `+0x24` (36) | `u32` | `grid_spacing_fpa_lo` | `0x00000000` | `0x00000000` | ARM FPA `f64` low word -> **`1.0`** major grid unit |
| `+0x28` (40) | `u32` | `grid_division` | `2` | `2` | Minor subdivisions per major grid interval (`1 × 2` cm = `0.5 cm`) |
| `+0x2C` (44) | `u32` | `grid_isometric` | `0` | `0` | `0` = Rectangular, `1` = Isometric |
| `+0x30` (48) | `u32` | `grid_auto_adjust` | `0` | `0` | `0` = Off, `1` = Auto-adjust grid density with zoom |
| `+0x34` (52) | `u32` | `grid_shown` | `0` | `0` | `0` = Hidden, `1` = Visible |
| `+0x38` (56) | `u32` | `grid_locking` | `0` | `0` | `0` = Unlocked, `1` = Snap-to-grid locked |
| `+0x3C` (60) | `u32` | `grid_units` | `1` | `1` | `0` = Inches (`in`), **`1` = Centimetres (`cm`)** |
| `+0x40` (64) | `i32` | `zoom_mul` | `1` | `1` | Zoom numerator (`1..8`) |
| `+0x44` (68) | `i32` | `zoom_div` | **`2`** | **`1`** | Zoom denominator (`1..8`: `Sign,aff` opens at **`1:2` = 50%**, `Map,aff` at **`1:1` = 100%**!) |
| `+0x48` (72) | `u32` | `zoom_locking` | `0` | `0` | `0` = Off, `1` = Powers-of-two zoom lock |
| `+0x4C` (76) | `u32` | `toolbox_present` | `1` | `1` | `0` = Hidden, **`1` = Toolbox pane shown** |
| `+0x50` (80) | `u32` | `entry_mode_bit` | `0x00000080` | `0x00000080` | One-hot mode bit (`1<<0` Line, `1<<1` ClosedLine, `1<<2` Curve, `1<<3` ClosedCurve, `1<<4` Rect, `1<<5` Ellipse, `1<<6` Text, **`1<<7` (`128`) = Select**) |
| `+0x54` (84) | `u32` | `undo_buffer_bytes` | `5000` | `5000` | Undo history size in bytes (`5,000` B) |

#### Type `12` — `TransformedText` (Present in `Map,aff` at `0x0013A0` & `0x0016C0`!)
- `+0x00..0x18`: `type = 12`, `size`, `bbox: [i32; 4]`
- `+0x18..0x30` (`24..48`): **6-word Affine Matrix `[a, b, c, d, e, f]` (`[i32; 6]`)**:
  - `a, b, c, d` are **signed 16.16 fixed-point** (`val as f64 / 65536.0`); `e, f` are **Draw units** (`1/640 pt`).
  - Maps local point `(x, y)` relative to `(base_x, base_y)` (or Draw coordinate transform `x' = a*x + c*y + e`, `y' = b*x + d*y + f`; note in both `Map,aff` instances `e = 0, f = 0` and `(base_x, base_y)` at `+0x48..+0x50` gives the transformed baseline anchor `(188237, 184750)` and `(27078, 164077)` directly inside `bbox`!).
- `+0x30` (`48`): `font_flags: u32` (bit 0 = kerned, bit 1 = right-to-left, bit 2 = underlined; `0` in `Map,aff`)
- `+0x34` (`52`): `fill_colour: u32`, `+0x38` (`56`): `bg_hint_colour: u32`
- `+0x3C` (`60`): `text_style: u32` (`font_id` in bits `0..7`)
- `+0x40` (`64`): `x_size: u32`, `+0x44` (`68`): `y_size: u32`
- `+0x48` (`72`): `baseline_x: i32`, `+0x4C` (`76`): `baseline_y: i32`
- `+0x50..size` (`80..`): NUL-terminated Latin-1 text, 0-padded to 4-byte boundary.

*(Note: Type `7` `Tagged` (`+24: tag_id: u32`, `+28: enclosed_object`, optional trailing bytes) and Type `13` `TransformedSprite` (`+24..+48: [a,b,c,d,e,f]`, `+48..: SCB`) have **0 occurrences** in the `DrawTutor` corpus, but follow the same DrawFile header + 6-word matrix conventions.)*

---

## 6. Complete `DrawTutor` Corpus Census

### 6.1 `Sign,aff` (`472` Bytes — Complete Object-by-Object Map)
- **Header (`0x0000..0x0028`):** `b"Draw"`, `v201.0`, `b"Draw        "`, `root_bbox = (143871, 180159)..(291582, 327870)` (`224.80..455.60 pt` × `281.50..512.30 pt`).
1. **`0x0028` (`24` B) — Type `0` `FontTable`:** `{ 5: "Trinity.Bold" }` (padded with 3 NUL bytes).
2. **`0x0040` (`88` B) — Type `11` `Options`:** A4 Landscape, `1.0 cm` / 2 subdivisions grid (hidden, unlocked), Zoom `1:2`, Toolbox shown, Select mode, 5000 B undo (full decode in section 5.2).
3. **`0x0098` (`92` B) — Type `2` `Path` (Red Triangle):** `bbox = (162199, 222592)..(273258, 315251)`, `fill = Transparent`, `outline = 0x0000DD00` (`#DD0000` Red), `width = 2560` (`4.0 pt`), `style = 0x20100042` (Bevelled join, Butt caps, Even-Odd, solid, `tri=(16,32)`), elements: `M(217728,314592) -> L(163296,223872) -> L(272160,223872) -> L(217728,314592) -> End` *(note: unclosed 3-line triangle — exercises Butt end-caps at apex vs closed join!)*.
4. **`0x00F4` (`172` B) — Type `2` `Path` (Black Circle):** `bbox = (143871, 180159)..(291582, 327870)`, `fill = Transparent`, `outline = 0x00000000` (`#000000` Black), `width = 2560` (`4.0 pt`), `style = 0x20100042`, elements: `M(269046,202697)` + 4 cubic Bézier quadrants + `Close (5)` + `End (0)`.
5. **`0x01A0` (`56` B) — Type `1` `Text` (`"!"`):** `bbox = (213968, 231728)..(224592, 277296)`, `fg = 0x00000000`, `bg = 0xFFFFFF00`, `font = 5` (`Trinity.Bold`), `size = (64000, 64000)` (`100.0 × 100.0 pt`), `base = (208656, 232944)`, `raw = b"!\x00\x00\x00"`.

### 6.2 `Map,aff` (`275,088` Bytes — Complete Recursive Census)
- **Header (`0x0000..0x0028`):** `b"Draw"`, `v201.0`, `b"Draw        "`, `root_bbox = (23631, 15053)..(501146, 364288)` (`36.92..783.04 pt` × `23.52..569.20 pt`).
- **Recursive Object Type Counts (506 Total Objects, Max Group Nesting Depth = `3`, Zero BBox Anomalies):**

| Object Type | Top-Level Count | Recursive Total | Notes |
|---|---:|---:|---|
| `0` (`FontTable`) | 1 | **1** | `@0x000028` (`80` B): `{1: "Homerton.Bold", 2: "Trinity.Medium", 3: "Homerton.Medium", 4: "Trinity.Medium.Italic"}` |
| `11` (`Options`) | 1 | **1** | `@0x000078` (`88` B): identical to `Sign,aff` except `zoom_div = 1` (`1:1` zoom) |
| `6` (`Group`) | 12 | **118** | All 118 groups have blank 12-space name `b"            "`; max depth `3` |
| `2` (`Path`) | 10 | **355** | `355` Move (`2`), `235` Line (`8`), `867` Bézier (`6`), `62` Close (`5`), `355` End (`0`) |
| `1` (`Text`) | 9 | **25** | Compass rose (`N,E,S,W`), villages, legend, `"P"` parking sign, title |
| `12` (`TransformedText`) | 2 | **2** | `@0x0013A0` (`"R. Ley"` at `-38.27°`) & `@0x0016C0` (`"Garside Fell"` at `+40.46°`) |
| `5` (`Sprite`) | 0 | **2** | Nested in groups: `@0x00CF5C` `horse` (`112,196` B) & `@0x028638` `lakeview` (`108,452` B) |
| `9` (`TextArea`) | 1 | **1** | `@0x042EA0` (`1,008` B): embeds exact 936-byte `MapText` (`Trinity.Medium 12`, `\P10`, `\L12`) |
| `10` (`TextColumn`) | 0 | **1** | `@0x042EB8` (`24` B): single column `(29696, 236032)..(282112, 346112)` inside Type `9` |

- **Path Feature Distribution across all 355 Paths in `Map,aff`:**
  - **Path style word:** All 355 paths use `0x20100042` (`Bevelled` join, `Butt` start/end caps, `EvenOdd` winding, `dashed = false`, `tri_w = 16`, `tri_l = 32`). Zero dashed paths appear in `Sign,aff` or `Map,aff` (so Stage 1/2 unit tests MUST synthesize dashed `Path` fixtures to test bit 7!).
  - **Stroke widths (`outline_width`):** `0` / Thin (`62` paths; a zero width with an opaque outline colour draws a one-pixel line, while an unstroked shape has `outline_colour = 0xFFFFFFFF`), `256` = `0.4 pt` (`273` paths), `320` = `0.5 pt` (`3`), `384` = `0.6 pt` (`11`), `512` = `0.8 pt` (`5`), `640` = `1.0 pt` (`1`).
  - **Fill colours (6 distinct):** `Transparent` (`185`), `#FFFFFF` (`123`), `#BBBBBB` (`37`), `#000000` (`7`), `#777777` (`2`), `#00BBFF` (`0xFFBB0000`, `1` — car park / lake water accent).
  - **Outline colours (2 distinct):** `#000000` (`353`), `#00BBFF` (`0xFFBB0000`, `2` — river `R. Ley`).
- **Text & TransformedText Styles in `Map,aff`:**
  - Type `1` `Text` (25 objects): `Homerton.Bold` at `10pt` (4), `14pt` (8, including white-on-blue `"P"` at `0x001688`), `16pt` (1: `"INFORMATION"`); `Homerton.Medium` at `12pt` (6); `Trinity.Medium.Italic` at `12pt` (2), `14pt` (2), `16pt` (1), `20pt` (1: `"A circular walk around Hardley lake"`).
  - Type `12` `TransformedText` (2 objects):
    1. `@0x0013A0` (`88` B): `"R. Ley"`, font `2` (`Trinity.Medium` `12pt`), `matrix = [51455, -40587, 40587, 51455, 0, 0]` (`cos(-38.27°)=0.78514, sin(-38.27°)=-0.61931`), `base = (188237, 184750)`.
    2. `@0x0016C0` (`96` B): `"Garside Fell"`, font `3` (`Homerton.Medium` `12pt`), `matrix = [49866, 42524, -42524, 49866, 0, 0]` (`cos(40.46°)=0.76090, sin(40.46°)=0.64886`), `base = (27078, 164077)`.

---

## 7. Inferences and Follow-Ups

1. **Dash patterns, zoom limits and coordinate limits:** resolved from the unsqueezed image. See [re-draw-binary.md](re-draw-binary.md).
2. **Font Mapping on Linux (`cosmic-text`):** RISC OS core outline fonts observed in `DrawTutor` (`Trinity.Medium`, `Trinity.Medium.Italic`, `Trinity.Bold`, `Homerton.Medium`, `Homerton.Bold`, plus `Corpus.Medium` seen in `!RunImage` strings) correspond metric-wise to **Times / Nimbus Roman** (`Trinity`), **Helvetica / Liberation Sans / Nimbus Sans** (`Homerton`), and **Courier / Liberation Mono** (`Corpus`).
