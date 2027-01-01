# Quirks: odd behaviour the port copies from `!Draw` on purpose

Everything here looks wrong or surprising, but `!Draw` 1.47 does it and `plingdraw` copies it. **Do not fix
any of it without asking the user.** Mistakes that the port does fix are in [fixes.md](fixes.md), and how
`!Draw` works in general is in [re-draw-binary.md](re-draw-binary.md).

## Rules

- When you find a quirk, decide between this file and `fixes.md` with the rules in
  [fixes.md](fixes.md#rules), and add it in the same commit as the code.
- Give the address in `!Draw`, where the port does it, how it is known, and the test that covers it.
- "Live" means it was seen in the running program or in a file it saved. "Code" means it was only read from
  the disassembly, so it is worth trying in the live program before relying on it.
- If the user decides to fix a quirk, move its entry to `fixes.md`.

## Results that look slightly wrong

Correcting any of these would make files differ from those `!Draw` saves.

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
| Path edit: where points overlap, the last one in the path is picked, not the nearest | `0x10884` | `src/path_edit.rs` | Code | `stage3_the_last_of_several_points_is_picked` |
| Path edit: Shift-dragging the first control point of an open path also turns the last one, at the far end | `0x11094` | `preceding` in `src/path_edit.rs` | Live | `stage3_path_edit_session_matches_draw` |
| Path edit: cancelling a drag leaves the point where it is, not where it started | `0x8518` | `PointDrag` in `src/path_edit.rs` | Code | `stage4_escape_leaves_a_dragged_point_where_it_is_like_draw` |
| Path edit: double-clicking a stack of paths alternates between the top two and never reaches a third | `0x10CB0` | `src/path_edit.rs` | Code | `stage3_double_click_alternates_between_the_top_two_paths` |
| Path edit: everything from entering to leaving is one undo step, even if nothing was changed, and `F8` does nothing meanwhile (`^Z` does: see [fixes.md](fixes.md#keys-changed-to-those-of-other-programs)) | `0x10EA4`, `0x29F38` | `PointTool::finish` in `src/point_tool.rs` | Code | `stage4_a_session_is_one_undo_step_like_draw` |
| Path edit: choosing a tool, even Select, does not select the path again, although a click with Select does | `0x10E6C` | `PointTool::finish` in `src/point_tool.rs` | Code | `stage4_changing_tool_while_editing_keeps_the_path_when_undone` |
| Path edit: if a control point is picked, it is the end of its segment that is red | `0xF1D0` | `PlingDrawApp::points_overlay` in `src/app.rs` | Code | None |
| Path edit menu: Delete segment and Flatten join can be chosen on a move, but do nothing | `0x18968` | `src/path_menu.rs` | Live that they can be chosen, code that they do nothing | `stage3_path_menu_greys_out_the_same_entries` |
| Tagged objects can be selected, but not moved | `0x202B8` | `translate` in `src/transform.rs` | Code | `stage3_tagged_objects_do_not_move` |
| Text entry: Return starts another line, although the `HelpT2` message says it finishes | `0x1CC04` | `new_line` in `src/text_entry.rs` | Live | `stage3_text_session_matches_draw` |
| Rectangle and ellipse: there is no minimum size, so a double-click leaves a shape with all its points in one place | `0x12F7C` | `src/shape_entry.rs` | Live | `stage3_shape_session_matches_draw` |
| Convert to path: text with only spaces becomes an empty group, which can still be selected | `0x236E4` | `outlined` in `src/to_path.rs` | Live | `stage3_converted_spaces_leave_an_empty_group_like_draw` |
| Paste over a selection that is the whole drawing: goes where it was copied from, not where the selection was | `0x164A8` | `paste` in `src/clipboard.rs` | Live | `stage3_paste_over_everything_ignores_the_selection_like_draw` |
| Paste: text in a tagged object keeps its font number, so it can change font in another drawing | `0x14008` | `for_each_font` in `src/clipboard.rs` | Code | None |
| Style menu: changing selected objects also changes the style of objects drawn later | `0x183AC` | `CurrentStyle::change` in `src/style.rs` | Live | `stage3_new_objects_get_the_last_style_chosen_like_draw` |
| Style menu: undo puts back the selected objects, but not the style of objects drawn later | `0x183AC` | `PlingDrawApp::change_style` in `src/app.rs` | Code | `stage4_undo_does_not_change_the_style_of_new_text_back_like_draw` |
| Style menu: typed numbers that are out of range are ignored, with no error | `0x184C8` | `in_range` in `src/style.rs` | Live | `stage3_typed_styles_out_of_range_are_ignored_like_draw` |
| Text in a missing font is drawn in the system font, but once it is rotated or mirrored it is replaced by a grey box with an error | `0xD1CC`, `0xD840`, `0xDEFC` | `render_text`, `render_transformed_text` in `src/render.rs` | Code | `stage3_missing_fonts_are_drawn_like_draw` |
| Style menu: System Font has no effect on rotated text, although other selected text changes | `0x22014` | `change_transformed_text` in `src/style.rs` | Live | `stage3_style_changes_match_draw` |
| A scale that is too large: the maximum in the message is worked out from the top of the selection, although the bottom is what moves | `0x28610` | `check_size` in `src/transform.rs` | Code | `stage3_a_stretch_that_is_too_large_changes_nothing` |
| Typed grid settings: the limits for X use the height of a pixel and of the screen, not the width | `0x1AFF0` | `GridAxis::typed` in `src/grid.rs` | Code | `stage3_typed_grid_spacing_is_limited_by_the_screen` |
| Isometric grid: drawn from the settings for X, but snapped to with those for Y, so after a `(y only)` change points do not go where the grid is | `0x175D4`, `0x17210` | `Marks::isometric` in `src/render.rs`, `snap_isometric` in `src/grid.rs` | Code | `stage4_isometric_grid_is_drawn_from_x_but_snaps_with_y_like_draw` |
| Grid without Auto adjust: points closer than a pixel fill the window with the grid colour | `0x17B30` | `Marks::rectangular` in `src/render.rs` | Code | None |
| Rotating by hand ignores a locked grid, although moving and stretching follow it | `0x17234` | `SelectTool::drag_to` in `src/select_tool.rs` | Code | `stage4_rotation_ignores_a_locked_grid_like_draw` |
| Zoom: fractions are not simplified, so zooming in from 2:3 gives 3:3, and zooming out gives 1:3 | `0xB9F4` | `stepped_in` in `src/zoom.rs` | Code | `stage3_zoom_steps_only_change_the_multiplier_of_a_fraction_like_draw` |
| Zoom dialog: Zoom lock has no effect on it | `0x1C2DC` | `Zoom::set` in `src/zoom.rs` | Code | `stage3_zoom_dialog_limits_numbers_and_ignores_the_lock_like_draw` |
| Zoom to a box: a factor that fits exactly is not used, only a smaller one | `0xB8D0` | `ZoomFactor::fitting` in `src/zoom.rs` | Code | `stage3_zoom_to_box_never_fits_exactly_like_draw` |
| Zoom to a box with Zoom lock: below 1:1 the zoom is rounded up, so the box may not fit | `0xB74C` | `Zoom::zoom_to_box` in `src/zoom.rs` | Code | `stage3_zoom_to_box_with_the_lock_can_be_too_close_like_draw` |
| Paper limits: the paper size does not change the limits shown, which are the printer's, or A4 without a printer | `0xBD2C` | `use_printer_limits` in `src/paper.rs` | Code | `stage3_paper_size_does_not_change_the_limits_like_draw` |
| Paper limits: choosing Reset when it is already ticked unticks it, and the limits stop following the printer | `0x1BD38` | `toggle_printer_limits` in `src/paper.rs` | Code | `stage3_choosing_reset_twice_stops_following_the_printer_like_draw` |
| Paper limits: limits that were moved are not saved | `0x1449C` | `Paper::store` in `src/paper.rs` | Code | None |
| Paper limits: landscape paper with a landscape page in the printer gives portrait limits | `0xBC38` | `use_printer_limits` in `src/paper.rs` | Code | None |
| Paper: an unknown size in a file counts as A4, with no size ticked in the menu | `0xBC7C` | `Paper::sheet` in `src/paper.rs` | Code | `stage3_unknown_paper_size_is_a4_like_draw` |
| New drawings: opening a file changes the zoom of new drawings, but not their paper, grid or Zoom lock | `0xB72C` | `View::open` in `src/view.rs` | Code | `stage4_opening_a_drawing_keeps_only_its_zoom_for_new_ones_like_draw` |
| New drawings: Zoom lock is kept for them if chosen in the menu, but not with `^L` | `0x1CBF4` | `View::apply` in `src/view.rs` | Code | `stage4_zoom_lock_by_key_is_not_kept_for_new_drawings_like_draw` |
| New drawings: portrait A4 opens part of the way down, at the height of landscape A4 | `0x3A254` | `NEW_WINDOW` in `src/view.rs` | Code | `stage4_the_window_stays_on_the_sheet` |
| Paper limits without margins: the top and right lines can be just off the sheet, so they cannot be seen | `0xE600` | `render_paper_limits` in `src/render.rs`, `View::sheet_size` in `src/view.rs` | Code | None |
| Dragging to the edge of the window scrolls it, except when moving objects | `0x88F0` | `SelectTool::scrolls_at_edge` in `src/select_tool.rs` | Code | `stage4_a_move_does_not_scroll_at_the_edge_like_draw` |
| A drag that starts near the edge scrolls at once, even if the pointer moves away from the edge | `0x886C` | `View::scroll_at_edge` in `src/view.rs` | Code | None |
| Undo: each click that changes the selection is a step, so undoing a drag of an unselected object takes two: the move, then the selection | `0x20A3C` | `SelectTool::press` in `src/select_tool.rs` | Live for a click with Adjust, otherwise code | `stage4_undo_and_redo_go_through_clicks_and_moves_like_draw` |
| Undo: clicking on nothing with Select is a step, even if nothing was selected | `0x20A3C` | `Selection::click` in `src/selection.rs` | Code | `stage4_clicks_on_nothing_are_undo_steps_like_draw` |
| Text areas: a missing font is replaced by the first font that is there, not the system font | `0x24670` | `src/text_area.rs` | Live | `stage3_text_areas_are_split_into_the_same_lines_as_draw` |
| Text areas: if the last colour in a paragraph is transparent, the whole paragraph is hidden, even text before it | `0x257F4` | `src/text_area.rs` | Code | None |
| Text areas: a word split at a soft hyphen can stick out by the hyphen, which is not checked to fit | `0x25448` | `src/text_area.rs` | Code | `stage3_words_are_split_at_soft_hyphens` |
| Text areas: if spaces before the end of a paragraph do not fit, the gap after the paragraph is left out | `0x25448` | `src/text_area.rs` | Code | None |
| Text areas: a column too narrow for one character is skipped | `0x25A28` | `src/text_area.rs` | Code | None |
| Inserting with `⇧F2` puts the file at the origin and adds it to the selection, but dropping one replaces the selection and ignores the pointer | `0x164A8` | `PlingDrawApp::insert_files` in `src/app.rs` | Live | `stage4_inserted_files_match_draw`, `stage4_dropped_files_go_to_the_pointer` |
| Inserting text where there is a text area replaces the text of that area, even if it is behind other objects | `0x2666C` | `text_area_at` in `src/import.rs` | Live | `stage4_inserted_files_match_draw` |
| Inserting a file abandons the line of text being typed, which undo does not bring back | `0x8518` | `PlingDrawApp::add_contents` in `src/app.rs` | Code | `stage4_inserting_abandons_the_line_being_typed_like_draw` |
| A DrawFile inserted into an empty drawing stays where it was made, and the drawing takes its name and settings | `0x164A8` | `PlingDrawApp::add_contents` in `src/app.rs` | Code | `stage4_a_drawfile_inserted_into_an_empty_drawing_becomes_the_drawing` |
| Only the first sprite in a file is loaded | `0x14934` | `sprite` in `src/import.rs` | Code | None |
| JPEGs: the size of a pixel is rounded down to a whole unit, so at 300 dpi and above they are a little too small | `0x14AF8` | `jpeg` in `src/import.rs` | Live | `stage4_inserted_files_match_draw` |
| JPEGs that do not give dots per inch or centimetre are taken to have 90 per inch, and the shape of their pixels is ignored | `JPEG_Info` in RISC OS | `jpeg_density` in `src/import.rs` | Live | `stage4_inserted_files_match_draw` |
| Undo: changing tool is a step, together with the line of text it completes and the selection it clears, so one undo removes the text | `0x8668` | `PlingDrawApp::set_tool` in `src/app.rs` | Live | `stage4_changing_tool_is_one_step_with_the_line_and_the_selection_like_draw` |
| Pasting objects abandons the line of text being typed, which undo does not bring back | `0x2B398` | `PlingDrawApp::paste` in `src/app.rs` | Code | `stage4_pasting_objects_abandons_the_line_being_typed_like_draw` |
| Undo with `F8` does nothing while there is a text caret (`^Z` does: see [fixes.md](fixes.md#keys-changed-to-those-of-other-programs)), even if nothing has been typed | `0x29F38` | `PlingDrawApp::can_undo` in `src/app.rs` | Live | `stage4_changing_tool_is_one_step_with_the_line_and_the_selection_like_draw` |

Quirks of parts that are not ported yet are only in [re-draw-binary.md](re-draw-binary.md). Move them here
when the part is ported.
