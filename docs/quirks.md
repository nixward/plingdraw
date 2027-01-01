# Quirks: odd behaviour of `!Draw`, and what the port does about it

Everything here looks wrong or surprising, but `!Draw` 1.47 does it. There are two kinds:

- **Copied**, under [Results that look slightly wrong](#results-that-look-slightly-wrong) and
  [Behaviour that may surprise the user](#behaviour-that-may-surprise-the-user). **Do not fix any of these without asking
  the user.**
- **Changed**, under [Changed to conventional behaviour](#changed-to-conventional-behaviour), with the reason for each.
  Do not change these back.

Mistakes that the port does fix are in [fixes.md](fixes.md), and how
`!Draw` works in general is in [re-draw-binary.md](re-draw-binary.md).

## Rules

- When you find a quirk, decide between this file and `fixes.md` with the rules in
  [fixes.md](fixes.md#rules), and add it in the same commit as the code.
- Give the address in `!Draw`, where the port does it, how it is known, and the test that covers it.
- "Live" means it was seen in the running program or in a file it saved. "Code" means it was only read from
  the disassembly, so it is worth trying in the live program before relying on it.
- If the user decides to fix a quirk, move its row to [Changed to conventional behaviour](#changed-to-conventional-behaviour)
  with the reason, and describe the change in `fixes.md`.
- On 1 January 2027 the user had all of these reviewed, twice. Those that are still copied were kept because fixing them would make drawings
  look or measure differently in `!Draw`, would need something that a DrawFile cannot hold, or would hardly help anyone.

## Results that look slightly wrong

Correcting any of these would make files differ from those `!Draw` saves. [proposal-f64.md](proposal-f64.md)
discusses those about rounding.

| Quirk | `!Draw` | Port | Known from | Test |
|---|---|---|---|---|
| Rotating a path also moves it 1 unit down and left, every time | `0x27608` | `src/transform.rs` | Live | `stage3_rotate_matches_draw` |
| Interpolate and Grade: line widths and cap sizes stop one step short of the second path's, although colours reach it | `0x22EFC` | `gradation` in `src/blend.rs` | Live | `stage3_interpolate_and_grade_match_draw` |
| Interpolate and Grade: a colour channel that decreases can end one too high | `0x22E20` | `mix_color` in `src/blend.rs` | Live | `stage3_interpolate_and_grade_match_draw` |
| Interpolate and Grade: negative values come out up to one unit too high | `0x22BEC` | `mix` in `src/blend.rs` | Code | `stage3_blend_rounds_negative_values_like_draw` |
| Snapping to a rectangular grid pulls negative coordinates towards zero, even those already on the grid | `0x17210` | `snap_rectangular` in `src/grid.rs` | Code | `stage3_rectangular_snap_rounds_to_nearest_and_truncates_below_zero` |
| A centimetre is 18144 units, not 18141.7 | `0x120D4` | `src/drawdefs.rs` | Code | `stage3_constants_match_the_draw_image` |
| Rotated or sheared text: the box goes round the turned box of each letter, so it is larger than the ink | The Font Manager, from `0x1E148` | `text_box` in `src/fonts.rs` | Live | `stage3_boxes_of_rotated_and_sheared_text_match_draw` |
| Transformed text in a missing font: the box allows for descenders twice | `0x1DFD0` | `transformed_text_bbox` in `src/transform.rs` | Code | None |
| Text areas: the last line of a right-aligned or centred area ends in a space, so it is a little too far left | `0x25A28` | `layout` in `src/text_area.rs` | Live | `stage3_the_last_line_of_a_text_area_ends_in_a_space_like_draw` |
| Text areas: changing the font before a newline makes the line count as empty | `0x24D4C` | `src/text_area.rs` | Live | `stage3_text_areas_are_split_into_the_same_lines_as_draw` |
| Text areas: a change of leading applies after the line it is in | `0x25944` | `src/text_area.rs` | Live | `stage3_text_area_lines_are_as_far_apart_as_in_draw` |
| Text areas: text taller than the leading sticks out above its column | `0x25A28` | `src/text_area.rs` | Live | None |

## Behaviour that may surprise the user

| Quirk | `!Draw` | Port | Known from | Test |
|---|---|---|---|---|
| Path edit: everything from entering to leaving is one undo step once it is finished | `0x10EA4` | `PointTool::finish` in `src/point_tool.rs` | Code | `stage4_a_session_is_one_undo_step_if_it_changes_anything` |
| Path edit: the path is only shown as a thin outline, without its fill, width or colours, until editing finishes | `0x8DF0` | `PlingDrawApp::render` in `src/app/canvas.rs` | Code | `stage4_the_edited_path_is_only_shown_as_an_outline_like_draw` |
| Path edit: if a control point is picked, it is the end of its segment that is red | `0xF1D0` | `PlingDrawApp::points_overlay` in `src/app/canvas.rs` | Code | None |
| Text entry: Return starts another line, although the `HelpT2` message says it finishes | `0x1CC04` | `new_line` in `src/text_entry.rs` | Live | `stage3_text_session_matches_draw` |
| Convert to path: text with only spaces becomes an empty group, which can still be selected | `0x236E4` | `outlined` in `src/to_path.rs` | Live | `stage3_converted_spaces_leave_an_empty_group_like_draw` |
| Paste over a selection that is the whole drawing: goes where it was copied from, not where the selection was | `0x164A8` | `paste` in `src/clipboard.rs` | Live | `stage3_paste_over_everything_ignores_the_selection_like_draw` |
| Style menu: changing selected objects also changes the style of objects drawn later | `0x183AC` | `CurrentStyle::change` in `src/style.rs` | Live | `stage3_new_objects_get_the_last_style_chosen_like_draw` |
| Style menu: undo puts back the selected objects, but not the style of objects drawn later | `0x183AC` | `PlingDrawApp::change_style` in `src/app.rs` | Code | `stage4_undo_does_not_change_the_style_of_new_text_back_like_draw` |
| Style menu: System Font has no effect on rotated text, although other selected text changes | `0x22014` | `change_transformed_text` in `src/style.rs` | Live | `stage3_style_changes_match_draw` |
| A scale that is too large: the maximum in the message is worked out from the top of the selection, although the bottom is what moves | `0x28610` | `check_size` in `src/transform.rs` | Code | `stage3_a_stretch_that_is_too_large_changes_nothing` |
| Typed grid settings: the limits for X use the height of a pixel and of the screen, not the width | `0x1AFF0` | `GridAxis::typed` in `src/grid.rs` | Code | `stage3_typed_grid_spacing_is_limited_by_the_screen` |
| Rotating by hand ignores a locked grid, although moving and stretching follow it | `0x17234` | `SelectTool::drag_to` in `src/select_tool.rs` | Code | `stage4_rotation_ignores_a_locked_grid_like_draw` |
| Zoom dialog: Zoom lock has no effect on it | `0x1C2DC` | `Zoom::set` in `src/zoom.rs` | Code | `stage3_zoom_dialog_limits_numbers_and_ignores_the_lock_like_draw` |
| Zoom to a box: a factor that fits exactly is not used, only a smaller one | `0xB8D0` | `ZoomFactor::fitting` in `src/zoom.rs` | Code | `stage3_zoom_to_box_never_fits_exactly_like_draw` |
| Paper limits: with a printer, which the app does not have yet, the paper size does not change the limits shown | `0xBD2C` | `use_printer_limits` in `src/paper.rs` | Code | `stage3_paper_size_only_changes_the_limits_without_a_printer` |
| Paper limits: limits that were moved are not saved | `0x1449C` | `Paper::store` in `src/paper.rs` | Code | None |
| Paper limits: landscape paper with a landscape page in the printer gives portrait limits | `0xBC38` | `use_printer_limits` in `src/paper.rs` | Code | None |
| Paper: an unknown size in a file counts as A4, with no size ticked in the menu | `0xBC7C` | `Paper::sheet` in `src/paper.rs` | Code | `stage3_unknown_paper_size_is_a4_like_draw` |
| Undo: each click that changes the selection is a step, so undoing a drag of an unselected object takes two: the move, then the selection | `0x20A3C` | `SelectTool::press` in `src/select_tool.rs` | Live for a click with Adjust, otherwise code | `stage4_undo_and_redo_go_through_clicks_and_moves_like_draw` |
| Text areas: a missing font is replaced by the first font that is there, not the system font | `0x24670` | `src/text_area.rs` | Live | `stage3_text_areas_are_split_into_the_same_lines_as_draw` |
| Text areas: if the last colour in a paragraph is transparent, the whole paragraph is hidden, even text before it | `0x257F4` | `src/text_area.rs` | Code | None |
| Text areas: a word split at a soft hyphen can stick out by the hyphen, which is not checked to fit | `0x25448` | `src/text_area.rs` | Code | `stage3_words_are_split_at_soft_hyphens` |
| Text areas: if spaces before the end of a paragraph do not fit, the gap after the paragraph is left out | `0x25448` | `src/text_area.rs` | Code | None |
| Text areas: a column too narrow for one character is skipped | `0x25A28` | `src/text_area.rs` | Code | None |
| A DrawFile inserted into an empty drawing stays where it was made, and the drawing takes its settings | `0x164A8` | `PlingDrawApp::add_contents` in `src/app/files.rs` | Code | `stage4_a_drawfile_inserted_into_an_empty_drawing_stays_where_it_was_made` |
| Only the first sprite in a file is loaded | `0x14934` | `sprite` in `src/import.rs` | Code | None |
| JPEGs: the size of a pixel is rounded down to a whole unit, so at 300 dpi and above they are a little too small | `0x14AF8` | `jpeg` in `src/import.rs` | Live | `stage4_inserted_files_match_draw` |
| JPEGs that do not give dots per inch or centimetre are taken to have 90 per inch, and the shape of their pixels is ignored | `JPEG_Info` in RISC OS | `jpeg_density` in `src/import.rs` | Live | `stage4_inserted_files_match_draw` |
| Undo: changing tool is a step, together with the line of text it completes and the selection it clears, so one undo removes the text | `0x8668` | `PlingDrawApp::set_tool` in `src/app.rs` | Live | `stage4_changing_tool_is_one_step_with_the_line_and_the_selection_like_draw` |

## Changed to conventional behaviour

The port does not copy these. They are here so that it is clear what `!Draw` does and why the port differs. The user asked
for each of these changes. The addresses, code and tests are in [fixes.md](fixes.md), behind the links.

| In `!Draw` | In the port | Why it was changed | Details |
|---|---|---|---|
| Path edit: Escape stops dragging a point, but leaves it where it was dragged to | The point goes back | Escape cancels a drag everywhere else, and a slip would otherwise change the path | [Cancelling the drag of a point](fixes.md#cancelling-the-drag-of-a-point) |
| Path edit: Shift-dragging the first control point of an open path also turns the last one, at the far end | Only the point that is dragged moves | It changed a part of the path that the user was not working on | [Shift-dragging the first control point of an open path](fixes.md#shift-dragging-the-first-control-point-of-an-open-path) |
| Path edit: double-clicking a stack of paths alternates between the top two | It goes down through all of them | A third path could not be reached | [Double-clicking a stack of paths in path edit](fixes.md#double-clicking-a-stack-of-paths-in-path-edit) |
| Double-clicking a selected column selects its text area again | It goes on to the next object below | Objects under a text area could not be reached | [Double-clicking a column of a text area](fixes.md#double-clicking-a-column-of-a-text-area) |
| Path edit: the last point of the path near the pointer is picked | The nearest is | People expect to get the point they click on | [Picking one of several points that are close together](fixes.md#picking-one-of-several-points-that-are-close-together) |
| Path edit: Delete segment and Flatten join can be chosen for a move, but do nothing | They are grey | A command that does nothing looks broken | [Delete segment and Flatten join on a move](fixes.md#delete-segment-and-flatten-join-on-a-move) |
| Path edit: looking at the points is an undo step | Only changes are steps | Undo seemed to do nothing, and redo was lost | [Looking at the points of a path](fixes.md#looking-at-the-points-of-a-path) |
| Clicking on nothing is an undo step | Only if it changes the selection | Undo seemed to do nothing, and redo was lost | [Clicking on nothing](fixes.md#clicking-on-nothing) |
| Tagged objects stay behind when the selection is moved | They move with it | Part of a selection or group was left in the wrong place | [Moving tagged objects](fixes.md#moving-tagged-objects) |
| Tagged objects do not rotate, stretch or change style | They change like any other object | The user sees an ordinary object, and cannot tell why it does not change | [Rotating, stretching and styling tagged objects](fixes.md#rotating-stretching-and-styling-tagged-objects) |
| Text in a tagged object can change font when it is pasted or inserted | It keeps its font | Pasting should not change how an object looks | [Pasting or inserting text in tagged objects](fixes.md#pasting-or-inserting-text-in-tagged-objects) |
| Double-clicking with the rectangle or ellipse tool leaves a shape with no size | Nothing is added | The shape can hardly be seen, but is saved and selected with the rest | [Double-clicking with the rectangle and ellipse tools](fixes.md#double-clicking-with-the-rectangle-and-ellipse-tools) |
| Turned text in a missing font is a grey box with an error | It is drawn in the system font | RISC OS fonts are often missing on Linux, and the text could not be read | [Transformed text in a missing font](fixes.md#transformed-text-in-a-missing-font) |
| The isometric grid is drawn from the settings for X, but points snap to those for Y | It is drawn where points snap to | Points did not go where the grid was | [Isometric grid with different settings for Y](fixes.md#isometric-grid-with-different-settings-for-y) |
| Without a printer, the paper limits are always those of A4 | They are those of the paper size | The app has no printer settings, so they would be wrong for every other size | [Paper limits without a printer](fixes.md#paper-limits-without-a-printer) |
| Choosing Reset a second time in the Paper limits menu turns it off | Nothing changes | The limits stopped following the paper, with nothing to show why | [Choosing Reset again in the Paper limits menu](fixes.md#choosing-reset-again-in-the-paper-limits-menu) |
| The paper limits at the top and right can be just off the sheet | They are drawn just inside it | Two of the four lines could not be seen | [Paper limits at the edges of the sheet](fixes.md#paper-limits-at-the-edges-of-the-sheet) |
| A grid that is too dense fills the window with its colour | Dots that are too close are left out | The grid hid the drawing | [Grids that are too dense](fixes.md#grids-that-are-too-dense) |
| Zoom to a box with Zoom lock can zoom in too far | The whole box fits | The command is for seeing what is in the box | [Zoom to a box with Zoom lock](fixes.md#zoom-to-a-box-with-zoom-lock) |
| Inserting a file abandons what is being entered | It is completed first | Work was lost, and undo did not bring it back | [Inserting a file while typing](fixes.md#inserting-a-file-while-typing) |
| Pasting objects abandons what is being entered | It is completed first | Work was lost, and undo did not bring it back | [Pasting objects while typing](fixes.md#pasting-objects-while-typing) |
| A drag that starts near the edge scrolls at once | It scrolls once the pointer has been away from the edge | A box could not be started there without the drawing moving | [Drags that start near the edge of the window](fixes.md#drags-that-start-near-the-edge-of-the-window) |
| Moving objects does not scroll the window | It does, like other drags | An object could only be moved as far as could be seen | [Moving objects to the edge of the window](fixes.md#moving-objects-to-the-edge-of-the-window) |
| A portrait drawing opens part of the way down the sheet | It opens at the top | The top of the drawing was out of sight | [Where a drawing opens](fixes.md#where-a-drawing-opens) |
| `^Z`, `^S`, `^Q` and `^W` clear the selection, snap to the grid, zoom out and zoom in | Undo, save, quit and close | These keys do that in most programs, and some would be pressed by mistake | [Keys changed to those of other programs](fixes.md#keys-changed-to-those-of-other-programs) |
| Undo does nothing while typing or while points are edited | `^Z` and `F8` undo the last letter or change | Undo works while typing in other programs, and two undo keys that differ are confusing | [Keys changed to those of other programs](fixes.md#keys-changed-to-those-of-other-programs) |
| Pasting replaces the selection | The copy goes beside it | Pasting straight after copying seemed to do nothing | [Keys changed to those of other programs](fixes.md#keys-changed-to-those-of-other-programs) |
| A new view starts with the zoom and grid of new drawings | It starts as a copy of the window where it was chosen | The grid in use was missing, and the zoom could be that of another window | [How a new view starts](fixes.md#how-a-new-view-starts) |
| With several views, the zoom and grid of the one opened last are saved | Those of the window used to save are | The drawing opened again with settings from a window that the user was not working in | [Which view is saved](fixes.md#which-view-is-saved) |
| One menu at the pointer has all the commands | There is a menu bar, and a short menu at the pointer | People look for commands there | [Menus changed to those of other programs](fixes.md#menus-changed-to-those-of-other-programs) |
| Zoom lock is kept for new drawings if it is chosen in the menu, but not with `^L` | It is kept either way | A key and a menu entry with the same name should do the same | [Zoom lock with the key](fixes.md#zoom-lock-with-the-key) |
| Opening a file changes the zoom of new drawings | It does not | New drawings should start as the user left them, not as the last file was saved | [Zoom of new drawings after opening a file](fixes.md#zoom-of-new-drawings-after-opening-a-file) |
| Zooming in or out from a fraction only changes its first number, so 2:3 zooms out to 1:3, and 8:3 does not zoom in | It goes to the next of the usual steps, such as 1:2 or 3:1 | After zooming to a box, steps were uneven, and zooming in could stop at 1:1 | [Zoom steps from a fraction](fixes.md#zoom-steps-from-a-fraction) |
| Path edit: choosing the Select tool finishes editing with nothing selected, although a click with Select selects the path again | Both select it | Both ways of going back to Select should do the same, and the path is usually wanted next | [Choosing Select while editing points](fixes.md#choosing-select-while-editing-points) |
| Style menu: typed numbers that are out of range are ignored, and what is not a number counts as 0 | The nearest number in the range is used, and only what is not a number is ignored | Return seemed to do nothing, or made a line thin because of a slip | [Typed styles out of range](fixes.md#typed-styles-out-of-range) |
| A file dropped on the window replaces the selection, wherever it is dropped. One inserted with `⇧F2` is added to it | It goes where it is dropped. Nothing is removed, and only what was inserted is selected | The selected objects were deleted without being asked for, and the file did not go to the pointer | [Dropping a file with a selection](fixes.md#dropping-a-file-with-a-selection) |
| Inserting with `⇧F2` puts the file at the origin | It goes at the bottom left of what can be seen | The bottom of the sheet is often out of sight, so nothing seemed to happen | [Where a file is inserted](fixes.md#where-a-file-is-inserted) |
| Inserting text where there is a text area replaces its text, even if the area is behind other objects or the file was inserted with `⇧F2` | Only if the text is dropped on an area that is on top | Text was lost from an area that the user did not point at | [Text that replaces a text area](fixes.md#text-that-replaces-a-text-area) |
| A drawing that was empty takes the name of a DrawFile inserted into it, and counts as saved | It has no name until it is saved | `^S` would replace the inserted file without asking | [Name of a file inserted into an empty drawing](fixes.md#name-of-a-file-inserted-into-an-empty-drawing) |

Quirks of parts that are not ported yet are only in [re-draw-binary.md](re-draw-binary.md). Move them here
when the part is ported.
