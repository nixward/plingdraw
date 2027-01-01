//! The drawing in its window, with the marks on top of it.

use super::*;
use egui::scroll_area::{DragScroll, ScrollSource};

impl PlingDrawApp {
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let rect = self.scroll_area(ui);
        self.window.canvas_rect = rect;
        let size = rect.size();
        let response = ui.interact(rect, ui.id().with("canvas"), Sense::click_and_drag());
        self.mouse(ui, rect, &response);
        self.finish_drop(ui, rect);
        self.show_context_menu(ui, rect, &response);
        if (response.hovered() || response.dragged())
            && let Some(at) = ui.input(|input| input.pointer.latest_pos())
        {
            ui.ctx()
                .set_cursor_icon(self.cursor(pointer_in(&self.window.view, rect, at).at));
        }

        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, OUTSIDE_SHEET);
        // A `!Draw` window cannot show anything beyond the sheet.
        let (width, _) = self.window.view.sheet_size();
        let window = self.window.view.window();
        let sheet_end = Vec2::new((width - window.scroll_x) as f32, window.scroll_y as f32)
            / OS_UNITS_PER_POINT;
        let sheet = egui::Rect::from_min_size(rect.min, sheet_end.min(size));
        if let Some(texture) = self.rendered(ui.ctx(), size) {
            painter.with_clip_rect(sheet).image(
                texture,
                rect,
                egui::Rect::from_min_max([0.0, 0.0].into(), [1.0, 1.0].into()),
                Color32::WHITE,
            );
        }

        self.overlay(&painter.with_clip_rect(sheet), rect.min);
        if let (Some(Drag::Box(_, from)), Some(to)) = (self.drag, response.interact_pointer_pos()) {
            let from = self.on_screen(rect.min, f64::from(from.0), f64::from(from.1));
            let to = rect.clamp(to);
            let area = egui::Rect::from_two_pos(from, to);
            let corners = [
                area.left_top(),
                area.right_top(),
                area.right_bottom(),
                area.left_bottom(),
            ];
            skeleton(&painter, &[corners.to_vec()], true);
        }
    }

    /// The shape of the pointer, which says what the mouse does here.
    fn cursor(&self, at: Coord) -> CursorIcon {
        if matches!(self.drag, Some(Drag::Pan(..))) {
            return CursorIcon::Grabbing;
        }
        if self.window.next_box.is_some() {
            return CursorIcon::Crosshair;
        }
        if let Some(points) = &self.points {
            let scale = HitScale::new(self.window.view.zoom().factor().value());
            return match self.drag {
                Some(Drag::Box(..)) => CursorIcon::Crosshair,
                Some(_) => CursorIcon::Grabbing,
                None if points.is_on_point(self.objects(), at, scale) => CursorIcon::Grab,
                None => CursorIcon::Default,
            };
        }
        match (self.tool, self.drag) {
            (_, Some(Drag::Box(..))) | (Tool::Path(_) | Tool::Shape(_), _) => CursorIcon::Crosshair,
            (Tool::Text, _) => CursorIcon::Text,
            (Tool::Select, drag) => {
                let scale = HitScale::new(self.window.view.zoom().factor().value());
                match self.select.part_at(self.objects(), at, scale) {
                    Some(Part::Body) => CursorIcon::Move,
                    Some(Part::Stretch) => CursorIcon::ResizeNwSe,
                    Some(Part::Rotate) if drag.is_some() => CursorIcon::Grabbing,
                    Some(Part::Rotate) => CursorIcon::Grab,
                    None => CursorIcon::Default,
                }
            }
        }
    }

    /// What to do next with the tool in use, for the status bar.
    pub(super) fn hint(&self) -> &'static str {
        match self.window.next_box {
            Some(BoxDrag::Zoom) => return "Drag a box around what to zoom to. Esc cancels",
            Some(BoxDrag::OuterLimits) => {
                return "Drag a box for the edges of the paper. Esc cancels";
            }
            Some(BoxDrag::InnerLimits) => {
                return "Drag a box for the part inside the margins. Esc cancels";
            }
            None => {}
        }
        if self.points.is_some() {
            return "Drag points to move them. Click outside the path to finish";
        }
        match self.tool {
            Tool::Select if self.select.selection().is_empty() => {
                "Click an object, or drag a box around several"
            }
            Tool::Select => {
                let mut selected = self.select.selection().objects().iter();
                // The system font has no circle, for example.
                if selected.any(|&i| self.objects().get(i).is_some_and(can_rotate)) {
                    "Drag to move, the square to stretch, or the circle to rotate. Shift+click adds"
                } else {
                    "Drag to move, or the square to stretch. Shift+click adds"
                }
            }
            Tool::Text if self.text.is_empty() => "Click where the text starts",
            Tool::Text => "Type the text. Return starts another line",
            Tool::Path(_) if self.draw.is_empty() => "Click where the path starts",
            Tool::Path(_) => "Click for each point. Double-click or right-click to finish",
            Tool::Shape(ShapeTool::Rectangle) if self.draw.is_empty() => "Click for a corner",
            Tool::Shape(ShapeTool::Rectangle) => "Click for the opposite corner",
            Tool::Shape(ShapeTool::Ellipse) if self.draw.is_empty() => "Click for the centre",
            Tool::Shape(ShapeTool::Ellipse) => "Click for the size",
        }
    }

    /// Shows the scroll bars, and scrolls with them and the wheel. Returns the area inside.
    fn scroll_area(&mut self, ui: &mut Ui) -> egui::Rect {
        ui.spacing_mut().scroll = ScrollStyle {
            bar_width: SCROLL_BAR_WIDTH,
            bar_inner_margin: 0.0,
            handle_min_length: 2.0 * SCROLL_BAR_WIDTH,
            ..ScrollStyle::solid()
        };
        let (width, height) = self.window.view.sheet_size();
        let window = self.window.view.window();
        let points = |x: i32, y: i32| vec2(x as f32, y as f32) / OS_UNITS_PER_POINT;
        // The middle button is usually the wheel, which turns easily while it is pressed. `egui` goes
        // on scrolling for some frames after that.
        self.window.wheel_blocked = ui.input(|input| {
            let moving = input.smooth_scroll_delta != Vec2::ZERO || input.zoom_delta() != 1.0;
            input.pointer.middle_down() || self.window.wheel_blocked && moving
        });
        // `!Draw`'s window always has both bars.
        let area = ScrollArea::both()
            .auto_shrink(false)
            .scroll_source(ScrollSource {
                drag: DragScroll::Never,
                mouse_wheel: !self.window.wheel_blocked,
                ..ScrollSource::default()
            })
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
            .scroll_offset(points(window.scroll_x, height - window.scroll_y))
            .show(ui, |ui| ui.allocate_space(points(width, height)));

        let size = area.inner_rect.size() * OS_UNITS_PER_POINT;
        let offset = (area.state.offset * OS_UNITS_PER_POINT).round();
        self.window.view.resize(size.x as i32, size.y as i32);
        self.window
            .view
            .scroll_to(offset.x as i32, height - offset.y as i32);
        area.inner_rect
    }

    /// Where a point in the drawing is, if the top left of the window is at `origin`.
    fn on_screen(&self, origin: Pos2, x: f64, y: f64) -> Pos2 {
        let pixels = self
            .window
            .view
            .transform(1.0 / f64::from(OS_UNITS_PER_POINT));
        let point = pixels.map_point((x, y).into());
        origin + vec2(point.x as f32, point.y as f32)
    }

    /// Draws the boxes and handles of selected objects, and the boxes of a drag.
    fn overlay(&self, painter: &Painter, origin: Pos2) {
        let handle = HANDLE_SIZE as f32 / OS_UNITS_PER_POINT;
        for &index in self.select.selection().objects() {
            let Some(object) = self.objects().get(index) else {
                continue;
            };
            let selection = self.select.selection();
            let Some(bbox) = selection.bbox_of(self.objects(), index) else {
                continue;
            };
            let bottom_left = self.on_screen(origin, bbox.x0.into(), bbox.y0.into());
            let top_right = self.on_screen(origin, bbox.x1.into(), bbox.y1.into());
            let bottom_right = pos2(top_right.x, bottom_left.y);
            let top_left = pos2(bottom_left.x, top_right.y);
            // Every dash takes memory, and the box in a damaged file can be very large. Edges that
            // cannot be seen are brought closer, but stay out of sight.
            let near = painter.clip_rect().expand(8.0);
            let edges = [bottom_left, bottom_right, top_right, top_left, bottom_left]
                .map(|corner| near.clamp(corner));
            // 2 pixels on and 2 off (`0xfa00`).
            painter.extend(Shape::dashed_line(&edges, (1.0, SELECTION), 2.0, 2.0));

            let square = |from: Pos2, to: Vec2| {
                let square = egui::Rect::from_two_pos(from, from + to);
                let kind = egui::StrokeKind::Middle;
                painter.rect(square, 0.0, Color32::WHITE, (1.0, SELECTION), kind);
            };
            square(bottom_right, vec2(handle, handle));
            if can_rotate(object) {
                // A square too in `!Draw`, so that they look the same. It is picked as one.
                let centre = top_right + vec2(handle, -handle) / 2.0;
                painter.circle(centre, handle / 2.0, Color32::WHITE, (1.0, SELECTION));
            }
        }
        for corners in self.select.outlines(self.objects()) {
            let corners = corners.map(|corner| self.on_screen(origin, corner.x, corner.y));
            skeleton(painter, &[corners.to_vec()], true);
        }
        if let Some(path) = self.draw.preview() {
            self.path_skeleton(painter, origin, path);
            self.entry_marks(painter, origin);
        }
        self.points_overlay(painter, origin);
        if let Some(caret) = self.text.caret(&self.document.fonts) {
            let (x, y) = caret.bottom;
            let bottom = self.on_screen(origin, x.into(), y.into());
            let top = self.on_screen(origin, x.into(), f64::from(y) + f64::from(caret.height));
            let [r, g, b] = DESKTOP_COLOURS[CARET];
            let stroke = (1.0, Color32::from_rgb(r, g, b));
            let ends = vec2(CARET_ENDS, 0.0);
            painter.line_segment([bottom, top], stroke);
            painter.line_segment([bottom - ends, bottom + ends], stroke);
            painter.line_segment([top - ends, top + ends], stroke);
        }
    }

    /// Marks the points of the path being entered (`0xf0b0`).
    fn entry_marks(&self, painter: &Painter, origin: Pos2) {
        let at = |(x, y): Coord| self.on_screen(origin, x.into(), y.into());
        let marks = self.draw.marks();
        let handles = marks.handles.iter();
        let handles: Vec<_> = handles.map(|&(end, c)| vec![at(end), at(c)]).collect();
        skeleton(painter, &handles, false);
        // The ends come last, as a control point can be in the same place.
        for (_, control) in marks.handles {
            point_mark(painter, at(control), CONTROL_POINT);
        }
        for end in marks.ends {
            point_mark(painter, at(end), END_POINT);
        }
    }

    /// Draws the path whose points are being edited, with a mark for each point (`0xf1d0`).
    /// The segment that was picked and the mark at its end are red.
    fn points_overlay(&self, painter: &Painter, origin: Pos2) {
        let Some(points) = &self.points else {
            return;
        };
        let Some(path) = points.path(self.objects()) else {
            return;
        };
        self.path_skeleton(painter, origin, path.clone());

        let at = |p: kurbo::Point| self.on_screen(origin, p.x, p.y);
        let elements = path.elements();
        let picked = points.picked().map(|picked| picked.element);
        let mut handles = Vec::new();
        let mut marks = Vec::new();
        let mut from = None;
        for (index, &element) in elements.iter().enumerate() {
            if let (PathEl::CurveTo(c1, c2, to), Some(from)) = (element, from) {
                handles.push(vec![at(from), at(c1)]);
                handles.push(vec![at(c2), at(to)]);
                marks.push((PointKind::Control1, at(c1), false));
                marks.push((PointKind::Control2, at(c2), false));
            }
            if let Some(to) = element.end_point() {
                marks.push((PointKind::End, at(to), picked == Some(index)));
            }
            if picked == Some(index)
                && let (PathEl::LineTo(_) | PathEl::CurveTo(..), Some(from)) = (element, from)
            {
                let segment = BezPath::from_vec(vec![PathEl::MoveTo(from), element]);
                for line in self.screen_lines(origin, segment) {
                    painter.add(Shape::line(line, (2.0, SELECTION)));
                }
            }
            from = element.end_point();
        }
        skeleton(painter, &handles, false);
        // The start of a closed path is under its end, so the picked mark comes last.
        marks.sort_by_key(|&(_, _, picked)| picked);
        for (kind, at, picked) in marks {
            let colour = match kind {
                _ if picked => SELECTION,
                PointKind::End => END_POINT,
                PointKind::Control1 | PointKind::Control2 => CONTROL_POINT,
            };
            point_mark(painter, at, colour);
        }
    }

    /// Draws the path being entered as a thin line.
    fn path_skeleton(&self, painter: &Painter, origin: Pos2, path: BezPath) {
        skeleton(painter, &self.screen_lines(origin, path), false);
    }

    /// Straight lines on the screen for each segment of a path.
    fn screen_lines(&self, origin: Pos2, mut path: BezPath) -> Vec<Vec<Pos2>> {
        let pixels = self
            .window
            .view
            .transform(1.0 / f64::from(OS_UNITS_PER_POINT));
        let to_screen = Affine::translate((origin.x.into(), origin.y.into())) * pixels.affine;
        path.apply_affine(to_screen);
        let mut lines = Vec::new();
        for segment in path.segments() {
            let mut points = Vec::new();
            kurbo::flatten(segment.path_elements(FLATNESS), FLATNESS, |element| {
                if let PathEl::MoveTo(p) | PathEl::LineTo(p) = element {
                    points.push(pos2(p.x as f32, p.y as f32));
                }
            });
            lines.push(points);
        }
        lines
    }

    /// The picture for the canvas, drawn again only if something changed.
    fn rendered(&mut self, ctx: &egui::Context, size: Vec2) -> Option<egui::TextureId> {
        let pixels_per_point = ctx.pixels_per_point();
        let pixels = (size * pixels_per_point).round();
        let key = RenderKey {
            size: [pixels.x as u32, pixels.y as u32],
            pixels_per_point,
            view: self.window.view,
            drawn: self.drawn,
            edited: self.points.as_ref().map(PointTool::object),
        };
        if self
            .window
            .canvas
            .as_ref()
            .is_none_or(|(drawn, _)| *drawn != key)
        {
            let pixmap = self.render(key)?;
            let image = ColorImage::from_rgba_premultiplied(
                [pixmap.width() as usize, pixmap.height() as usize],
                pixmap.data(),
            );
            let texture = ctx.load_texture("draw_canvas", image, TextureOptions::LINEAR);
            self.window.canvas = Some((key, texture));
        }
        self.window.canvas.as_ref().map(|(_, texture)| texture.id())
    }

    fn render(&self, key: RenderKey) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(key.size[0], key.size[1])?;
        pixmap.fill(tiny_skia::Color::WHITE);
        let transform = key
            .view
            .transform(f64::from(key.pixels_per_point / OS_UNITS_PER_POINT));
        let paper = key.view.paper();
        if paper.is_shown() {
            render_paper_limits(
                &mut pixmap.as_mut(),
                paper.outer_limits(),
                paper.inner_limits(&self.printer),
                paper.sheet(),
                transform,
            );
        }
        // `!Draw` leaves out the path being edited too (`0x8df0`). Only its outline is shown,
        // so nothing is left where a segment was before it was dragged.
        let objects = &self.document.objects[..];
        let edited = key.edited.filter(|&index| index < objects.len());
        let (below, above) = edited.map_or((objects, &[][..]), |index| {
            (&objects[..index], &objects[index + 1..])
        });
        for objects in [below, above] {
            render_in_bands(&mut pixmap, objects, &self.document.fonts, transform);
        }
        // The caret alone has no text to draw.
        if let Some(line) = self.text.preview(&self.document.fonts) {
            let line = [DrawObject::Text(line)];
            render_objects(&mut pixmap.as_mut(), &line, &self.document.fonts, transform);
        }
        let grid = key.view.grid();
        if grid.shown {
            render_grid(
                &mut pixmap.as_mut(),
                &key.view.resolved_grid(),
                DESKTOP_COLOURS[usize::from(grid.colour) % DESKTOP_COLOURS.len()],
                paper.sheet(),
                key.pixels_per_point.round() as u32,
                transform,
            );
        }
        Some(pixmap)
    }
}

/// The square on a point of a path (`0xeb98`).
fn point_mark(painter: &Painter, at: Pos2, colour: Color32) {
    let size = Vec2::splat(HANDLE_SIZE as f32 / OS_UNITS_PER_POINT);
    let mark = egui::Rect::from_center_size(at, size);
    let kind = egui::StrokeKind::Inside;
    painter.rect(mark, 0.0, colour, (1.0, SKELETON), kind);
}

fn skeleton(painter: &Painter, lines: &[Vec<Pos2>], closed: bool) {
    // All the edges come first, so that they do not cover the ends of other lines.
    for stroke in [(3.0, SKELETON_EDGE), (1.0, SKELETON)] {
        painter.extend(lines.iter().cloned().map(|points| {
            if closed {
                Shape::closed_line(points, stroke)
            } else {
                Shape::line(points, stroke)
            }
        }));
    }
}
