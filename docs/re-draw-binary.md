# `!Draw` 1.47 binary findings

What the unsqueezed `!RunImage` shows about `!Draw`'s behaviour. File formats, menus and
templates are in [re-resources-and-formats.md](re-resources-and-formats.md).

## The image

`artifacts/draw_unsqueezed_8000.bin` is guest RAM from `0x8000`, 229,376 bytes, SHA-256
`8d62a200c316919757d06f3ece5376c889e6069551d961c7a136670c4f6770a1`. It is not in git.

To recreate it: boot `New Machine`, set a breakpoint at `0x800C`, run
`Filer_Run` on the RO350Hook `!Draw`, and dump when it halts. At that point the image is
unsqueezed but no C code has run, so the initialised data is pristine.

| Range | Contents |
|---|---|
| `0x08000..0x39E14` | Code and read-only data |
| `0x39E14..0x3B5DC` | Initialised data, including the tables below |

- Function names were stripped. 876 functions have a standard stack-frame prologue.
- SWIs go through `OS_CallASWIR12` veneers around `0x2EB90`, so SWI numbers are in literal
  pools, not in `SWI` instructions.
- Floating point is ARM FPA. Doubles are stored most significant word first.
- `artifacts/rom_draw_module_fc34f170.bin` is `!Draw` 1.46 from the RISC OS 5.30 ROM. It has
  not been analysed beyond its strings.

Read it with `ARM_OBJDUMP=<path> tools/re/annotate.py IMAGE func|refs ADDR...`.

## Constants

Implemented in `src/drawdefs.rs`. The Stage 3 tests compare the tables with the image.

| Item | Address | Value |
|---|---|---|
| Units per inch / cm | `0x120D4` | 46080 / **18144** (not 18141.7) |
| Largest coordinate | `0x121D0`, `0x27DB4` | ±7,339,776 units |
| Zoom dialog limits | `0x1C2DC` | numerator and denominator each 1 to 8 |
| Line widths | `0x3A918` | 0, 160, 320, 640, 1280, 2560 |
| Font sizes | `0x3A900` | 8, 10, 12, 14, 20 pt |
| Triangle cap sizes | `0x3A970` | 16, 32, 48, 64 (sixteenths of line width) |
| Paper heights / widths | `0x3A834` / `0x3A850` | A5 to A0, portrait |
| Grid presets, inch | `0x3AAF8`, `0x3AB48` | 1 × 4, 16, 5, 10 |
| Grid presets, cm | `0x3AB20`, `0x3AB5C` | 1 × 2, 10 |

Line patterns are at `0x3A980`, 32 bytes each: start offset, count, elements. The menu
index is mapped to them at `0x18008`. All start at offset 0.

| Pattern | Elements (Draw units) |
|---|---|
| `pat1` | 2304 × 6 |
| `pat2` | 4608 × 6 |
| `pat3` | 9216 × 6 |
| `pat4` | 9216, 2304, 2304, 2304 |

### Startup defaults

The block at `0x39D60` has the same layout as the body of an Options object after its
bounding box. A `Choices:Draw.Choices` file overrides it (`0x2DDCC`).

A4 portrait, limits hidden; grid 1 cm × 2, rectangular, hidden, unlocked, no auto-adjust;
zoom 1:1, unlocked; toolbox shown; entry mode bit 1 (closed lines); undo buffer 8192 bytes.

## Grid

Implemented in `src/grid.rs`.

### View fields

| Offset | Contents |
|---|---|
| `+0x34` | Zoom, as a double |
| `+0x44` | Flags, below |
| `+0x48 + 24*unit + 8*axis` | Spacing, as a double, in inches (unit 0) or cm (unit 1) |
| `+0x58 + 24*unit + 4*axis` | Subdivisions |
| `+0x78 + 8*axis` | Resolved spacing in Draw units |
| `+0x88 + 4*axis` | Resolved subdivisions |

| Flag bit | Meaning |
|---|---|
| 0, 1 | Show, lock |
| 2, 3 | X axis in inches, cm |
| 4, 5 | Y axis in inches, cm |
| 6, 7 | Rectangular, isometric |
| 8 | Auto-adjust |
| 9, 10 | Zoom lock, toolbox |

X and Y have separate units, spacing and subdivisions. The Options object has room for only
one set.

### Resolving (`0x173D4`)

Without auto-adjust, the spacing is converted to Draw units and nothing else changes. With it,
let `m` be the minor spacing at 1:1. The grid is changed until the zoomed minor spacing is
between `m/2` and `2m`:

1. Too sparse: double the subdivisions.
2. Too dense: halve the subdivisions if even, otherwise divide by 5 if possible.
3. Still too dense: halve, rounding down, until 1.
4. Still too dense: double the major spacing.

### Snapping (`0x17210`, when locked `0x173C4`)

- **Rectangular:** `(v + step/2) / step * step` per axis, with division truncating toward zero.
- **Isometric:** columns are `trunc(step * 0.866025404)` apart, and alternate columns are offset
  vertically by `(step + 1) / 2`. One candidate in each of the two neighbouring columns is
  compared, and the closer wins; ties go to the right. Only the Y settings are used.

### Displacement (`0x17160`)

With the grid locked, one grid step. Unlocked, a fixed (9072, 9072), or (7856, 4536) when
isometric. Used when opening a path (`0x11E84`) and in the selection code at `0x191B4` and
`0x2C498`.

## Ellipse tool

Implemented in `src/shapes.rs`.

- At startup (`0xA5C8`) a circle of radius 541,440 is built around the origin by `0x2A2C0`, as
  four Béziers with nodes at 45° to the axes and κ = 0.55228475.
- Dragging (`0x1EC1C`) scales it per axis by `(drag - centre) / 541440`. The scale is signed, so
  the start node is in the quadrant dragged towards. Results are truncated.
- **Verified:** centre (12 cm, 14 cm) dragged by (+4 cm, −4 cm) gives the circle in `Sign,aff`
  exactly, on all 13 points.

## Object checks

The table at `0x3A4D4` holds type, minimum size, maximum size, whether to check the bounding
box, and a check function. The function at `0xC880` uses it.

| Type | Minimum | Maximum | Bounding box | Check |
|---|---:|---:|---|---|
| 0 Font table | 8 | – | no | `0xC340` |
| 1 Text | 52 | – | yes | `0xC3F0` |
| 2 Path | 40 | – | yes | `0xC46C` |
| 5 Sprite | 24 | – | yes | `0xC57C` |
| 6 Group | 36 | – | yes | `0xC5A8` |
| 9 Text area | 48 | – | yes | `0xC660` |
| 11 Options | 88 | 88 | no | – |
| 12 Transformed text | 80 | – | yes | `0xC73C` |
| 13 Transformed sprite | 48 | – | yes | `0xC7B0` |
| 16 JPEG | 68 | – | yes | `0xC7D4` |
| 17 Unknown | 44 | 44 | no | – |

- Types not in the table, including 7 (tagged), are only checked for size.
- JPEG objects hold the data length at `+0x40`, and the data starts at `+0x44`.

## Located but not ported

| Address | Function |
|---|---|
| `0x1ED88` | Rotate drag: sine and cosine from normalised start and current vectors |
| `0x11A6C` | Path edit "Flatten join": aligns the control points either side of a node |
| `0x1AFF0` | Grid menu, including clamping of typed spacing |
| `0x105B0`, `0xF0B0` | Users of a second copy of `pat1` at `0x3A7F4`, probably for overlays |

## Inferences

- `0x3962C` is taken to be the C library's signed divide, from its position in the stub table
  and how it is called. The code behind it is not in the dump.
- Type 17's purpose is not known.

## Open questions

- How curve entry chooses control points.
- Hit-test tolerances, and how stretch and rotate are applied to objects.
- Whether 1.46 in ROM differs from 1.47 in any of the above.
