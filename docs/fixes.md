# Fixes: where the port differs from `!Draw` on purpose

`plingdraw` copies `!Draw` 1.47, mistakes included, unless a mistake is listed under
[Fixed](#fixed) or [Quirks changed for users](#quirks-changed-for-users). The odd behaviour it copies is in [quirks.md](quirks.md). Check both files before changing behaviour that looks wrong, and before treating a
difference from a reference file as a bug in the port.

How `!Draw` works in general is in [re-draw-binary.md](re-draw-binary.md).

## Rules

- **Fix** a mistake only if it damages the drawing or acts on the wrong thing. **Keep** it if it only makes
  a result slightly different, so that files still match. If it is not clear which, ask the user.
- Every fix needs an entry here, a comment in the code that links to this file, and a test.
- If a reference file saved by `!Draw` contains the mistake, leave the file alone. The test should check
  that the mistake is there, then expect the fixed result.
- Say how the mistake is known: seen in the live program, or read from the code only.
- A quirk that is kept goes in [quirks.md](quirks.md), so that nobody fixes it by accident. One that is changed goes in the
  table there too, with the reason.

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

### Convert to path with a missing font

- **`!Draw`:** deletes the text. The rest of the selection is converted, and there is no error.
- **Cause:** text in a missing font is drawn with the system font instead (`0xD1CC`), which adds nothing to
  the Font Manager's buffer, so `0x236E4` puts nothing in the text's place.
- **Known from:** the live program, in `tests/data/draw147_to_path_missing_font.aff`.
- **Port:** leaves the text as it is. `convert_to_path` in `src/to_path.rs`.
- **Test:** `stage3_text_in_a_missing_font_is_not_deleted`.

### Message tokens that are too short

- **`!Draw`:** `?` in the `Messages` file matches the end of the token asked for as well as any character, so
  asking for `CHG` can find the text for `CHG?40` (`0x2F008`).
- **Known from:** the code only.
- **Port:** `?` only matches a character. `matches` in `src/messages.rs`.
- **Test:** `stage3_messages_lookup_follows_draw`.

### Empty scale box in the Transform menu

- **`!Draw`:** an empty X scale, Y scale, Line scale or Magnify box counts as 0, so pressing Return flattens
  the selection, with no error.
- **Cause:** when `sscanf` finds no number, `0x191B4` uses 0. That is harmless for Rotate, but the scale that
  changes nothing is 1.
- **Known from:** the live program for X scale, in `tests/data/draw147_transform_menu_6.aff`. The code only for
  the others, and for a box with just `-` or `.`.
- **Port:** a box with no number does nothing. Typing 0 still flattens the selection.
  `TransformEntry::typed` in `src/transform.rs`.
- **Tests:** `stage3_an_empty_scale_does_not_flatten_the_selection`,
  `stage3_transform_boxes_need_a_number`.

### Zoom of 0 or above 8 in a file

- **`!Draw`:** uses the zoom in a file as it is (`0x143E8`). A divider of 0 is a division by zero, and `^W` goes on
  increasing a multiplier that is already above 8. `!Draw` never saves such a zoom, so this needs a damaged file.
- **Known from:** the code only.
- **Port:** brings both numbers into the range 1 to 8. `Zoom::load` in `src/zoom.rs`.
- **Test:** `stage3_zoom_in_a_damaged_file_is_brought_into_range`.

### Grid size out of range in a file

- **`!Draw`:** uses the spacing and subdivisions in a file as they are (`0x14194`). Zero subdivisions is a division
  by zero, and a tiny isometric grid takes very long to draw. `!Draw` never saves such a grid, so this needs a
  damaged file.
- **Known from:** the code only.
- **Port:** brings the spacing and subdivisions into a safe range, and does not draw an isometric grid with major
  points too close together. `DrawingGrid::load` in `src/grid.rs`, `Marks::isometric` in `src/render.rs`.
- **Test:** `stage4_grid_in_a_damaged_file_is_brought_into_range`.

### Undoing a rotation

- **`!Draw`:** records only the angle of a rotation, and undoes it by turning the objects back (`0x29A18`). It turns
  them about the middle of their box as it is then (`0x27354`), which for most shapes is not the point they were
  turned about, so they end up in a different place. A right-angled triangle turned by 45° comes back a quarter of
  its width to the right and a tenth of its height down. Paths also move another unit down and left. Redo turns the objects again.
- **Known from:** the live program for undo, in `tests/data/draw147_undo_rotation_after.aff`. The code only for redo.
- **Port:** undo and redo put back the objects exactly. `Step::change` in `src/history.rs`.
- **Tests:** `stage4_undoing_a_rotation_does_not_move_objects_like_draw`,
  `stage4_undoing_a_rotation_or_stretch_is_exact`.

### Size of the undo buffer

- **`!Draw`:** keeps steps in a buffer of 8192 bytes, or the size in its Choices, and forgets the oldest when it is
  full. A single step that does not fit, such as stretching a large path, cannot be undone, and every earlier step
  is lost with it, with no warning (`0x291EC`).
- **Known from:** the code only.
- **Port:** there is no limit. The size in a file's options is kept but not used, as in `!Draw`. `History` in
  `src/history.rs`.
- **Test:** `stage4_large_changes_can_be_undone`.

### Underline of large text

- **`!Draw`:** in text above about 72 point, multiplied by the zoom, the underline of transformed text jumps up to the
  baseline and goes through letters like g. The same text is underlined normally when zoomed out.
- **Cause:** `0xD948` reads the position and thickness from `+14` and `+15` of the block that `Font_ReadFontMetrics`
  returns, which are part of the font's height. They are at `+28` and `+29`. In smaller text the bytes read are 0,
  which means the defaults.
- **Known from:** the live program, at 90 point.
- **Port:** uses the defaults at every size, not the font's own numbers, so that other text matches `!Draw`.
  `Underline` in `src/fonts.rs`.
- **Test:** `stage3_large_text_is_underlined_like_small_text`.

### Fonts of text in tagged objects

- **`!Draw`:** saves only the fonts that are used, but does not look for them in tagged objects (`0x156B4`). If no other
  text uses a font, it is missing from the saved file, so the tagged text loses its font.
- **Known from:** the code only.
- **Port:** saves all the fonts if there is a tagged object. `fonts_used` in `src/save.rs`.
- **Test:** `stage4_only_fonts_that_are_used_are_saved`.

### Undoing a file dropped on a selection

- **`!Draw`:** a dropped file replaces the selection, but removing the selection is recorded as part of the step before.
  Undo takes the new objects out without putting the old ones back, and a second undo also undoes that earlier step.
- **Cause:** `0x164A8` deletes the selection (`0x13E54`) before it starts a step (`0x296BC`).
- **Known from:** the live program.
- **Port:** the whole insertion is one step, and [the selected objects stay](#dropping-a-file-with-a-selection).
  `PlingDrawApp::add_contents` in `src/app/files.rs`.
- **Tests:** `stage4_an_insertion_is_one_step`, `stage4_inserting_keeps_the_selected_objects`.

### Dropping a file that cannot be loaded

- **`!Draw`:** deletes the selection before it looks at what is in the file, so a damaged file or one of an unknown
  type leaves the drawing without the selected objects.
- **Cause:** the order in `0x164A8`, as above.
- **Known from:** the code only.
- **Port:** reads the file first, and changes nothing if it cannot be used. `PlingDrawApp::insert_files` in `src/app/files.rs`.
- **Test:** `stage4_files_that_cannot_be_inserted_change_nothing`.

### Undoing a change of tool after path edit

- **`!Draw`:** if a tool is chosen while the points of a path are edited, the edited path is recorded in the step of the
  tool, and the path from before in the step before that. The first undo should take the path out of the drawing, and
  only the second puts the old one back.
- **Cause:** `0x8668` starts a step (`0x296BC`) before it finishes editing (`0x10E6C`), which records the path.
- **Known from:** the code only.
- **Port:** all the editing is one step, and the change of tool another. `PlingDrawApp::set_tool` in `src/app.rs`.
- **Test:** `stage4_changing_tool_while_editing_keeps_the_path_when_undone`.

### Boxes of paths that were edited but not changed

- **`!Draw`:** recalculates the box of a path when editing finishes, even if nothing was changed (`0x10D84`).
- **Known from:** the code only.
- **Port:** keeps the old box if the path is the same. The port's boxes differ by a few units from those in files that
  `!Draw` saved, so looking at the points would otherwise count as a change and ask to be saved. Saving during editing
  also brings the boxes up to date. `PointTool::update_boxes` in `src/point_tool.rs`.
- **Tests:** `stage4_editing_without_a_change_does_not_modify_the_drawing`,
  `stage4_saving_while_editing_updates_the_box_and_goes_on`.

## Quirks changed for users

These are not rules broken by `!Draw`, and a user can live with each of them. The user asked for the quirks to be
reviewed, and for those to be fixed where that helps more than being the same as `!Draw`. None of them changes the
objects of a drawing from `!Draw` when it is saved. The quirks that were kept, and a table of these with the reasons, are in [quirks.md](quirks.md).

### Cancelling the drag of a point

- **`!Draw`:** Escape stops the drag, but leaves the point where it was dragged to (`0x8518`).
- **Known from:** the code only.
- **Port:** puts the path back as it was, as Escape does for a drag with the Select tool. `PointTool::cancel_drag` in
  `src/point_tool.rs`.
- **Test:** `stage4_escape_puts_a_dragged_point_back`.

### Shift-dragging the first control point of an open path

- **`!Draw`:** Shift turns the control point on the other side of the node too. At the start of an open path there is
  none, so it takes the last control point of the path, and turns that about the far end (`0x11094`).
- **Known from:** the live program, in `tests/data/draw147_path_edit.aff`.
- **Port:** moves only the control point that is dragged. Closed paths still go round. `preceding` in
  `src/path_edit.rs`.
- **Test:** `stage3_path_edit_session_matches_draw`.

### Double-clicking a stack of paths in path edit

- **`!Draw`:** edits the topmost of the other paths, so it alternates between the top two and never reaches a third
  (`0x10CB0`).
- **Known from:** the code only.
- **Port:** goes down through the paths, then back to the topmost, as a double-click with the Select tool does.
  `PathEdit::adjust_double_click` in `src/path_edit.rs`.
- **Test:** `stage3_double_click_goes_through_all_the_paths`.

### Double-clicking a column of a text area

- **`!Draw`:** a double-click on a selected column selects the text area again (`0x1F2D8`), so objects below the area cannot be
  reached there by double-clicking.
- **Cause:** it looks for the next object from the position of the column in the file, which is inside the area.
- **Known from:** the code only.
- **Port:** goes on to the next object below the area. `Selection::double_click` in `src/selection.rs`.
- **Test:** `stage4_double_clicks_go_through_the_column_to_what_is_below`.

### Picking one of several points that are close together

- **`!Draw`:** picks the last point of the path within 16 OS units of the pointer, not the nearest (`0x10884`), so a
  short line has to be zoomed in on before its start can be picked.
- **Known from:** the code only.
- **Port:** picks the nearest. Of points in the same place, it is still the last. `point_at` in `src/path_edit.rs`.
- **Test:** `stage3_the_nearest_point_is_picked_then_the_last`.

### Delete segment and Flatten join on a move

- **`!Draw`:** both can be chosen when the picked point is the start of a subpath, but do nothing (`0x18968`).
- **Known from:** the live program that they can be chosen, the code that they do nothing.
- **Port:** greys them out. `PathEdit::is_available` in `src/path_menu.rs`.
- **Test:** `stage3_path_menu_greys_out_entries_that_would_do_nothing`.

### Looking at the points of a path

- **`!Draw`:** editing points is an undo step even if nothing was changed (`0x10EA4`), so the next undo seems to do
  nothing, and what was undone before can no longer be redone.
- **Known from:** the code only.
- **Port:** it is a step only if something changed. `PointTool::finish` in `src/point_tool.rs`.
- **Test:** `stage4_a_session_is_one_undo_step_if_it_changes_anything`.

### Clicking on nothing

- **`!Draw`:** a click on nothing with Select is an undo step even if nothing was selected (`0x20A3C`), so the next undo
  seems to do nothing, and what was undone before can no longer be redone.
- **Known from:** the code only.
- **Port:** clicks and boxes are steps only if they change the selection. `Selection::click` in `src/selection.rs`,
  `SelectTool::release` in `src/select_tool.rs`.
- **Tests:** `stage4_clicks_on_nothing_are_not_undo_steps`,
  `stage4_a_box_after_a_click_on_nothing_is_a_step_of_its_own`.

### Moving tagged objects

- **`!Draw`:** a tagged object can be selected, but stays behind when the selection or its group is moved (`0x202B8`).
- **Known from:** the code only.
- **Port:** moves the object in it. `translate_object` in `src/transform.rs`.
- **Test:** `stage3_tagged_objects_move_with_their_contents`.

### Rotating, stretching and styling tagged objects

- **`!Draw`:** a tagged object does not change when it is rotated, stretched or given another style, by itself or in a
  group (`0x27988`, `0x2853C`, `0x3ABE4`). It has no handle for rotating.
- **Known from:** the code only.
- **Port:** changes the object in it as if it were by itself, and shows its style. The data after that object stays as it
  is. Convert to path still leaves tagged objects alone. `rotate_object`, `stretch_object`, `scale_line_widths` and
  `update_bbox` in `src/transform.rs`, `change_object` in `src/style.rs`, `can_rotate` in `src/selection.rs`.
- **Test:** `stage3_what_is_in_a_tagged_object_changes_as_it_would_by_itself`.

### Pasting or inserting text in tagged objects

- **`!Draw`:** does not change the font number of text in a tagged object to that of the drawing it is pasted or
  inserted into (`0x14008`), so the text can change to another font.
- **Known from:** the code only.
- **Port:** changes the number there too. `for_each_font` in `src/clipboard.rs`.
- **Test:** `stage3_text_in_a_tagged_object_keeps_its_font_when_pasted`.

### Double-clicking with the rectangle and ellipse tools

- **`!Draw`:** leaves a shape with all its points in one place (`0x12F7C`). It can hardly be seen, but is saved and
  selected with everything else.
- **Known from:** the live program, in `tests/data/draw147_shape_entry.aff`.
- **Port:** adds nothing. Shapes with only a width or only a height are still added. `ShapeEntry::finish` in
  `src/shape_entry.rs`.
- **Tests:** `stage3_shape_session_matches_draw`, `stage3_shapes_only_exist_between_two_clicks`.

### Transformed text in a missing font

- **`!Draw`:** draws upright text in a missing font with the system font (`0xD1CC`), but shows the Font Manager's error
  in a grey box instead of text that was rotated or mirrored (`0xD840`, `0xDEFC`).
- **Known from:** the code only.
- **Port:** uses the system font for both, so that the text can be read. Drawings from RISC OS often have fonts that are
  not on Linux. The object still names its own font. `draw_transformed_text` in `src/render.rs`.
- **Test:** `stage3_text_in_a_missing_font_can_be_read`.

### Isometric grid with different settings for Y

- **`!Draw`:** draws the grid from the settings for X (`0x175D4`), but snaps to one from those for Y (`0x17210`). After a
  `(y only)` change, points do not go where the grid is.
- **Known from:** the code only.
- **Port:** uses those for Y for both, so that points go where they would in `!Draw`. `Marks::isometric` in
  `src/render.rs`.
- **Test:** `stage4_isometric_grid_is_drawn_where_points_snap_to`.

### Paper limits without a printer

- **`!Draw`:** shows the limits of A4 if there is no printer, even if another paper size is chosen (`0xBD2C`).
- **Known from:** the code only.
- **Port:** shows those of the paper size. The app has no printers, so the limits would always be wrong for other sizes.
  With a printer, `src/paper.rs` still does what `!Draw` does. `Paper::use_printer_limits` in `src/paper.rs`.
- **Test:** `stage3_paper_size_only_changes_the_limits_without_a_printer`.

### Choosing Reset again in the Paper limits menu

- **`!Draw`:** unticks it (`0x1BD38`). The limits stay, but no longer follow the printer.
- **Known from:** the code only.
- **Port:** nothing changes. Otherwise the limits would no longer follow the paper size, for no reason that the user can
  see. `Paper::reset_limits` in `src/paper.rs`.
- **Test:** `stage3_choosing_reset_again_changes_nothing`.

### Paper limits at the edges of the sheet

- **`!Draw`:** without margins, the lines at the top and right can be just off the sheet, so they cannot be seen
  (`0xE600`).
- **Known from:** the code only.
- **Port:** draws those lines just inside the sheet. Limits elsewhere are where they were. `render_paper_limits` in
  `src/render.rs`.
- **Test:** `stage4_limits_at_the_edges_of_the_sheet_can_be_seen`.

### Grids that are too dense

- **`!Draw`:** without Auto adjust, points closer than a pixel are drawn a pixel apart (`0x17B30`), which fills the
  window with the colour of the grid. Crosses that touch do nearly the same.
- **Known from:** the code only.
- **Port:** leaves out dots less than 3 RISC OS pixels apart, and draws crosses less than 8 pixels apart as dots. Snapping
  does not change. `Marks` in `src/render.rs`.
- **Test:** `stage4_a_dense_grid_does_not_hide_the_drawing`.

### Zoom to a box with Zoom lock

- **`!Draw`:** below 1:1, rounds the zoom up to a power of two (`0xB74C`), so the box may not fit in the window.
- **Known from:** the code only.
- **Port:** rounds it down, as above 1:1. `Zoom::zoom_to_box` in `src/zoom.rs`.
- **Test:** `stage3_zoom_to_box_with_the_lock_still_shows_the_whole_box`.

### Inserting a file while typing

- **`!Draw`:** abandons the line of text, or the path or shape, that is being entered (`0x8518`). Undo does not bring it
  back.
- **Known from:** the code only.
- **Port:** completes it first, as changing the tool does. It is a step of its own. `PlingDrawApp::add_contents` in
  `src/app/files.rs`.
- **Test:** `stage4_inserting_completes_the_line_being_typed`.

### Pasting objects while typing

- **`!Draw`:** abandons what is being entered (`0x2B398`), as it does for an inserted file.
- **Known from:** the code only.
- **Port:** completes it first. `PlingDrawApp::paste` in `src/app.rs`.
- **Test:** `stage4_pasting_objects_completes_the_line_being_typed`.

### Drags that start near the edge of the window

- **`!Draw`:** scrolls at once, even if the pointer moves away from the edge (`0x886C`), so a box cannot be pulled out
  from there without the drawing moving.
- **Known from:** the code only.
- **Port:** scrolls once the pointer has been away from the edges, or outside the window. `PlingDrawApp::scroll_at_edge`
  in `src/app/input.rs`.
- **Test:** `stage4_a_drag_that_starts_at_the_edge_does_not_scroll_at_once`.

### Moving objects to the edge of the window

- **`!Draw`:** every drag scrolls the window at its edges except moving objects (`0x88F0`), so an object can only be
  moved as far as can be seen.
- **Known from:** the code only.
- **Port:** moving scrolls too. `PlingDrawApp::mouse` in `src/app/input.rs`.
- **Test:** `stage4_a_move_scrolls_at_the_edge`.

### Where a drawing opens

- **`!Draw`:** opens every window at the height of landscape A4 (`0x3A254`), which is part of the way down a portrait
  sheet, so the top of the drawing is out of sight.
- **Known from:** the code only.
- **Port:** opens at the top left of the sheet. `NEW_WINDOW` in `src/view.rs`.
- **Test:** `stage4_drawings_open_at_the_top_of_the_sheet`.

### How a new view starts

- **`!Draw`:** New view opens a window with the zoom, Zoom lock and grid of new drawings (`0xB4B8`), not those of the window
  where it was chosen. A grid that came with the file is missing, and the zoom is the last one used in any window.
- **Known from:** the code only.
- **Port:** the new window starts as a copy of that window, at the same place in the drawing. `PlingDrawApp::new_view` in
  `src/app.rs`.
- **Test:** `stage4_a_new_view_starts_as_a_copy_of_its_window`.

### Which view is saved

- **`!Draw`:** a file has one zoom and grid. With several views, they are those of the window opened last, whichever is used to
  save (`0x1449C`).
- **Known from:** the code only.
- **Port:** they are those of the window used to save. If that is closed before a file is chosen, another one is used.
  `PlingDrawApp::save_file` in `src/app/files.rs`.
- **Test:** `stage4_the_settings_of_the_view_used_to_save_are_saved`.

### Zoom lock with the key

- **`!Draw`:** new drawings keep Zoom lock if it is chosen in the menu, but not if it is changed with `^L` (`0x1CBF4`).
- **Known from:** the code only.
- **Port:** they keep it either way, so there is one command for both. `View::apply` in `src/view.rs`.
- **Test:** `stage4_keys_zoom_and_new_keeps_the_zoom_and_its_lock`.

### Zoom of new drawings after opening a file

- **`!Draw`:** the zoom saved in a file that is opened is used for new drawings too (`0xB72C`), but not its paper, grid or
  Zoom lock.
- **Known from:** the code only.
- **Port:** a file changes none of them. A zoom that the user chooses is still kept for new drawings. `View::open` in
  `src/view.rs`.
- **Test:** `stage4_opening_a_drawing_does_not_change_the_settings_of_new_ones`.

### Zoom steps from a fraction

- **`!Draw`:** a step only changes the multiplier of a fraction (`0xB9F4`). From 2:3 it zooms in to 3:3 and out to 1:3, half the
  size. At a multiplier of 8 it cannot zoom in, even at 8:8, which is 1:1. Zooming to a box often leaves such a fraction.
- **Known from:** the code only.
- **Port:** goes to the next of 1:8 to 1:2, 1:1 and 2:1 to 8:1 in that direction. Steps between those are as in `!Draw`, and
  fractions can still be typed. `ZoomFactor::stepped_in` and `ZoomFactor::stepped_out` in `src/zoom.rs`.
- **Test:** `stage3_zoom_steps_from_a_fraction_go_to_the_next_whole_step`.

### Choosing Select while editing points

- **`!Draw`:** if editing started from the Select tool, a click with Select finishes it and selects the path again, but choosing
  the Select tool finishes it with nothing selected (`0x10E6C`).
- **Known from:** the code only.
- **Port:** both select the path. Other tools still clear the selection. `PlingDrawApp::set_tool` in `src/app.rs`.
- **Test:** `stage4_choosing_select_while_editing_selects_the_path_again`.

### Typed styles out of range

- **`!Draw`:** ignores a line width, cap size or font size that is out of range, with no error (`0x184C8`). An empty box, or one
  with no number in it, counts as 0, so it makes a line as thin as possible.
- **Known from:** the live program for numbers out of range, the code only for an empty box.
- **Port:** uses the nearest number in the range, which the menu and the style panel then show. What is not a number is
  ignored. `StyleChange` in `src/style.rs`, `number_box` in `src/style_menu.rs`.
- **Tests:** `stage3_typed_styles_are_brought_into_range`,
  `stage4_a_typed_line_width_is_used_once_and_brought_into_range`.

### Dropping a file with a selection

- **`!Draw`:** a dropped file replaces the selected objects, and goes where they were and not to the pointer. A file inserted
  with `⇧F2` is added to the selection instead (`0x164A8`).
- **Known from:** the live program, in `tests/data/draw147_insert_3.aff` and `draw147_insert_1.aff`.
- **Port:** both only add objects, and select what was added, as Paste does. A dropped file always goes to the pointer.
  `PlingDrawApp::add_contents` in `src/app/files.rs`.
- **Tests:** `stage4_inserting_keeps_the_selected_objects`, `stage4_dropped_files_go_to_the_pointer`.

### Where a file is inserted

- **`!Draw`:** a file inserted with `⇧F2` goes at the origin, at the bottom left of the sheet (`0x164A8`), which may be out of
  sight.
- **Known from:** the live program, in `tests/data/draw147_insert_1.aff`.
- **Port:** it goes at the bottom left of the part of the sheet that can be seen, which is the origin if that is in view. It
  follows a locked grid. `View::bottom_left` in `src/view.rs`.
- **Test:** `stage4_shift_f2_inserts_and_f2_opens`.

### Text that replaces a text area

- **`!Draw`:** a text file replaces the text of a text area at the place where it goes, even if the area is behind other objects
  (`0x2666C`), and also with `⇧F2`, when the user has not pointed at anything.
- **Known from:** the live program, in `tests/data/draw147_insert_2.aff`.
- **Port:** the text is replaced only if the file is dropped on an area that is the topmost object there. Otherwise a new area
  is added. `text_area_at` in `src/import.rs`.
- **Test:** `stage4_text_only_replaces_that_of_a_text_area_it_is_dropped_on`.

### Name of a file inserted into an empty drawing

- **`!Draw`:** an empty drawing takes the name of a DrawFile that is inserted into it, and counts as unchanged (`0x164A8`). Its
  Save always asks, but here `^S` saves to the same file, so it would replace the one that was inserted.
- **Known from:** the code only.
- **Port:** the drawing keeps its own name, or has none, and counts as changed. It still takes the settings of the file, and
  the objects stay where they were made. Open is for working on the file itself. `PlingDrawApp::add_contents` in
  `src/app/files.rs`.
- **Test:** `stage4_saving_does_not_replace_a_file_that_was_inserted`.

## Keys changed to those of other programs

These are not mistakes in `!Draw`. The user asked for the keys that most programs have now, so that nobody has to
learn new ones. All the keys are in `src/shortcuts.rs`, and there is no setting for the old ones. Those not listed
here are as in `!Draw`, including every function key.

| Key | `!Draw` | Port | Still does what `!Draw` did |
|---|---|---|---|
| `^Z` | Clear the selection | Undo | `⇧F6` |
| `^S` | Snap to grid | Save to the same file | `⇧F5` |
| `^Q` | Zoom out | Quit | `^-` |
| `^W` | Zoom in | Close this view of the drawing, or quit if there is no other | `^+` |

New keys: `^N` for New, `^⇧N` for New window, `^P` for Print, `^⇧S` for Save as, `^Y` and `^⇧Z` for Redo, and `^+`, `^-` and `^0` for the zoom. `^D` is
Duplicate with a selection and zoom 1:1 without one.

- **Undo while typing:** in `!Draw` it does nothing while there is a text caret. `^Z`, `F8` and the menu remove the last
  letter, then the caret. In a path `^Z` removes the last point, and it abandons a shape. `PlingDrawApp::undo_typing_or_step` in `src/app.rs`.
- **Undo while editing points:** in `!Draw` it does nothing. `^Z`, `F8` and the menu reverse the last change to the points, back to
  where editing started, and `^Y` or `F9` does it again. `PointTool::undo` in `src/point_tool.rs`.
- **Pasting while typing:** text from another program goes into the line, and each line break starts a new one.
- **Pasting with a selection:** in `!Draw` the pasted objects replace the selection, at its bottom left (`0x2B398`), so
  pasting straight after Copy seems to do nothing. The app keeps the selected objects, and puts the new ones beside
  them, moved by as much as Duplicate does. Pasting again goes one step further. `PlingDrawApp::paste` in `src/app.rs`.
  `paste` in `src/clipboard.rs` still does what `!Draw` does, and is tested against files it saved.
- **Tests:** `stage4_undo_keys_reverse_each_change_to_the_points`, `stage4_pasting_keeps_the_original_and_moves_each_copy`, `stage4_ctrl_z_and_ctrl_y_undo_and_redo`, `stage4_undo_keys_remove_letters_while_typing`,
  `stage4_ctrl_s_saves_to_the_same_file_and_only_asks_if_there_is_none`,
  `stage4_ctrl_n_q_and_w_ask_before_changes_are_lost`, `stage4_zoom_keys_zoom_the_drawing_and_not_the_menus`,
  `stage4_text_from_other_programs_is_pasted_into_the_line_being_typed`.

## Menus changed to those of other programs

The user asked for this too. `!Draw` has one menu that opens at the pointer, with Save, Misc, Style, Enter, Select, Zoom
and Grid in it. The app has a menu bar with File, Edit, View, Tools, Object and Style, so that commands are where people
look for them. The commands do the same as in `!Draw`. The menus are in `src/app/menus.rs`.

| `!Draw` | Port |
|---|---|
| Save, and Insert file in Misc | File |
| Undo and Redo in Misc; Select all, Clear, Cut, Copy, Paste, Duplicate and Delete in Select | Edit |
| Zoom, Grid, Toolbox; Paper limits, Zoom lock and New view in Misc | View |
| Enter, and Select itself | Tools |
| Transform | A menu in Object |
| The rest of Select | Object, with Front and Back named Bring to front and Send to back |
| Edit in Select | Edit points or Edit text at the top of Object, whose entries become those of the path edit menu |
| Style | Style, and the panel beside the drawing |

The right button opens a short menu at the pointer with the clipboard and the order of objects. It first selects the object
there, unless that is part of the selection. While points are edited it has the path edit menu, and first picks the point
there, if there is one. See also [the mouse](#mouse-changed-to-that-of-other-programs).
`PlingDrawApp::show_context_menu` in `src/app/menus.rs`.

- **Tests:** `stage4_every_menu_opens_and_has_its_commands`,
  `stage4_the_right_button_opens_a_menu_about_the_object_there`,
  `stage4_the_menu_at_the_pointer_is_about_the_point_there`.

## Mouse changed to that of other programs

The user asked for this as well. In RISC OS the buttons are Select, Menu and Adjust, which nobody can guess on a Linux
desktop. What the buttons do here follows KDE programs. There is no setting for the old way.

| `!Draw` | Port |
|---|---|
| Menu, the middle button, opens the menu | The right button does |
| A click with Adjust finishes the path, shape or text being entered, and then edits its points (`0x13698`) | The right button finishes it, and nothing more |
| A click with Adjust and a drawing tool edits the path there (`0x13698`) | Edit points in the menu at the pointer |
| A click with Adjust adds an object to the selection, or removes it (`0x20D44`) | A click with Select and Shift |
| A drag with Adjust adds what a box touches to the selection, if there is one (`0x20DEC`) | A drag with Select and Shift, which needs no selection, and adds what is inside the box |
| A drag with Select and Shift clears the selection first (`0x20B68`) | It adds to the selection |
| While points are edited, Adjust picks and drags them, goes on to another path, and finishes where there is none (`0x10EF8`) | Select does |
| While points are edited, a click with Select finishes (`0x10E98`) | A click where there is no path |
| A drag with Shift and Adjust zooms to a box (`0xB7D4`) | Zoom to box in View, then a drag |
| A double-click with Shift and Adjust zooms out (`0xB9F4`) | `^-`, or the wheel with Ctrl |
| A drag with Ctrl sets the limits of the paper (`0x8B78`, `0x8BD4`) | Set paper edges and Set area inside margins in View, Paper, then a drag |
| A click with Ctrl moves the limits (`0x8AA0`) | Not in the app. The two entries above can put them anywhere |

- **Middle button:** a drag moves the view, as in Krita and Inkscape, and a click does nothing. As the button is usually the
  wheel, turning it does nothing while it is pressed. `Drag::Pan` in `src/app/input.rs`, and
  `PlingDrawApp::scroll_area` in `src/app/canvas.rs`.
- **Ctrl and the wheel:** in the app this zooms, a step for each notch, and keeps what is at the pointer in place. So does a
  pinch on a touchpad. `PlingDrawApp::wheel_zoom` in `src/app/input.rs`.
- **Adding to the selection:** the second click of a double-click with Shift does nothing, as with Adjust. A box that starts
  with such a click is the same undo step. `SelectTool::press_shift` in `src/select_tool.rs`.
- **Editing points:** Shift with a drag still turns both control points, and a double-click still goes on to the path below. A
  click inside the box of the path goes on editing it. `PointTool::press` in `src/point_tool.rs`.
- **Boxes chosen in a menu:** the next drag is for the box, whatever the tool, and the status bar says so. Escape goes back to
  the tool. Points that are being edited stay so, but in `!Draw` setting the limits finishes that (`0x921C`).
  `Window::next_box` in `src/app.rs`.
- **Tests:** `stage4_zoom_to_box_waits_for_a_drag`, `stage4_the_paper_menu_sets_the_limits`,
  `stage4_ctrl_and_shift_with_the_mouse_leave_the_paper_and_zoom_alone`,
  `stage4_ctrl_and_the_wheel_zoom_around_the_pointer`,
  `stage4_the_left_button_drags_points_and_finishes_outside_the_path`,
  `stage4_a_click_moves_on_to_another_path_or_finishes`,
  `stage4_the_right_button_finishes_what_is_drawn_and_then_opens_the_menu`,
  `stage4_a_drag_with_the_middle_button_moves_the_view`,
  `stage4_the_wheel_does_nothing_while_it_is_pressed`,
  `stage4_clicks_select_when_the_button_is_pressed`,
  `stage4_a_box_is_undone_together_with_the_click_that_started_it`.

## Hints added to the window

- The handle for rotating is a circle, and both handles are filled. In `!Draw` both are empty squares that look the same.
  They are where they were, and the same size to click on. `PlingDrawApp::overlay` in `src/app/canvas.rs`.
- The outlines of a drag, and the path or shape being entered, are dark grey (`0x60`) with a white edge. In `!Draw` they
  are light grey (`0xBB`), with a contrast of only 1.9:1 on white. `skeleton` in `src/app/canvas.rs`.
- The marks on the points of a path being entered or edited have a dark edge. `point_mark` in `src/app/canvas.rs`.
- The pointer changes with the tool, and over handles and selected objects. `PlingDrawApp::cursor` in `src/app/canvas.rs`.
- The status bar says what to do next with the tool in use. `!Draw` leaves this to the Help application.
- **Tests:** `stage4_the_outline_of_a_drag_can_be_seen_on_white_and_on_black`,
  `stage4_the_pointer_shows_what_a_drag_would_do`, `stage4_the_status_bar_says_what_to_do_next`.

## Toolbox pictures

The user asked for this. The pictures in `!Draw`'s toolbox are sprites of 32 × 26 pixels, and 32 × 30 for Select. It has no
larger ones, so on a screen with a high resolution each pixel became a square that could be seen.

- **Port:** at 1× the app shows the sprites. At any other scale it draws the same pictures as shapes, with a pixel for each
  one of the screen. `draw` in `src/toolbox_icons.rs`. They are made again when the scale changes, by `Icons::for_scale` in `src/toolbox.rs`.
- **Measured:** the shapes were fitted to the pixels of the sprites. The buttons have the same size and colours.
- **Different:** the edges of the buttons are all 2 pixels wide at 1×. In some of the sprites the top or bottom one is 1.
- **Tests:** `tests/stage4_toolbox_icons.rs`, which also compares the shapes with the sprites.

## Not covered here

JPEGs that are turned or mirrored are drawn by the port. `!Draw` shows the error "Transformed JPEG plotting is not supported
by this version of the SpriteExtend module" in their box, because RISC OS 5.30 can only scale them. The object in the file is
the same, so this only affects what is seen. Known from the live program.

Some differences are limits of the port, not decisions: the round caps of a line with no length are not measured,
nor drawn if the caps differ, and results can differ by a unit where RPCEmu or `kurbo` rounds differently. They are described with each
feature in [re-draw-binary.md](re-draw-binary.md).
