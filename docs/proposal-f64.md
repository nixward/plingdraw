# Proposal: `f64` coordinates and a new file format

**Status:** an idea for later. Nothing here has been decided or started. Written on 1 January 2027.

**Recommendation:** do not do this for precision alone, because hardly anyone could see the difference. Consider it if the app
needs a file format of its own for another reason, such as features that a DrawFile cannot hold. See
[When to reconsider](#when-to-reconsider).

## The idea

- Keep all positions and sizes as `f64` while a drawing is edited, and do not round them after each change.
- Save them in a new format, because a DrawFile only holds 32-bit whole numbers.
- Still open DrawFiles, and export them for `!Draw`.

## What rounding costs now

A Draw unit is 1/46080 inch, or 0.00055 mm. Coordinates go up to about 4 m from the origin.

| Cause | Size of the error |
|---|---|
| Rounding a position to a whole unit | Less than 0.0006 mm each time |
| Rotating a path moves it 1 unit down and left each time ([quirks.md](quirks.md)) | About 0.2 mm after 360 rotations |
| A centimetre is 18144 units, not 18141.73 ([quirks.md](quirks.md)) | 0.037 mm over 29.7 cm |
| Grid steps are rounded down, so the 1 mm grid snaps every 1814 units but is drawn every 1814.4 | 0.065 mm between the two over 29.7 cm |
| The matrices of transformed text and sprites count in steps of 1/65536 | Up to about 0.005 mm over 29.7 cm |

Only repeated changes add up to much. Most of these errors are also choices made by `!Draw`, and not limits of whole numbers.
**The centimetre, the grid and the movement of rotated paths could all be corrected without `f64` files**, by working in
`f64` and rounding only the result. They are copied so that drawings match those of `!Draw`.

## Where the code is now

- **Already `f64`:** the points of paths (`PathObject::path` is a `kurbo::BezPath`), and the calculations for most changes.
  The results are then truncated where `!Draw` does it, for example by `truncate` in `src/transform.rs`.
- **Still `i32`:** `Coord`, which the tools use; `DrawBBox`; line widths and dashes; the size and baseline of text; paper limits
  and the view.
- **Still bytes from the file:** transformed text, sprites, JPEGs, text areas and tagged objects are `DrawObject::Raw`. Their
  positions and matrices are read and changed in place, so each type needs a decoded form first. This is probably the
  largest part of the work.
- **Use the DrawFile format for other things:** the clipboard and the recovery copies.

## For and against

### For

- Repeated rotating, scaling and moving no longer adds up small errors.
- The centimetre and every grid can be exact, and the grid that is drawn is the one that is snapped to.
- Very small details and very large drawings are possible, without the limit of about 4 m.
- SVG, PDF and PostScript exports can have the full precision.
- Decoded objects are easier and safer to change than bytes at fixed offsets.
- A new format could later hold what a DrawFile cannot, such as Unicode text, transparency or layers. Each of these is a
  separate decision.

### Against

- **The gain is almost invisible.** Most of the errors above are smaller than a dot of a 600 dpi printer (0.042 mm), and the
  larger ones can be corrected without a new format.
- **`!Draw` cannot open the new files.** Users must export a DrawFile, which rounds everything again. Opening and saving
  DrawFiles is the main purpose of this app.
- **Results no longer match `!Draw`.** 59 reference files from it are compared in the tests, some to the exact unit. Those
  tests need either the old arithmetic kept beside the new, or tolerances that could hide mistakes.
- **Two sets of behaviour** to maintain and explain, if DrawFiles are still edited as `!Draw` does.
- **Old drawings do not meet an exact centimetre grid.** Points on the old one are 2.27 units further out for each
  centimetre from the origin, or 67 units at 29.7 cm.
- **A format is a long commitment.** It needs a specification, versions, checks for damaged files, a file type for the
  desktop, and support for every version ever released.
- **`f64` has its own problems.** Two points that look the same may not be equal, so closing paths, picking points and
  checking for changes need tolerances. Infinity and NaN must be refused. `Coord` and `DrawBBox` could no longer be `Eq`.

## Options

| Option | Exact after saving | Opens in `!Draw` | Work | Main problem |
|---|---|---|---|---|
| A. Leave it as it is | No | Yes | None | The small errors stay |
| B. Exact grid and centimetre, with results rounded to whole units | To within half a unit | Yes | Small | Snapping differs from `!Draw` |
| C. `f64` in memory, DrawFiles on disc | No | Yes | Large | Saving and opening again changes the drawing slightly |
| D. `f64` in memory and a new format | Yes | Only after exporting | Largest | Everything under [Against](#against) |
| E. A DrawFile with the exact values in an extra object | Yes, in this app | Perhaps | Large | The two copies disagree once `!Draw` changes the drawing |

If only the grid matters, B gives almost all of the benefit. E needs a test in the live program first: it is not known
whether `!Draw` accepts and keeps such an object.

## How option D could work

### Two kinds of drawing

- **A DrawFile stays a DrawFile.** It opens, is edited and is saved as now, with the arithmetic of `!Draw`. Saving it must
  never change its format without asking.
- **The new format is chosen** with Save as, or for new drawings in a setting. DrawFile should stay the default at first.

### The format

These are starting points, not decisions:

- Use Draw units (1/46080 inch) as `f64`. Every whole number in a DrawFile then has an exact equivalent.
- Start with a signature and a version number. Refuse versions that are too new, with a clear message.
- Store sprites and JPEGs as the original bytes, and keep objects that are not understood, as for DrawFiles.
- Choose between a binary format, which is small and quick, and a text format, which is easy to inspect and compare. A
  container such as ZIP could hold text and pictures together.
- Look at SVG with extra attributes before inventing a format. Other programs could open it, but they might drop the extra
  attributes, and it has no direct equivalent of text areas or sprites.
- Use a name and file type that cannot be confused with `,aff` and `image/x-drawfile`.

### Importing a DrawFile

- All positions and sizes are copied exactly. Matrices are divided by 65536, which is also exact.
- Nothing is moved to a new grid. That would change the drawing.
- **The centimetre needs a choice.** The suggestion is to store the number of units per centimetre in the drawing: 18144 for
  imported drawings, so that new points still meet old ones, and the exact value for new drawings. The user could change it.
- The DrawFile is not overwritten.

### Exporting a DrawFile

- Positions are rounded to the nearest unit, and the boxes of objects that changed are worked out again.
- Anything that is too large, or that a DrawFile cannot hold, is reported before the file is written.
- Importing a DrawFile and exporting it without changes should give the same objects, byte for byte.
- The clipboard must still offer a DrawFile to other programs, as well as the exact version for this one.

## Stages

DrawFiles are read, edited and saved exactly as before at every stage. Only drawings in the new format, from stage 4 on,
behave differently.

1. Decode transformed text, sprites, JPEGs, text areas and tagged objects into types of their own. Files must still be saved
   byte for byte as before.
2. Put the rounding of `!Draw` in one place, as a rule that the tools are given, instead of in each calculation.
3. Change `Coord`, `DrawBBox` and the other sizes to `f64`, still with the rounding of `!Draw`. All the reference tests must
   pass unchanged. **Stop here if this is not possible.**
4. Write the specification, then the reader and writer, with tests using damaged files as in `tests/stage5_damaged_files.rs`.
5. Add the exact arithmetic for drawings in the new format, then importing, exporting, the clipboard and recovery.

Stages 1 and 2 would make the code simpler even if the rest is never done.

## Questions to answer first

- Is there a real drawing where the rounding can be seen or causes a problem?
- Which features, apart from precision, would need the new format?
- Would users accept files that `!Draw` cannot open?
- Should the other copied quirks also be corrected in the new format, or only those about rounding?

## When to reconsider

- A feature that users want cannot be stored in a DrawFile.
- Someone reports a drawing that is visibly damaged by repeated changes.
- The app is needed for work with small tolerances, such as laser cutting, or for drawings larger than about 4 m.
- Matching `!Draw` exactly is no longer a goal.
