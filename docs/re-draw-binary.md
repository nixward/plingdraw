# `!Draw` 1.47 binary findings

What the unsqueezed `!RunImage` shows about `!Draw`'s behaviour. File formats, menus and
templates are in [re-resources-and-formats.md](re-resources-and-formats.md). Mistakes in `!Draw` that the port
fixes are in [fixes.md](fixes.md), and odd behaviour that it copies or changed is in [quirks.md](quirks.md).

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

Implemented in `src/grid.rs`, and drawn by `render_grid` in `src/render.rs`.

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

### Menu (`0x1AFF0`)

Implemented as `GridAxis::preset` and `GridAxis::typed`. **Verified** by typing spacings and
subdivisions in inches in the live program; centimetres and the presets are from the code only.

- Inch and cm set both axes. The `(y only)` entries set Y and leave X alone.
- Each axis keeps a separate spacing and subdivisions for inches and for cm. Choosing Inch or cm itself
  only changes the unit. Files store one spacing, so the other is lost on saving.
- Spacing takes up to 5 characters, digits and points; Subdivision takes 2 digits (`0x1AB54`). Clicking
  either applies both.
- The spacing is limited to between one pixel at 8:1 and the height of the screen. If a subdivision would
  be under a pixel at 8:1, there are as many as fit. No subdivisions, or 0, means 1.
- The limits always use the height of a pixel and of the screen, for X as well as Y.

### Snapping (`0x17210`, when locked `0x173C4`)

- **Rectangular:** `(v + step/2) / step * step` per axis, with division truncating toward zero.
- **Isometric:** columns are `trunc(step * 0.866025404)` apart, and alternate columns are offset
  vertically by `(step + 1) / 2`. One candidate in each of the two neighbouring columns is
  compared, and the closer wins; ties go to the right. Only the Y settings are used.

- During a rotate drag `0x17210` returns at once, so rotation never follows the grid, even if it is locked.

### Drawing (`0x175D4`)

**From the code only**, like the keys and the colour. The grid goes above the objects and the selection boxes
(`0x8EB8`), in exclusive or, so a pixel plotted twice is clear.

- **Rectangular:** a dot at every minor point and a cross at every major one. The cross is character 142, 7 pixels
  wide and 5 high. Its middle is clear, because there is a dot there too. Minor points closer than a pixel are
  drawn a pixel apart, which fills the window. Crosses closer than a pixel are left out.
- **Isometric:** a cross at each major point, with dots from it straight up and along both diagonals. It uses the
  settings for **X**, although snapping uses those for Y.
- F1 (`0x1C864`) is Show and Shift-F1 (`0x1C8A8`) is Lock. The colour, at view `+0x90`, starts as that of the
  `gridcol` icon.

### Displacement (`0x17160`)

Right and down: Y is negative. With the grid locked, one grid step. Unlocked, a fixed (9072, -9072), or
(7856, -4536) when isometric. Used when opening a path (`0x11E84`) and in the selection code at `0x191B4` and
`0x2C498`.

## Zoom

Implemented in `src/zoom.rs`. **From the code only**: none of it has been tried in the live program.

The zoom is a multiplier and a divider, each 1 to 8, at view `+0x2C` and `+0x30`. Fractions are not
simplified. The previous pair is at `+0x3C` and `+0x40`, and starts at 1:1.

| Action | Address | Result |
|---|---|---|
| `^W`, zoom in | `0xB9F4` | 1:n goes to 1:(n-1); anything else goes up one multiplier |
| `^Q`, or double-click with Shift and Adjust, zoom out | `0xB9F4` | The reverse: down to a multiplier of 1, then up one divider |
| `^D` | `0xB9F4` | 1:1 |
| `^R` | `0x1CC60` | Swaps with the previous pair |
| `^L`, Zoom lock | `0x1CBF4` | Changes the flag only |
| Zoom dialog | `0x384B4` | Any pair; numbers out of range are limited, and an empty box is 1. Clicking an arrow with Adjust goes the other way |
| Drag with Shift and Adjust | `0xB7D4` | Zooms to the box |

- **Zoom lock:** a step first moves the zoom to a power of two in the direction of 1:1 (`0xB74C`), then
  doubles or halves it. The dialog, `^D` and `^R` ignore the lock.
- **Zoom to a box:** picks the largest of the 64 pairs at which the box is smaller than the window. Of equal pairs, the
  one with the smallest multiplier is used. If none fits, the zoom stays as it is, but the window still moves to
  the box. A box with no width or no height does nothing.
- **Scrolling (`0xBB48`):** the middle of the window stays in place. Positions are truncated.
- Each change is also kept for new diagrams: see [New diagrams](#new-diagrams).

## Paper limits

Implemented in `src/paper.rs`, and drawn by `render_paper_limits` in `src/render.rs`. **From the code only**: none of it has been tried in
the live program.

| Document offset | Contents |
|---|---|
| `+0x24`, `+0x28` | Size and options, as in the Options object |
| `+0x2C` | The sheet: the chosen size and orientation, from 0, 0. Sets how far windows scroll (`0x81F4`) |
| `+0x3C` | Outer limits: the edges of the page to be printed |

Option bit 0 is Show, bit 4 is Landscape, and bit 8 is Reset, which means that the limits are the printer's.

- **Printer (`0x1F42C`):** the page is at `0x3BEE4` and the printable area at `0x3BEF4`. Without a printer, both are
  portrait A4 (`0x3ABBC`).
- **Any change in the menu (`0xBC7C`):** sets the sheet. If bit 8 is set, the outer limits become the printer's page,
  with its width and height swapped for landscape. If not, they stay as they are.
- **Inner limits (`0x1FCB4`):** the printer's margins, scaled by the size of the outer limits over that of the
  page. If the drawing and the printer differ in orientation, the margins turn a quarter anticlockwise.
- **Moving the limits:** each of these clears bit 8.

| Mouse, with Ctrl | Address | Effect |
|---|---|---|
| Click Select | `0x8AA0` | Moves the bottom left of the outer limits to the pointer |
| Click Adjust | `0x8AA0` | Moves the top right |
| Drag Select | `0x8B78` | Sets the outer limits |
| Drag Adjust | `0x8BD4` | Sets the inner limits; the margins keep their size |

- **Files:** hold the size and options, but not the limits. New diagrams always start with bit 8 set (`0xAE18`).
- **Opening a file with no Options object in a new window (`0x16330`):** picks the smallest sheet of each
  orientation that holds the top right of the drawing, then the one whose corner is nearer. If equal, landscape.
- **Drawing (`0xE600`):** four filled strips between the outer and inner limits, each at least a pixel
  wide, in the colour of the `papermargin` icon. They are drawn before the objects (`0x8DDC`). Both edges of a
  strip are included, so without margins there is a line one pixel wide.
- Changes in the menu are also kept for new diagrams: see [New diagrams](#new-diagrams).

## New diagrams

Implemented in `src/view.rs`. **From the code only**: none of it has been tried in the live program.

The settings for new diagrams are at `0x3BA80`, in the layout of the Options object. They start as the
[startup defaults](#startup-defaults), and these actions change them:

| Action | Address | Kept for new diagrams |
|---|---|---|
| Any change of zoom, including the zoom of a file when it is opened | `0xB72C` | Multiplier and divider |
| Zoom lock in the menu | `0x1BDEC` | The lock |
| `^L` | `0x1CBF4` | Nothing |
| Paper size | `0x1BD08` | The size |
| Show, Portrait, Landscape | `0x1BD90` | That option |
| Grid: Show, Lock, Auto adjust, Rectangular, Isometric | `0x1C328` | That option |
| Grid: a size or unit for both axes | `0x1B214` | The unit, and the size of Y for both axes |
| Grid: `(y only)` entries, Colour | `0x1B214`, `0x1C400` | Nothing |
| Reset | `0x1BD90` | Stored, but new diagrams always start with it set (`0xAE18`) |

- A new window takes its zoom and lock from there, and its previous zoom is 1:1 (`0xB25C`).
- It opens 500 by 400 OS units in size, scrolled to (0, 1488) (`0x3A254`). That is the top of landscape A4 at 1:1. The
  Wimp keeps it on the sheet, whose size is rounded out to whole pixels (`0x81F4`).
- The unit that is not in use starts as 1 × 4 inch or 1 × 2 cm (`0xB358`).
- The toolbox and entry mode are kept in the same way, but that is not ported. In the app the toolbox (`src/toolbox.rs`)
  starts shown, and hiding it with `^F1` lasts until the app is closed. The setting in a file is kept but not used.
- Clicks and drags that move the limits snap to the grid if it is locked (`0x8AD8`, `0x8CC8`).

## Several windows on a drawing

Implemented in `src/app.rs`: `new_view`, `swap_window` and `close_window`. **From the code only**: none of it has been tried
in the live program.

- New view in the Misc menu (`0x1BC9C`) makes another window with `0xB4B8`, the function that also makes the first one.
  It gets only the drawing, so its zoom, Zoom lock and grid are those of [new diagrams](#new-diagrams), not of the window
  where it was chosen. The port copies that window instead: see [fixes.md](fixes.md#how-a-new-view-starts).
- The paper and its limits belong to the drawing (`0xBC7C`). So do the tool, the selection and the undo buffer. The zoom,
  grid and toolbox belong to the window.
- `+0x1BC` in the drawing counts its windows. If there is more than one, the number is in every title (`0xAF68`).
- Closing a window asks about changes only if it is the last one (`0x8F8C`, `0x8EE4`).
- New windows go at the front of a list at `+0x10` of the drawing. Saving takes the zoom and grid from the first in the
  list (`0x1449C`), which is the one opened last. The port uses
  the window that is used to save: see [fixes.md](fixes.md#which-view-is-saved).

These are choices of the port:

- New view and Close view are in the View menu, and `^W` is Close view. If there is only one window, `^W` quits.
- All the windows are in one program, so they show changes at once. The first can be closed before the others. It is
  only hidden then, as `eframe` ends the program without it.
- Opening another drawing, or New, shows it in every window of the program.
- While one window has a prompt, the others do nothing but say so.
- **Verified** with real windows on a virtual X server: editing in one and undoing in the other, and closing them in order.

## Scrolling during a drag

Implemented by `View::scroll_at_edge` in `src/view.rs`, and `scroll_at_edge` in `src/app.rs`. **From the code only**:
none of it has been tried in the live program.

- **Which drags (`0x88E0`):** all those in select mode except a move (state 13), zoom boxes and both paper limits (24 to
  26), and everything in path edit. A mouse button other than Menu must be down.
- **When:** `0x886C` takes one step for each null event (`0x9840`), and also when the pointer enters or leaves a window
  (`0x9950`, `0x98F0`). `0x126E8` asks for null events only during a drag. There is no delay before the first step.
- **Step:** the zone at each edge is a twentieth of the window (`0x8938`). The window scrolls by twice the distance of
  the pointer into the zone, so by at most a tenth of its size. X and Y are separate.
- **Pointer:** for the same drags, `0x12600` keeps the pointer inside the window with `OS_Word` 21. The port treats a
  pointer outside as if it were at the edge.
- **Speed:** null events come as fast as the computer allows, so there is no rate to copy. The port takes 25 steps
  per second (`EDGE_SCROLL_INTERVAL`).
- **Scroll bars:** the `paper` template asks for both (`0xFF000002`), and the Wimp handles them without `!Draw`. The port
  uses those of `egui`, which have no arrows.

## Rectangle and ellipse entry

Implemented in `src/shape_entry.rs`, with the paths in `src/shapes.rs`. **Verified** against six
rectangles and an ellipse drawn in the live program: `tests/data/draw147_shape_entry.aff`. Every point
matches exactly.

Shapes are drawn with two clicks, not a drag. View field `+0x1C` is 20 or 22 when nothing is started
(rectangle, ellipse), and 21 or 23 while a shape follows the pointer.

| Event | Code | Effect |
|---|---|---|
| First click | `0x12C48`, `0x12CC4` | Add the whole path with every point at the pointer |
| Pointer moves | `0x1EBE8`, `0x1EC1C` | Move the points that depend on it |
| Second click, double-click, Return | `0x12F7C` | Complete the object; the tool stays active |
| Change tool | `0x8774` | The same, so the shape is kept |
| ADJUST click | `0x13698` | Complete the object, then edit it with nothing picked |
| Delete, Escape | `0x8518` | Abandon the shape |

- There is no minimum size. A double-click makes a rectangle with all its points in one place.
- New shapes have the same style as other new paths.

### Rectangle

A move, four lines and a close. From the first corner it goes across, then up or down, back across, and
returns to the start, so its direction depends on which way it was drawn.

### Ellipse

- At startup (`0xA5C8`) a circle of radius 541,440 is built around the origin by `0x2A2C0`, as
  four Béziers with nodes at 45° to the axes and κ = 0.55228475.
- Dragging (`0x1EC1C`) scales it per axis by `(drag - centre) / 541440`. The scale is signed, so
  the start node is in the quadrant dragged towards. Results are truncated.
- **Verified:** centre (12 cm, 14 cm) dragged by (+4 cm, −4 cm) gives the circle in `Sign,aff`
  exactly, on all 13 points.

## Text entry

Implemented in `src/text_entry.rs`. **Verified** against a session in the live program with system font and
outline font lines: `tests/data/draw147_text_entry_1.aff` is part-way through and `_2.aff` is the end.
Every object matches exactly. The test takes the Font Manager's measurements from the files, so that it
does not depend on Linux fonts. Editing transformed text is from the code only.

View field `+0x18` is 5. Field `+0x1C` is 5 with no caret, 6 with a caret and no text, and 7 with text.

| Event | Code | Effect |
|---|---|---|
| Click | `0x12D70` | Complete the line if it has text, then put the caret at the pointer |
| Character 32 to 255, except 127 | `0x1CCF4` | Add it at the end. Ignored with no caret |
| Delete, Backspace | `0x132FC` | Remove the last character; the caret stays |
| Return | `0x1CC04` | The same as a click one line below the start of this one |
| Double-click, ADJUST click, change tool | `0x12F7C` | Complete the line and remove the caret |
| Escape | `0x8518` | Abandon the line |

- **Return does not finish text entry**, although the `HelpT2` message says so.
- The next line is not snapped to the grid. Return on an empty line moves the caret down.
- Line spacing (`0x10334`) is the height of the font's bounding box in whole OS units. It is the font size
  for the system font, or a missing font. Trinity.Medium at 20 point moves 60 OS units.
- Lines with no text are not kept.
- With a UTF-8 alphabet, Delete removes a whole character (`0x1D92C`). The port only has Latin-1.
- New text is black on white, in the system font, 4096 × 8192 units (`0xAE88`).
- Changing the font, size or colours also changes the line being typed (`0x182BC`).

- The caret (`0x103FC`) is after the text, as high as the line spacing. In the system font it starts an eighth of the
  font size below the baseline.
- The tool is chosen with `^F7` or Tab, and Select with `F6`. Choosing the tool in use does nothing, even during a line.
- Each completed line is one undo step (`0x1D194`).

### Editing text

Edit in the Select menu opens the `text` dialog (`0x12514`) if one text or transformed text object is
selected. OK is handled at `0x22620`.

- Only the string and the bounding box change.
- An empty string deletes the object.
- The dialog holds 254 characters.

In the app, characters that a DrawFile cannot hold are left out as they are typed. `PlingDrawApp::text_prompt` in `src/app/prompts.rs`.

## Messages and menus

Implemented in `src/messages.rs`. `!Draw` uses `MessageTrans` only to load the file (`0x2EE90`) and looks up
tokens itself (`0x2F008`).

- Any control character ends a line. Lines starting with `#` or a space are ignored.
- `/` separates alternative tokens, `?` matches any character, case matters, and the first match wins.
- The caller can ask for `token:default` (`0x2F108`). The library's own messages are tried next, then the
  default, then the token itself.
- In `!Draw`, `?` also matches the end of the token asked for, so asking for `CHG` can find `CHG?40`. The
  port does not do this: see [fixes.md](fixes.md).
- Menu descriptions are split at `0x35CDC`. Before a name, `!` is a tick, `~` is shaded, `>` is a dialog box
  and `#` sets a fourth flag. Quoted names are allowed, but `!Draw` has none and the port does not read them.

## Line and curve entry

Implemented in `src/path_entry.rs`. **Verified** against paths drawn in the live program:
`tests/data/draw147_path_entry.aff` holds an open, a closed and a mixed line/curve path, one
with a deleted point and one with two subpaths. The tests replay the clicks.

The last segment of the path follows the pointer. View field `+0x1C` is the state:

| State | Meaning |
|---:|---|
| 0 | Nothing entered |
| 1 | Between subpaths; the next click is a move |
| 2, 3, 4 | One, two, or more segments in this subpath, counting the one being dragged |

Fields `+0x94` to `+0xA0` are the offsets of the last four elements, `+0x8C` the subpath's move
and `+0x90` its first segment. `+0x20` bit 0 is curved and bit 1 is closed.

### Control points

- **Fit** (`0x13DC0`): control points one third of the way along the chord, by integer division.
- **Smooth** (`0x13D24`): adjusts the two control points beside the node where segments A–N and
  N–B meet. All results are truncated.
  - Two curves (`0x13AD8`): reflect A through N to distance |NB|, giving R. The handle on N–B is
    N + (B − R) · |NB| / 3|RB|. The handle on A–N is found the same way from the other side.
    Lengths under 0.1 count as zero.
  - Line then curve (`0x13C50`): the handle continues the line, N + (N − A) · |NB| / 3|AN|.
  - Two lines: nothing.

### Events

| Event | Code | Effect |
|---|---|---|
| Pointer moves | `0x1EB64` | Move the last segment's end, fit it, then smooth its first node |
| Click | `0x128CC` | Add an empty segment, then smooth the new node |
| Change tool | `0x139F4` | Convert the last segment, fit and smooth |
| Delete | `0x13288` | Remove the last fixed point; between subpaths, reopen the previous one (`0x13140`) |
| Move | `0x13760` | From state 3 up, end the subpath |
| Double-click, Return | `0x12F7C` | End the subpath and complete the object |

The path is drawn in thin lines, with the same squares as in [path edit](#path-edit) on the points already placed, but not
on the end that follows the pointer (`0xF0B0`). The control points that can still change have squares and lines too: the
first one of the last segment, and the second one of the segment before. Rectangles and ellipses have no squares
(`0xF810`). This is from the code only. `PathEntry::marks` in `src/path_entry.rs`.

In the app, `src/draw_tool.rs` connects these tools and the shapes to the mouse and keys. Changing from a path tool to
another kind of tool completes the path, as for shapes (`0x8774`, from the code only). ADJUST completes the path and
goes on to edit it: see [Path edit](#path-edit). The app starts with the Select tool and Auto-close off, not with closed lines.

Ending an open subpath removes the last segment. Ending a closed one (`0x12EB4`) moves its end to
the start, adds a close and smooths both its nodes without fitting it again.

New paths have no fill, a black outline of width 0, bevelled joins, even-odd winding and a
16 × 32 triangle cap size (style word `0x20100042`).

## Selection

Implemented in `src/selection.rs`. The selection block pointer is at `0x3ABE0`: view, count,
capacity, then object offsets in ascending order.

### Hit testing

- Objects are hit by **bounding box**, edges included, never by outline. Types 1, 2, 5, 6, 9, 10,
  12, 13 and 16 can be hit. A tagged object uses the box of the object inside it.
- `0x1E810` widens thin boxes, separately in X and Y. Under a pixel, the low edge moves out by a
  pixel. If the size is then exactly a pixel, the high edge does too. The pixel size is not
  scaled by the zoom.
- `0x2033C` tests selected objects, topmost first: box (1), rotate handle (2), stretch handle (3).
  Handles are 16 OS units square on screen, outside the top right and bottom right corners.
- `0x1F360` decides which objects can rotate. System font text, text areas and tagged objects
  cannot; a group can if anything in it can.
- `0x1F15C` finds the next object below a given one, wrapping to the topmost.

### Actions

| Action | Code | Effect |
|---|---|---|
| SELECT click | `0x20A3C` | On a selected object or its handles, nothing. Otherwise select only the topmost object, or nothing |
| ADJUST click | `0x20D44` | Remove a selected object, or add the topmost. Handles do nothing |
| SELECT double-click | `0x20AD4` | Replace the object with the next one below |
| SELECT drag | `0x20B68` | Move, rotate or stretch from a selected object, otherwise pull out a box |
| ADJUST drag | `0x20DEC` | Pull out a box, only if something is selected and the pointer is not on it |
| End of box | `0x20E94` | Add every object the box touches, or with Shift, only those inside it |

- The Wimp reports a click when the button is pressed, so a drag can start on an object that was not selected.
  `src/select_tool.rs` has the drags, and `src/app.rs` the buttons.
- Selection and zoom boxes do not snap to a locked grid (`0x8CAC`, `0x8A44`).
- Each selected object has a dashed box, with handles drawn in solid lines (`0xFA00`).
- Escape drops a drag (`0x1C660`).
- Box, rotate and stretch drags scroll the window: see [Scrolling during a drag](#scrolling-during-a-drag).
- A box never removes objects. A SELECT box starts empty because the click before it cleared the
  selection.
- **Verified** live: box picking, topmost first, double-click, ADJUST adding, both kinds of box
  without Shift. The rest, including Shift, handle sizes and widening, is from the code only.

### Columns of text areas

**From the code only.** A double-click on a selected text area with several columns replaces it in the selection with the
column at the pointer (`0x26C1C`), which is an object of type 10 inside it.

- A column can be moved (`0x27014`) and stretched from its own top left (`0x28158`). Turning it has no effect (`0x277B4`),
  and it has no handle for that. If its text area is selected too, only the area changes (`0x26BD4`).
- The box of the area is then worked out again (`0x26B80`): the box round all the columns, 9216 units larger on each side if
  there are several (`0x26AAC`).
- Another double-click goes back to the area: see [fixes.md](fixes.md#double-clicking-a-column-of-a-text-area).

In the app, `Selection` in `src/selection.rs` holds the area and the number of the column. Other commands, such as Delete and
Copy, act on the whole area. What `!Draw` does with them has not been checked. The text says how many columns there are, so one
could not be deleted by itself without changing it.

## Path edit

Implemented in `src/path_edit.rs`, and connected to the mouse, keys and menus in `src/point_tool.rs` and `src/app.rs`.
**Verified** against a session in the live
program with ten drags on two paths: `tests/data/draw147_path_edit.aff` is the result, and every point
matches exactly. The size of the pointer box, zoom, the 256 unit limit and what hides a path are from
the code only.

View field `+0x18` is 16. The state is a 64 byte block at `+0x1C0`:

| Offset | Contents |
|---|---|
| `+0x1C0` | What was hit: 1 the path only, 4 move, 5 line end, 6 and 7 control points, 8 curve end |
| `+0x1C4`, `+0x1C8` | Path object, or -1 |
| `+0x1CC`, `+0x1D0`, `+0x1D4` | The subpath's move, the element before, the element picked |
| `+0x1D8` | The point picked |
| `+0x1DC` to `+0x1E8` | While dragging: the point, then up to three that go with it |
| `+0x1F0`, `+0x1F8` | While dragging a pair: ratio of lengths, difference of angles |
| `+0x200`, `+0x204` | Mode and entry flags to go back to |

### Picking (`0x10884`)

- **Only points are tested, never lines or curves.** The segment picked is the one the point belongs to,
  and it is drawn in red.
- A point is hit if it is in a box 16 OS units each way from the pointer (`0xBE1C`), edges included. The
  box is the same size on screen at any zoom.
- The search does not stop at a match, so the **last** point in the path wins, not the nearest. In a
  closed path that is the last segment, not the move under it. Within a curve the order is second
  control point, first control point, end.
- With no point hit, the path itself is hit if its bounding box touches the pointer box. The last point
  picked stays picked, but cannot be dragged from there.

### Actions

| Action | Code | Effect |
|---|---|---|
| ADJUST click with a drawing tool | `0x13698` | If nothing is entered, edit the topmost object if it is a path. Otherwise finish the object and edit it |
| Edit in the Select menu | `0x115BC` | Edit the path, with nothing picked |
| ADJUST click | `0x10EF8` | Pick a point; off the path, edit the topmost object there, or leave if it is not a path |
| ADJUST double-click | `0x10F9C` | Edit the topmost *other* path there (`0x10CB0`). Does nothing if editing began in select mode |
| ADJUST drag | `0x11464` | Pick a point and move it: state 17 |
| Shift-ADJUST drag | `0x114CC` | The same, with control points in pairs: state 18 or 19 |
| SELECT click | `0x10E98` | Leave, wherever it is. The path is selected again if editing began in select mode |

- Double-clicking alternates between the top two of a stack of paths and never reaches a third.
- Shift makes no difference to ADJUST clicks. Dragging with Ctrl sets the paper limits, and leaves path edit first
  (`0x921C`).
- No button of the toolbox is pressed (`0x1CD70`). Choosing a tool, even the one in use before, leaves without
  selecting the path (`0x10E6C`).
- Escape only drops a drag (`0x8518`), and Return does nothing.
- All of it, from entering to leaving, is one step for undo. `0x10EA4` starts the step, `0x10AF0` records the path before
  and `0x10D84` after. Nothing can be undone meanwhile (`0x29F38`).
- The path is drawn in thin lines, with a square 16 OS units wide on each point (`0xF1D0`, `0xEB98`): light blue on
  ends, orange on control points, which are joined to their ends by lines. The picked segment and its end are red. All
  this is from the code only.
- The path itself is not drawn meanwhile. `0x8DF0` draws the objects before it and then those after it, so its fill, width
  and colours are only seen again on leaving. From the code only.
- Bounding boxes are only recalculated on leaving or changing path (`0x10D84`), so picking uses the old
  box until then.

### Dragging

`0x11138` finds the points that go together, `0x1E894` moves them, and `0x1E948` moves pairs.

- The point jumps to the pointer, snapped if the grid is locked. The pointer is not snapped for picking.
- An end point takes the control points on both sides with it. If a close follows it, the subpath's move
  goes to the same place.
- A control point moves alone, or with Shift takes the one across the node with it. They are **not
  mirrored**: the angle between them and the ratio of their lengths stay the same. If the dragged one
  starts under 256 units long, the lengths become equal.
- Shift has no effect if the segment across the node is a line.
- The first control point of a subpath is paired with the last one even if the subpath is open
  (`0x11094`), so the far end of an open path turns too.
- Cancelling (`0x8518`) leaves the point where it is.

### Menu (`0x18B24`)

Implemented in `src/path_menu.rs`. **Verified** by choosing every entry in the live program, on 25
paths: `tests/data/draw147_path_menu_before.aff` and `_after.aff`. Every point matches exactly, except
that dividing a curve can differ by one unit, and for one bug that the port fixes. The greyed out entries match too. The limits on coordinates,
centimetres, and snapping to an isometric grid are from the code only.

| Entry | Code | Effect |
|---|---|---|
| Change to curve, line | `0x137E8` | A new curve is straight, with control points at thirds. On a move, joins the two subpaths |
| Change to move | `0x138E8` | Splits the subpath, taking out the segment |
| Add point | `0x117B0` | Divides the segment at its middle; the first half stays picked |
| Delete segment | `0x118EC` | The segments either side then meet |
| Flatten join | `0x11A6C` | Lines up the control points where the segment meets the next |
| Open path | `0x11E84` | Removes the close, and moves the end by the displacement at `0x17160` |
| Close path | `0x11F2C` | Moves the end to the start and adds a close; no new segment |
| Enter coordinate (`F5`) | `0x121E0` | Moves the point as a drag without Shift does |
| Snap to grid | `0x123EC` | Snaps every end point in the path; control points keep their offsets |

The keys (`0x1C554`) are `^F8` and `^F9` for curve and line, `F7` or `^C` for Add point, `^K`, `⇧F8`, Delete or Backspace
for Delete segment, `F5`, and `^S` or `⇧F5` for Snap to grid. They are in `POINT_SHORTCUTS` in `src/shortcuts.rs`, without
`^S`, which is Save in the port.

`0x18968` decides which entries are available, for the menu and for the keys:

- Curve and line need the other kind of segment, or a move straight after an open subpath.
- Move needs a segment before and after in the same subpath, so not the first or last.
- Snap to grid needs the grid to be shown or locked, but no point picked.
- Delete segment and Flatten join are available on a move, but do nothing.

Details:

- **Change to move on a closed subpath** makes two closed subpaths, both from the original start. A curve
  becomes a line.
- **Deleting the last segment of a closed subpath** moves the start to where that segment began. A subpath
  with one segment is removed, and a path with nothing left is deleted, which leaves path edit with nothing
  selected.
- **Flattening two curves** turns both control points to the average of their directions. A curve beside a
  line continues it. Lengths do not change. At the end of a closed subpath the next segment is the first.
- Opening and closing move the end without the control point beside it.
- The dialog shows six decimals, in inches at first. Numbers over the largest coordinate are an error;
  those not between -2,155,236 and 4,310,472 are ignored.
- `!Draw` does not update its record of what was picked after most changes, so it can go on to use a
  stale one. The port does not: see [fixes.md](fixes.md).

Change to move on a curve in an open subpath has a bug, which the port fixes: see [fixes.md](fixes.md).

## Select menu

Implemented in `src/arrange.rs`, except where noted. **Verified** against a session in the live program,
one file for each step: `tests/data/draw147_arrange_*.aff`, starting from `draw147_transform_0.aff`. Every
object matches exactly. Text areas, JPEGs, transformed objects, isometric snapping and ungrouping several
groups at once are from the code only.

The handler at `0x191B4` serves both this menu and Transform.

| Entry | Code | Effect |
|---|---|---|
| Select all | `0x209EC` | `PlingDrawApp::select_all` in `src/app.rs`, which also changes to the Select tool. Whether `!Draw` does is not checked |
| Clear | `0x20E6C` | `Selection::clear` |
| Duplicate | `0x21938` | Copies to the front, moved by the displacement at `0x17160`; the copies become selected |
| Cut, Copy, Paste | `0x15FA8`, `0x2B398` | See below; `src/clipboard.rs` |
| Delete | `0x21808` | |
| Front, Back | `0x21918`, `0x21928` | Moves the selection, keeping its order |
| Group | `0x21A6C` | New group at the front, in the same order, with 12 spaces for a name |
| Ungroup | `0x21B88` | Puts the contents where the group was, and selects them. One level only |
| Edit | `0x115BC`, `0x12514` | Path edit or the text dialog |
| Snap to grid | `0x28DF0` | See below |
| Justify | `0x211AC` | See below |
| Interpolate, Grade | `0x23444` | See below; `src/blend.rs` |
| Convert to path | `0x23B90` | See below; `src/to_path.rs` |

`0x18FA4` decides which entries are available, from what `0x18518` finds in the selection:

- Group needs two or more objects. Ungroup and Justify need a group among them.
- Edit needs exactly one object, a path or text.
- Snap to grid needs the grid to be shown or locked.
- Interpolate and Grade need one object that passes the check at `0x22AE4`.
- Convert to path needs a group, or text that is not in the system font.

Details:

- **Back** stops after the font table, options and type 17 objects, which stay first in the file.
- **Snap to grid** moves each object as a whole (`0x287F4`). The point put on the grid is the baseline of
  text, the first point of a path, or the top left of the bounding box for the rest. The contents of a
  group keep their places within it.
- **Justify** moves the direct contents of each selected group to an edge or the middle of the group's box
  as it was before. A group inside moves as a whole. The box is then recalculated. Middles are truncated
  before they are subtracted. Clicking Justify itself, or `^J`, repeats the last choice.

### Interpolate and Grade

Implemented in `src/blend.rs`. **Verified** against both commands on open and closed paths, with 7
gradations: `tests/data/draw147_blend_before.aff` and `_after.aff`. Coordinates, colours, widths and
styles match exactly. Boxes are within 15 units, or a tenth of a point for the dashed ones. The limits on the count are from the code only.

The group must hold exactly two paths with the same elements in the same order (`0x22AE4`). A line matches
a curve, and is then treated as a curve with both control points at its end (`0x22D04`).

- The count is limited to 255, and nothing happens below 2 (`0x19470`). The menu starts at 8.
- The old group is replaced by a new one at the front, named with spaces, holding one path for each
  gradation.
- **Open paths** become bands, the same for both commands. Band `i` of `n` follows the edge at `i / n`, a
  line, the edge at `(i + 1) / n` backwards, and a line to the start. It has no close element.
- **Closed paths, Interpolate:** the same two edges as separate subpaths, which leaves a ring.
- **Closed paths, Grade:** one solid shape at `i / (n - 1)`, so the last is exactly the second path.
- Grade swaps the paths if the second's box is strictly around the first's (`0x23338`), so that the larger
  is behind.

| Value | Calculation |
|---|---|
| Coordinates, line width, cap sizes | `(b - a) * i / n + 0.5 + a`, truncated (`0x22BEC`) |
| Fill and outline, each channel | `a + (i * (b - a) + (n - 1) / 2) / (n - 1)`, in integers (`0x22E20`) |
| Winding rule, join, cap styles, dashes | From the first path, after any swap |

- If one colour is transparent, white is used for a fill and black for an outline. If both are, the result is.
- Colours reach the second path's, but line widths and cap sizes stop one step short.
- Rounding is wrong for negative numbers. A channel that decreases can end one too high.
- The size of the result is worked out before the swap (`0x234AC`), which should go wrong when the dashes
  differ: see [fixes.md](fixes.md).

### Cut, Copy and Paste

Implemented in `src/clipboard.rs`. **Verified** against a session in the live program that used each command,
with four drawings: `tests/data/draw147_clipboard_*.aff`. Every object matches exactly. Pasting from other
programs and the locked grid are from the code only.

- **Copy** makes a DrawFile in memory (`0x15E08`), at `0x3AE28` with its size after it: a header, a table of
  only the fonts used, and the selected objects. It has no options. Nothing changes if nothing is selected.
- **Cut** is Copy then Delete. `!Draw` does not check that the copy worked, so with no memory left the
  objects would be lost. The port's copy cannot fail.
- **Paste** puts the new objects at the front and selects them. Their bottom left goes at:
  1. the bottom left of the selection, which they replace;
  2. the pointer if nothing is selected, snapped if the grid is locked. For the menu this is where the menu
     was opened;
  3. where they were copied from, if the drawing is otherwise empty (`0x168D4` is skipped).
- Pasting abandons a path being entered, but the tool does not change. The new objects are selected even
  if the tool is not Select, and Cut works on them.
- Fonts are matched by name, ignoring case (`0x19C6C`). `!Draw` numbers fonts across all its drawings, so its
  numbers can differ from the port's, which numbers them in each drawing.
- From other programs it takes DrawFiles, sprites, JPEGs and text (`0x2B22C`). The options of a DrawFile are
  used if the drawing is empty. The port's Paste only takes DrawFiles, and ignores their options.

In the app, pasting does not replace the selection: see [fixes.md](fixes.md#keys-changed-to-those-of-other-programs).
`src/desktop_clipboard.rs` shares a copy with the desktop as a DrawFile (`image/x-drawfile`), an SVG and a PNG, so that it
can be pasted in other windows and programs. There is a line of text too, because `egui` does not report `^V` without it.
Files over 8 MB are left out, as the X server refuses large ones, and then only the same window can paste the objects.
Like most programs on X11, the app has to stay open for others to paste, unless there is a clipboard manager.
The menu, the keys and undo are in `src/app.rs`, with the keys in `src/shortcuts.rs`. Each command is one step for
undo. Edit is Edit points or Edit text in the app (`^E` or `^F6`).

### Convert to path

Implemented in `src/to_path.rs`. **Verified** against one conversion of a file with plain and transformed
text, alone and in groups: `tests/data/draw147_to_path_before.aff` and `_after.aff`. Everything matches
exactly except the boxes of curved letters, for the reason given under [Bounding boxes](#bounding-boxes-0x1e478).

`0x23970` goes through each selected object and the contents of groups. `0x236E4` converts one text object:

- It draws the text at 1:1 with the Font Manager's output sent to a buffer (`Font_SwitchOutputToBuffer`), first
  to find the size and then for real.
- The result is a path for each character that has ink, in the text's colour, with no outline and the even-odd
  winding rule.
- The paths go in a group named with spaces, which takes the text's place. The group is left out if there is
  only one path.
- The converted objects stay selected, and all boxes in the selection are recalculated.
- System font text, text areas and tagged objects do not change.

The port gets the outlines from `DrawingFonts` (see [Drawing text](#drawing-text)), so the points are those of a
Linux font. Text in a missing font is not changed, unlike in `!Draw`:
see [fixes.md](fixes.md).

## Style menu

Implemented in `src/style.rs`. **Verified** against a session in the live program that changed two paths,
plain and transformed text, sprites, a group and a text area together, then drew a rectangle and some text:
`tests/data/draw147_style_*.aff`. Everything matches exactly except boxes, and one line width (see [RPCEmu floating point](#rpcemu-floating-point)).

The handler is part of `0x1BB64`. Every entry becomes a number and a value for `0x182BC`, which changes the
selection, or the line of text being typed, and then **always** changes the style for new objects as well.

| Number | Entry | View field | Path | Text | Transformed text | Text area |
|---:|---|---|---|---|---|---|
| 0 | Line width | `+0x50` | `+0x20` | | | |
| 1 | Line colour | `+0x54` | `+0x1C` | | | |
| 2 | Fill colour | `+0x58` | `+0x18` | | | |
| 3 | Line pattern | `+0x5C` | see below | | | |
| 4 | Join | `+0x60` | style bits 0-1 | | | |
| 5 | Start cap | `+0x68` | style bits 4-5 | | | |
| 6 | End cap | `+0x64` | style bits 2-3 | | | |
| 7 | Cap width | `+0x70` | style bits 16-23 | | | |
| 8 | Cap height | `+0x74` | style bits 24-31 | | | |
| 9 | Winding rule | `+0x6C` | style bit 6 | | | |
| 11 | Font name | `+0x78` | | `+0x20` | `+0x3C`, unless 0 | |
| 12 | Font size | `+0x7C`, `+0x80` | | `+0x24`, `+0x28` | `+0x40`, `+0x44` | |
| 13 | Font height | `+0x80` | | `+0x28` | `+0x44` | |
| 14 | Text colour | `+0x84` | | `+0x18` | `+0x34` | after the columns, `+0x0C` |
| 15 | Background | `+0x88` | | `+0x1C` | `+0x38` | after the columns, `+0x10` |

- The functions for each object type are at `0x3ABE4`. Contents of groups change too. Tagged objects do not.
- Line pattern has its own function, `0x22134`, because it changes the size of the object.
- Transformed text cannot use the system font, so it keeps the font it has.
- Choosing a width or height under Triangle also chooses the triangle cap. Both ends of a path share them.
- A path already being entered keeps the style it was started with. This is from the code only.

Typed numbers are truncated. Those out of range are ignored, with no error:

| Entry | Code | Units | Range |
|---|---|---|---|
| Line width | `0x19F94` | 640 to the point | 0 to under 1000 point |
| Font size, height | `0x19E28` | 640 to the point | 1 to under 1000 point |
| Cap width, height | `0x1A0EC` | 16 to the line width | 0 to under 16 times |

### What the menu shows

`0x18200` finds the style to show, and `0x1A454` ticks and greys out the entries.

- In select mode the style comes from the selection. Each object replaces what the one before it set, so the
  last one wins. Entries for kinds of object that are not selected are greyed out, and with nothing selected
  they all are.
- Text areas allow Text colour and Background, but not the font entries.
- A dash pattern that is not one of the presets is shown as no pattern (`0x18040`).
- With other tools, the style for new objects is shown.

### In the app

`src/style_menu.rs` shows the menu. A choice with something selected is one undo step (`0x1BEB0`), and a cap size is one
step with the triangle cap it chooses. The step holds only the objects, not the style for new ones. These parts differ from
`!Draw`:

- A panel beside the drawing shows the same entries, each with the value in use (`style_panel`). It leaves out parts that the
  menu greys out. It can be hidden.
- The line patterns have names, not pictures.
- Colours can be chosen from the desktop palette, or mixed and used with OK, instead of in the ColourPicker.
- The fonts are those in the RISC OS ROM that have a match installed on Linux.
- Fonts are numbered in each drawing (`DrawingFonts::number` in `src/fonts.rs`), and undo does not remove them.

## Move

Implemented in `src/transform.rs`. **Verified** against two drags made in the live program, one free
and one with the grid locked: `tests/data/draw147_move_1.aff` to `_3.aff`. Every object matches
exactly, bounding boxes included. Text areas, JPEGs, tagged objects and dropping on another window
are from the code only.

| Event | Code | Effect |
|---|---|---|
| Start | `0x20C40` | State 13; clear the offset at `0x3A248` |
| Pointer moves | `0x1ED48` | Add the pointer's movement to the offset |
| Release | `0x1F01C` | Apply the offset with `0x27248`, which also records it for undo |
| Cancel | `0x8518` | Drop the state; the objects have not changed yet |

- With the grid locked, the start and all later positions are snapped, so the offset is a whole number
  of grid steps. Objects off the grid stay off it by the same amount.
- While dragging, each selected object is shown as its bounding box (`0xF37C`).
- The window does not scroll during a move, unlike other drags in select mode (`0x88F0`).
- Releasing over another drawing's window copies the selection there instead (`0x2C498`). Not ported.
- The table at `0x3AC60` has a function for each object type. All of them add the offset to the bounding
  box and to every position in the object. There is no size limit.
- The dispatcher at `0x202B8` ignores tagged objects, so they can be selected but not moved.
- `0x1E478` recalculates the bounding boxes afterwards. The port shifts them instead, which was the
  same for every object tried. It would differ for a file whose boxes were wrong to begin with.

## Rotate and stretch

Implemented in `src/transform.rs`. **Verified** against five drags made in the live program, with
two paths, outline and system font text, a sprite and a mixed group selected:
`tests/data/draw147_transform_0.aff` to `_5.aff` are the file before and after each. JPEGs, text
areas and the size limit are from the code only.

### Drags

The handle's object only sets the angle or the scale; both then apply to every selected object.

| Drag | Start | Movement | State |
|---|---|---|---|
| Rotate | `0x20C68` | `0x1ED88` | `0x3B7AC`: centre, start sine and cosine, current sine and cosine |
| Stretch | `0x20C04` | `0x1EE3C` | `0x3B79C`: original width and height, current width and height |

- The centre is the middle of the bounding box, truncated. Rotation never
  snaps to the grid, even if it is locked (`0x17234`). Stretching does.
- Stretching adds the pointer's X movement to the width and takes its Y movement from the height.
  A size of zero gives a scale of 1.
- Release is handled at `0x1EF04` and cancelling at `0x8518`. The [Transform menu](#transform-menu)
  (`0x191B4`) uses the same functions, with degrees multiplied by 0.0174532925.

### Applying

Tables of functions by object type are at `0x3ACA8` (rotate) and `0x3ACF0 + 72 * mode` (scale: 0 line
width only, 1 shape only, 2 both). A stretch drag uses mode 1, so line widths do not change.

- Each object turns about its own centre (`0x27354`) or stretches from its own **top left**
  (`0x27AB4`). Objects in a group use the group's.
- `0x24038` first converts outline font text to type 12 and sprites to type 13. This happens before
  every rotate, but only before a stretch that mirrors.
- All coordinates are truncated. Matrices are 16.16 and are multiplied on the left (`0x26CC8`).
- A stretch that takes the selection beyond the largest coordinate is refused (`0x28610`).

| Type | Rotate | Stretch |
|---|---|---|
| 1 Text | Stays upright, moves with its middle | Scales font sizes and baseline; mirroring moves it only |
| 2 Path | Every point, **less 1 unit** in X and Y (`0x27608`) | Every point |
| 5 Sprite | Moves with its middle | Scales the box |
| 9 Text area | Moves with its middle | Only with one column |
| 12 Transformed text | Turns baseline and matrix; matrix translation is zeroed | Length changes go to the font sizes, the rest to the matrix (`0x281B0`). Sizes stop at 40 units |
| 13, 16 Transformed sprite, JPEG | Matrix | Matrix |

The 1 unit taken from rotated paths looks like a mistake, but the saved files have it, so a path creeps
down and left each time it is rotated.

### Transform menu

Implemented as `transform` in `src/transform.rs`, and in the app as Transform in the Object menu
(`PlingDrawApp::transform_menu` in `src/app/menus.rs`). **Verified** by typing a number into each entry in the live
program: `tests/data/draw147_transform_menu_1.aff` to `_6.aff`. Every object matches, apart from boxes that
depend on real fonts and six numbers that are a unit lower because of
[RPCEmu floating point](#rpcemu-floating-point). The limit on line widths, the limit on
height, and boxes keeping their numbers are from the code only.

| Entry | Starts at | Characters | Scale mode |
|---|---|---|---|
| Rotate, in degrees anticlockwise | 0.0 | digits, `.` and `-` | |
| X scale, Y scale | 1.0 | digits, `.` and `-` | 1 |
| Line scale | 1.0 | digits and `.` | 0 |
| Magnify | 1.0 | digits, `.` and `-` | 2 |

- Each box takes 5 characters (`0x1A680`), and keeps its number for next time. Clicking the entry itself
  uses that number.
- An angle of 0 or a scale of 1 does nothing. Anything that is not a number is 0, so an empty scale box
  flattens the selection. The port does nothing instead: see [fixes.md](fixes.md).
- A negative scale mirrors, and first converts text and sprites as a mirroring drag does.
- Magnify scales the shape before the line widths (`0x27EF0`). The order matters, because the origin is a
  corner of the box, which includes the width of the line.
- Line widths are multiplied by the size of the scale and truncated (`0x27DC4`).
- Rotate needs something selected that has a rotate handle. Line scale needs a path, which can be in a
  group. The rest need any selection (`0x19124`).
- In the app, Return in a box or a click on the name of the entry uses the number. An empty box changes nothing, and the
  status bar asks for a number.

If the result would be too large, a message gives the largest scale allowed (`0x28610`). For the shape this is
the smaller of `(7339776 - x0) / width` and `(7339776 - y1) / height`, but at least 1. For line widths it is
`7339776` over the widest line.

### Bounding boxes (`0x1E478`)

- Paths are stroked, with a mitre limit of 10, their dashes and their caps. The port does this too. `!Draw` measures
  curves flattened to 25 units, so its boxes differ from the port's by up to 15 units in the reference files, and by up to
  61 where triangle caps are on dashes along a curve, because flattening turns them. Straight lines match exactly.
- Text is measured by the Font Manager through its matrix. It transforms the upright box of each letter and joins
  the results, so the box of turned text is larger than its ink. See [Drawing text](#drawing-text).
- Text in a missing font gets a box one font size wide per character.

## Drawing lines and caps

Implemented in `src/stroke.rs`, and drawn by `render_path_object` in `src/render.rs`. **Verified** against the live program:
`!Draw` measured the lines in `tests/data/draw147_caps.aff`, and a screenshot of them covers the same pixels as the port,
apart from those at the edges.

- `0xCF08` makes the line style for the Draw module. The start and end caps, in bits 4–5 and 2–3 of the style word, are
  at the start and end of each subpath.
- The cap width is for **each side** of the line, so the triangle is twice as wide as that. Both sizes are in sixteenths of
  the line width.
- Each dash has both caps. Closed paths and thin lines have none.
- A line with no length has a dot if its caps are round, and no triangles.
- **Port:** a cap width of 0 draws nothing. `!Draw` shows a spike one pixel wide.
- **Port:** a line with more than 100,000 dashes is solid where the port works out its shape, as it would take too long.
- **Port:** a dash of 0 is a dot made of its caps. It has not been compared with the live `!Draw`, whose own patterns have
  no such dashes. Curves with coordinates above 2^24, which only damaged files have, are measured as straight lines.

## Drawing text

Implemented in `src/fonts.rs` and `render_text` in `src/render.rs`. The boxes are **verified** against the files in
`tests/data`. How text is drawn is from the code only.

- `0xD1CC` draws text and `0xD840` transformed text, with `Font_Paint`. New text is not kerned. Text with no colour
  is not drawn.
- The system font, and upright text in a missing font, goes through `0xD0EC`: characters of 8 by 8 pixels scaled to
  the font size, with the top 7/8 of the height above the baseline.
- Transformed text in a missing font is an error. `0xDEFC` fills the box of any object that gives an error with
  colour 1, and writes the error there in characters of 16 by 32 OS units. Font 0 draws nothing.
- **Not ported:** the limit of 1 point on the screen, below which upright text is in the system font and transformed
  text is not drawn.

The port uses fonts installed on Linux. Each was chosen by comparing boxes with those `!Draw` saved:

| RISC OS | Linux | If that is missing | Largest error in a box, in ems |
|---|---|---|---:|
| Trinity | Nimbus Roman | Liberation Serif | 0.008 |
| Homerton | Nimbus Sans | Liberation Sans | 0.013 |
| Corpus | Nimbus Mono PS | Liberation Mono | 0.047 |
| NewHall | C059 | | not measured |
| Selwyn | D050000L | | 0.12, for one wide character |
| Sidney | Standard Symbols PS | | not measured |
| System font | DejaVu Sans Mono, stretched to fit | Liberation Mono, Nimbus Mono PS | |

- Any other font counts as missing. The Nimbus fonts, C059, D050000L and Standard Symbols PS are in
  `fonts-urw-base35`, which Ghostscript installs.
- Line spacing uses the boxes in the headers of the RISC OS `Outlines` files, with each edge rounded to an OS unit.
  This gives the spacing in the reference session exactly.
- `Map,aff` was saved by an older `!Draw` that rounded boxes outwards to 256 units.

### Flags of transformed text

The word at `+0x30`, used from `0xD948`. `!Draw` has no menu entries that set it. All three were tried in the live
program.

| Bit | Meaning | Drawn with | Measured (`0x1E148`) |
|---:|---|---|---|
| 0 | Kerned | `Font_Paint` bit 9 | Yes |
| 1 | Right to left | `Font_Paint` bit 10 | Yes |
| 2 | Underlined | Control code 25 | No, so the line can be outside the box |

- Right to left puts each character to the left of the one before, and the text ends at its origin.
- The underline starts 25/256 of the font size below the baseline and is 15/256 thick, downwards. It is as long as the
  text, spaces included. In text above about 72 point it moves up to the baseline: see [fixes.md](fixes.md).
- Convert to path makes the underline the first path in the group, with the non-zero winding rule. **Verified** with
  `tests/data/draw147_underline_before.aff` and `_after.aff`.
- Of the RISC OS fonts only Trinity and Homerton have kerning pairs. The port uses the pairs of the Linux font, which
  differ: AT in Trinity is 0.111 em closer, but 0.054 in Nimbus Roman.

### Text areas

Implemented in `src/text_area.rs`. `tests/data/text_areas.aff` was made for this and compared by eye with the live
program, as was `Map,aff`: the lines break in the same places.

| Address | Function |
|---|---|
| `0x25A28` | Lays out the text |
| `0x24D4C` | Reads the commands |
| `0x24A48`, `0x24670` | `\L`, `\P` and `\M`; `\F` |
| `0x25448` | Splits a line |
| `0x2576C` | Whether a line fits in the column |
| `0x257F4` | Draws a line |
| `0x25F04` | Checks the commands when a file is loaded |

- Leading and the gap between paragraphs start at 10 point, both margins at 1 point, and alignment at left.
- The first baseline is the leading below the top of the column. Only the bottom of the column is checked, so a line
  goes to the next column if its baseline or its ink would be below it. Text that does not fit in the last column is not drawn.
- A newline counts as a space. An empty line ends the paragraph.
- Colour, underlining and height carry on into later paragraphs.
- `\B` only affects anti-aliasing, so the port ignores it.

## Drawing sprites

Implemented as `render_sprite` in `src/render.rs`. From the code; the results were only looked at, not compared with the
live program.

- `0xD3BC` draws a sprite with `OS_SpriteOp` 52 (scaled), so that it fills its box. `0xD634` draws a transformed sprite
  with operation 56, with the object's matrix. The matrix is for the sprite at its natural size, from its mode.
- Both use the mask (plot action 8), and make a table to change the colours to those of the screen. The port always
  draws the colours of the sprite itself.
- Pixels are not smoothed when the sprite is larger or smaller than its natural size.
- A sprite that cannot be drawn is an error, shown in its box as for [text](#drawing-text).

## Drawing JPEGs

Implemented as `render_jpeg` in `src/render.rs`, which decodes them with the `image` library. The object's matrix is applied
to the picture at the size in the object. One that cannot be decoded is an error, shown in its box as for
[text](#drawing-text). `!Draw` cannot draw one that is turned or mirrored: see [fixes.md](fixes.md#not-covered-here).

## Drawing tagged objects

Implemented in `render_objects` in `src/render.rs`. **Tried in the live program**, except for damaged objects.

- `0xDE0C` draws the object that starts at `+28`, which can be a group or another tagged object. Anything after it is not
  drawn, even if it looks like an object.
- The box of the object inside decides whether it is drawn. The box of the tagged object itself is not used.
- **Port:** a damaged object inside is not drawn, and is kept when the drawing is saved.

## Saving

Implemented in `src/save.rs`. **Verified**: every file in `tests/data` that `!Draw` 1.47 saved is opened and saved again
with the same bytes, apart from the tool.

`0x1594C` saves a drawing, and `0x157D0` writes what comes before the objects:

1. The header: version 201.0, `Draw` and spaces, and the box around all objects (`0x1E760`).
2. A font table with only the fonts used (`0x156B4`), if there are any. Text areas count if they name the font. Tagged
   objects do not: see [fixes.md](fixes.md).
3. The options (`0x1449C`). The tool is saved as a bit: 6 for Text and 7 for Select.
4. An object of type 17 (`0x147C0`), which `0x146B4` loads. It is 44 bytes:

| Offset | Contents |
|---|---|
| `+0x08` | Empty box |
| `+0x18` | Spacing of the grid for Y, as a double in FPA order. The options only have that for X |
| `+0x20` | Subdivisions for Y |
| `+0x24` | Unit for Y: 0 for inches, 1 for centimetres |
| `+0x28` | Colour of the grid |

In the app, `F3` opens the desktop's own window for choosing a file, through `xdg-desktop-portal`. These are choices of
the port:

- A line of text being typed is completed and saved. What `!Draw` does with one has not been checked.
- The file is written under another name first, so that an error does not damage the one that was there.
- If another program has changed the file since it was loaded or saved here, Save asks before replacing it.
- Closing the window or choosing New asks first if the objects have changed, like the `close` window of `!Draw`. The
  objects are compared with those last saved, so undoing every change means there is nothing to save.

### Parts of a drawing

Implemented in `src/save_part.rs`. **From the code only**. The other entries of the Save menu use the selection, and do not
look in groups:

| Entry | Key | What is saved |
|---|---|---|
| Selection | `⇧F3` | A DrawFile with the font table and the objects, but no settings (`0x15E08`) |
| Sprites | `^F3` | All sprites, also turned ones, in one sprite file without their transform (`0x1617C`) |
| Text area | `^⇧F3` | The source of the one text area, up to its zero byte (`0x16C70`) |
| JPEG Image | `^F3` | The file in the first object, without checking that it is a JPEG (`0x16EB4`) |
| PostScript | `^⇧PRINT` | The whole drawing as EPSF, made by the printer driver (`0x16DB8`, `0x1F7B0`) |

These are choices of the port:

- `^F3` is only for sprites. Entries for things that are not selected are grey.
- Only a JPEG can be saved as one, and only one at a time.
- PostScript is made by the app, and is with the other formats in [Exporting](#exporting). It has no key.

### Files from the port in `!Draw`

`tests/stage5_interop.rs` makes a drawing with every type of object, some of them turned and mirrored, and saves it with the
app as `tests/data/port_saved.aff`. **Verified** in the live program: `!Draw` loaded it with no errors and saved it as
`draw147_port_saved.aff`. Everything in it is the same except the number of the font and the boxes, which `!Draw` always
works out again. Boxes differ by up to 256 units for text and 32 for paths.

To repeat this after a change to what is saved:

1. `cargo test --test stage5_interop -- --ignored` writes `port_saved.aff`.
2. Copy it to HostFS as `port,aff`, start the RO350Hook `!Draw`, and open it with `Filer_Run`.
3. Look for errors, which can also be in the box of an object. Press `F3`, and save it with another name.
4. Copy that to `tests/data/draw147_port_saved.aff`, and run the tests.

## Exporting

Implemented in `src/export.rs`. `!Draw` has only PostScript, which it makes in another way, so all of it is a choice of the
port. The entries are in the File menu, and use the same window for choosing a file as Save as. Exporting does not count as saving the drawing.

- The file covers the boxes of the objects, with a point on each side, and not the sheet. It has no background, grid or
  paper limits.
- A PNG has 300 dots per inch, and says so in the file. Drawings that would need more than 64 million pixels have fewer.
- An SVG has the coordinates of the file, and its real size. Text becomes shapes, as other programs do not have the same
  fonts. So do lines with triangle caps, or with a different cap at each end, which SVG does not have. Sprites are PNGs
  in the file, and JPEGs are unchanged.
- PostScript is Encapsulated PostScript, Level 3. Text and some lines become shapes, as in an SVG. Partly transparent
  pixels of sprites are mixed with white. **Verified** by drawing it with Ghostscript.
- Thin lines are 1/90 inch wide in all of them, which is a pixel at 1:1 in `!Draw`.

- A PDF has one page, as large as the objects. Text and some lines become shapes, as in an SVG. JPEGs are unchanged.
  **Verified** by drawing it with Poppler.

## Printing

Implemented in `src/platform/linux/print.rs`, `src/platform/pdf_viewer.rs` for other systems, and `PlingDrawApp::print` in `src/app/files.rs`. `!Draw` prints the page inside the outer paper limits
through the printer driver, after its `printerInfo` window has asked for the number of copies. In the port:

- `^P` makes a PDF of that page at its real size. Objects outside it are not printed.
- The print window of the desktop opens, through the Print portal of `xdg-desktop-portal`, with the paper and orientation
  of the drawing. It has the printers, copies and scale.
- Without the portal, the status bar says that the drawing cannot be printed. Export PDF still works.
- **Verified** with the real window of the GTK portal, by printing to a file. It has not been tried with a printer.
- The `ashpd` crate is not used for this, because version 0.14.3 cannot read the answer of that window.

## Opening

Implemented in `load_file` in `src/app.rs`, with the settings in `View::open` and the kinds of file in `src/import.rs`. `0x164A8` loads a file, by its type, into a
window or a new one. **From the code only**:

- Into a new window, it uses the file's options. Into a drawing, see [Inserting files](#inserting-files).
- Anything but a DrawFile becomes a new drawing with no name, which counts as changed. Its object is at the origin,
  is not selected, and cannot be undone.
- If the file is already open and has no changes, its window is shown instead of a second one (`0x165C0`).
- It takes DrawFiles, sprites (`&FF9`), JPEGs (`&C85`) and text (`&FFF`).
- `0xC880` checks each object: see [Object checks](#object-checks).

On RISC OS a drawing is usually opened from the Filer. In `!Draw`, `F2` also asks for the name of a file. These are
choices of the port:

- Open in the menu bar, `F2` or `^O` asks for a file with the desktop's own window. `!Draw` does not use `^O`.
- A window has one drawing, so the file replaces it. New window (`^⇧N`) opens an empty one, which is the program started
  again. `!Draw` has all its drawings in one program. If that has changes that are not saved, the app asks
  first, but only after a file is chosen.
- If the file cannot be opened, the drawing stays as it was. Like `!Draw`, the port refuses the whole file if it finds a
  mistake in it, such as a path that does not start with a move (`0xC46C`), but it does not make all the checks.
- It also refuses groups and tagged objects inside more than 100 others, which could use up the stack.
- The window lists all files, because the library can only filter by what follows a dot, and not by `,aff`.

## Inserting files

Implemented in `src/import.rs` and `insert_files` in `src/app.rs`, with the check of text areas in `src/area_check.rs`.
**Verified** against the live program with the files in `tests/insert`. The drawings it saved are
`tests/data/draw147_insert_1.aff` to `_4.aff`: `_1` has the files inserted with `⇧F2`, `_2` then has `cols` inserted over
the text area, `_4` has `cols` dropped on empty space, and `_3` has `sign` dropped while that was selected instead. They
match, apart from the box of the text in `sign` and the unused bytes after JPEGs, which `!Draw` does not clear.

- `⇧F2` (`0x1C554`) asks for a file. The bottom left of its objects goes at the origin, and they are added to the
  selection. File in the Misc menu only shows information about the drawing.
- A file dropped on a drawing (`0x9794`) replaces the selection, with its bottom left where that was. If nothing is
  selected it goes at the pointer, snapped if the grid is locked.
- The tool does not change. A path or text being entered is abandoned (`0x8518`).
- Whether the drawing is empty is decided before the selection is removed. If it was, a DrawFile is not moved, and the
  drawing takes its name and options and counts as unchanged.
- Fonts in a DrawFile are matched by name, as in Paste.

| File | Becomes |
|---|---|
| Sprites (`0x14934`) | The first sprite, at its natural size |
| JPEG (`0x14AF8`) | An object with the whole file. Each pixel is 46080 / dpi units, rounded down |
| Text with no new line (`0x14CA4`) | A line of text in the current style |
| Other text (`0x14E5C`) | A text area |

- `JPEG_Info` gives the dots per inch. Dots per centimetre are multiplied by 2.54 and rounded down. If the file only
  gives the shape of its pixels, or nothing, the answer is 90.
- Text that does not start with `\` gets every `\` doubled, and the commands at `0x242F4` put first: Trinity and Corpus at
  12 point, justified, with lines 12 point apart. A new line is added at the end if there is none.
- `0x25F04` checks the commands. Text must start with `\! 1`, and choose a font before any other text. `\D` gives the
  number of columns, and can only be used once.
- A new column is 69120 units (1.5 inches) wide and high. Columns are 11520 apart, and the box of an area with more
  than one is 9216 larger on each side.
- If there is a text area at the position, even behind other objects, its text is replaced (`0x2666C`). It keeps its columns
  and colours. More columns are added to the right of the last, with the same height.

`!Draw` also measures every loaded object again (`0x1E5C4`). The port keeps the boxes in the file, as the fonts on Linux
have slightly different sizes from those of RISC OS.

These are choices of the port:

- The kind of file is found from the end of the name, such as `,ff9`, `.jpg` or `.txt`, and otherwise from what is in it.
- Text in UTF-8 is converted, with `?` for characters that RISC OS does not have. Other text is taken as Latin-1. New
  lines from other systems are changed.
- An empty file is refused.
- Insert file is also in the File menu.
- On X11 the position of the pointer is not known while files are dragged. The port waits until it moves, or for half a
  second.
- Several files dropped together are one step. They all go in the same place. They do not replace the selection: see
  [fixes.md](fixes.md#dropping-a-file-with-a-selection).

## Undo and redo

Implemented in `src/history.rs`, for the Select, Text, path and shape tools, path edit and the Style menu. Tried in the live program: undoing a rotation,
a move, a change of tool and a click that added to the selection, and that undoing, making a change and undoing that
needs no extra `F8`. The rest is from the code only.

Each drawing has a ring buffer at `+0x14`, whose size comes from the Choices when the drawing is made (`0x28F08`).
`0x296BC` starts a step, and `0x291EC` adds an entry to it. `0x29D18` undoes the entries back to the start of the
step, and `0x29E24` does them again. `0x29F38` says whether each is possible.

| Entry | Contents | Undone by |
|---:|---|---|
| 0 | Tool | Changing back (`0x8668`) |
| 1 | Offset of a move | Moving by the opposite offset |
| 2 | Sine and cosine of a rotation | Turning the other way: see [fixes.md](fixes.md) |
| 3 | Old contents of part of the drawing | Putting them back. Used for stretches, and for text and sprites converted by a rotation |
| 4, 5 | Objects added or removed | Removing them or putting them back |
| 6 | One object selected or deselected | The opposite |
| 7, 8 | The whole selection | Putting it back |
| 9 | An area to redraw | Redrawing it |
| `0x7E` | End of an undo | |
| `0x7F` | Start of a step | |

- A step that adds nothing is not kept: `0x296BC` uses the mark that is already there.
- `F8` and `F9` do nothing during a drag, or while there is a text caret.
- Changing tool is one step with the line of text it completes, and the selection it clears (`0x20868`).
- A box pulled out with SELECT belongs to the step of the click that started it. With ADJUST it is a step by
  itself (`0x20E94`).
- A click on a selected object, or with ADJUST on a handle or on nothing, is not a step.
- A drag that ends where it started is still a step.
- Any new step ends redo.

## RPCEmu floating point

RPCEmu's FPA keeps extended precision when an instruction asks for double: (1 + 2⁻⁶⁰) − 1 with
`ADFD` and `SUFD` gives 2⁻⁶⁰, not 0. Values `!Draw` computes there can differ by one unit from
double arithmetic, when a result lies on a whole number and is then truncated. One coordinate in
the path entry reference file does, and three in the transform files. A line width typed as 3.3 point is
stored as 2111 there, not 2112, and six numbers in the Transform menu files differ too. The port uses double.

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
| 17 Grid settings for Y, see [Saving](#saving) | 44 | 44 | no | – |

- Types not in the table, including 7 (tagged), are only checked for size.
- JPEG objects hold the data length at `+0x40`, and the data starts at `+0x44`.

## Located but not ported

| Address | Function |
|---|---|
| `0xF430`, `0xF64C` | Boxes shown during a rotate or stretch drag, one for each object |
| `0x2B1A8`, `0x2B22C`, `0x2B34C` | Clipboard messages: claim it, ask its owner what it holds, and whether Paste is available |
| `0x105B0`, `0xF0B0` | Users of a second copy of `pat1` at `0x3A7F4`, probably for overlays |

## Inferences

- `0x3962C` is taken to be the C library's signed divide, from its position in the stub table
  and how it is called. The code behind it is not in the dump.
- `####` at the start of some errors is taken to be room for an error number.

## Open questions

- Whether 1.46 in ROM behaves differently from 1.47 in any of the above. It is not the same build: only 28 to 48% of its
  short runs of instructions are also in 1.47, and it has 554 functions with a standard start against 910. They share 244 strings,
  54 are only in 1.47 and 171 only in 1.46, which has help messages written out in the program. None of this shows
  that it behaves differently. That needs the same sessions in both.
