# Fixes: where the port differs from `!Draw` on purpose

`plingdraw` copies `!Draw` 1.47, mistakes included, unless a mistake is listed under
[Fixed](#fixed). Check this file before changing behaviour that looks wrong, and before treating a
difference from a reference file as a bug in the port.

How `!Draw` works in general is in [re-draw-binary.md](re-draw-binary.md).

## Rules

- **Fix** a mistake only if it damages the drawing or acts on the wrong thing. **Keep** it if it only makes
  a result slightly different, so that files still match. If it is not clear which, ask the user.
- Every fix needs an entry here, a comment in the code that links to this file, and a test.
- If a reference file saved by `!Draw` contains the mistake, leave the file alone. The test should check
  that the mistake is there, then expect the fixed result.
- Say how the mistake is known: seen in the live program, or read from the code only.
- A quirk that is kept needs an entry too, so that nobody fixes it by accident.

## Fixed

### Change to move on a curve

- **`!Draw`:** in an open subpath, the second half starts at the curve's *first control point* instead of
  its end, so the next segment changes shape. Lines and closed subpaths are not affected.
- **Cause:** `0x13950` changes the curve's tag to a move, then `0x1395C` deletes the 16 bytes at `+12`.
  Those are the second control point and the end, which leaves the first control point at `+4` as the
  move's position. Change to line (`0x13840`) makes the same deletion, but copies the end to `+4` first.
- **Known from:** the live program, in path 6 of `tests/data/draw147_path_menu_after.aff`.
- **Port:** starts the second half at the curve's end. `PathEdit::change_to_move` in `src/path_menu.rs`.
- **Tests:** `stage3_path_menu_session_matches_draw`,
  `stage3_splitting_at_a_curve_leaves_the_other_segments_in_place`.

### Picked point after a path edit change

- **`!Draw`:** does not update its record of what was picked after most changes in the path edit menu, so
  the next change can use a stale one.
- **Known from:** the code only.
- **Port:** keeps the same point picked if it is still there, or picks the end of the segment there. `PathEdit::edit` in `src/path_menu.rs`.
- **Test:** `stage3_a_point_that_exists_is_picked_after_each_change`.

### Grade with different dash patterns

- **`!Draw`:** works out the size of the new objects (`0x234AC`) before Grade swaps the two paths
  (`0x2339C`). If the paths have different numbers of dashes, or only one has any, the sizes written to the
  drawing should be wrong.
- **Known from:** the code only. It has not been tried in the live program.
- **Port:** sizes always match the contents. `blend` in `src/blend.rs`.
- **Test:** `stage3_grade_swaps_paths_with_different_dashes`.

## Kept

These look like mistakes, but the port copies them. Do not fix them without asking the user.

| Quirk | `!Draw` | Port | Known from |
|---|---|---|---|
| Rotating a path moves it 1 unit down and left each time | `0x27608` | `src/transform.rs` | Live program |
| Interpolate and Grade: line widths and cap sizes stop one step short of the second path's | `0x22EFC` | `gradation` in `src/blend.rs` | Live program |
| Interpolate and Grade: a colour channel that decreases can end one too high | `0x22E20` | `mix_color` in `src/blend.rs` | Live program |
| Interpolate and Grade: negative values come out up to one unit too high | `0x22BEC` | `mix` in `src/blend.rs` | Code only |
| Transformed text in a missing font: the box allows for descenders twice | `0x1DFD0` | `transformed_text_bbox` in `src/transform.rs` | Code only |
| A centimetre is 18144 units, not 18141.7 | `0x120D4` | `src/drawdefs.rs` | Code only |

## Not covered here

Some differences are limits of the port, not decisions: bounding boxes ignore dashes and triangle caps, and
results can differ by a unit where RPCEmu or `kurbo` rounds differently. They are described with each
feature in [re-draw-binary.md](re-draw-binary.md).
