//! What the keys and the mouse do.

use super::*;

impl PlingDrawApp {
    /// Handles the keys, in the order they were pressed. Returns whether one that went to a
    /// tool was Tab.
    pub(super) fn keys(&mut self, ctx: &egui::Context) -> bool {
        // `egui` has already handled an Escape that leaves a box.
        let in_box = self.window.keys_in_menu || ctx.egui_wants_keyboard_input();
        let mut tab = false;
        let events = ctx.input_mut(|input| std::mem::take(&mut input.events));
        let mut unused = Vec::with_capacity(events.len());
        for event in events {
            let is_tab = matches!(
                event,
                Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.ctrl
            );
            // The prompt may have been opened by the key before.
            if self.has_prompt() || !self.key(ctx, &event, in_box) {
                unused.push(event);
            } else {
                tab |= is_tab;
            }
        }
        ctx.input_mut(|input| input.events = unused);
        tab
    }

    /// Handles one event if it is a key that does something. Returns whether it was.
    fn key(&mut self, ctx: &egui::Context, event: &Event, in_box: bool) -> bool {
        if !in_box
            && let Event::Paste(text) = event
            && let Some(drawing) = self.copied_drawing(Some(text))
        {
            self.paste(&drawing);
            return true;
        }
        if !in_box && !self.text.is_empty() && self.type_text(event) {
            self.redraw();
            return true;
        }
        if !in_box
            && self.points.is_some()
            && let Some(entry) = point_entry(event)
        {
            self.choose_point_entry(entry);
            return true;
        }
        let command = match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if !in_box && !modifiers.ctrl {
                    match key {
                        Key::Tab => {
                            self.set_tool(Tool::Text);
                            return true;
                        }
                        Key::Enter if !self.draw.is_empty() => {
                            self.complete_entry();
                            return true;
                        }
                        Key::Escape => {
                            // Otherwise it closes a menu.
                            let used = self.is_entering()
                                || self.select.is_dragging()
                                || matches!(self.drag, Some(Drag::Point));
                            self.cancel();
                            return used;
                        }
                        _ => {}
                    }
                }
                shortcuts::command(*modifiers, *key)
            }
            // With nothing selected, `egui` may have text of its own to copy.
            Event::Cut if !self.select.selection().is_empty() => Some(Command::Cut),
            Event::Copy if !self.select.selection().is_empty() => Some(Command::Copy),
            Event::Paste(_) if !in_box => {
                self.status_message = NOTHING_TO_PASTE.into();
                return true;
            }
            _ => None,
        };
        match command {
            Some(command) if !(in_box && command.is_editing()) => {
                self.run(ctx, command);
                true
            }
            _ => false,
        }
    }

    /// Does what a key or a menu entry is for.
    pub(super) fn run(&mut self, ctx: &egui::Context, command: Command) {
        match command {
            Command::New => self.ask_to_leave(ctx, Leaving::New),
            Command::NewWindow => {
                if let Some(Err(error)) = self.open_window.as_ref().map(|open| open()) {
                    self.status_message = format!("Cannot open a window: {error}");
                }
            }
            Command::NewView => self.new_view(),
            Command::CloseWindow => self.close_window(ctx),
            Command::Open => self.open(ctx),
            Command::Insert => self.insert(ctx),
            Command::Save => self.save(ctx),
            Command::SaveAs => self.save_as(ctx),
            Command::SavePart(part) => self.save_part(ctx, part),
            Command::Print => self.print(ctx),
            Command::Quit => self.ask_to_leave(ctx, Leaving::Quit),
            Command::Undo => self.undo_typing_or_step(),
            Command::Redo => self.redo_point_or_step(),
            Command::Tool(tool) => self.set_tool(tool),
            Command::Path { curved } => self.set_tool(Tool::Path(PathTool {
                curved,
                closed: self.auto_close,
            })),
            Command::View(command) => self.apply(command),
            Command::Toolbox => self.window.toolbox_shown = !self.window.toolbox_shown,
            Command::SelectAll => self.select_all(),
            Command::ClearSelection => self.change_selection(Selection::default()),
            Command::Duplicate if self.select.selection().is_empty() => {
                self.apply(ViewCommand::ZoomReset);
            }
            Command::Duplicate => {
                let grid = self.window.view.resolved_grid();
                let by = grid.nudge(self.window.view.grid().locked);
                self.arrange(|doc, selection, _| arrange::duplicate(doc, selection, by));
            }
            Command::Cut => {
                if self.copy(ctx) {
                    self.arrange(|doc, selection, _| arrange::delete(doc, selection));
                }
            }
            Command::Copy => {
                self.copy(ctx);
            }
            Command::Paste => match self.copied_drawing(None) {
                Some(drawing) => self.paste(&drawing),
                None => self.status_message = NOTHING_TO_PASTE.into(),
            },
            Command::Delete if !self.draw.is_empty() => self.draw.delete_point(),
            Command::Delete => self.arrange(|doc, selection, _| arrange::delete(doc, selection)),
            Command::Edit => self.edit(),
            Command::Front => {
                self.arrange(|doc, selection, _| arrange::bring_to_front(doc, selection));
            }
            Command::Back => {
                self.arrange(|doc, selection, _| arrange::send_to_back(doc, selection));
            }
            Command::Group => self.arrange(|doc, selection, _| arrange::group(doc, selection)),
            Command::Ungroup => self.arrange(|doc, selection, _| arrange::ungroup(doc, selection)),
            Command::SnapToGrid => {
                if self.can_snap() {
                    let grid = self.window.view.resolved_grid();
                    self.arrange(|doc, selection, _| {
                        arrange::snap_to_grid(doc, selection, &grid);
                    });
                }
            }
            Command::Justify => self.justify(self.last_justify),
        }
    }

    /// Passes a key to the line of text. Returns whether it was one for typing.
    fn type_text(&mut self, event: &Event) -> bool {
        match event {
            Event::Text(text) => {
                for c in text.chars() {
                    self.text.type_char(c);
                }
            }
            // Objects have already been pasted as objects. `!Draw` has no way to paste letters.
            Event::Paste(text) => {
                for (index, letters) in text.lines().enumerate() {
                    if index > 0 {
                        let line = self.text.new_line(&self.document.fonts);
                        self.add_entered(line.map(DrawObject::Text));
                    }
                    for c in letters.chars() {
                        self.text.type_char(c);
                    }
                }
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.ctrl => match key {
                Key::Backspace | Key::Delete => self.text.delete_char(),
                Key::Enter => {
                    let line = self.text.new_line(&self.document.fonts);
                    self.add_entered(line.map(DrawObject::Text));
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Selects the object here, or picks the point, so that the menu is about it, unless
    /// something is selected.
    pub(super) fn select_for_menu(&mut self, at: Coord) {
        if let Some(points) = &mut self.points {
            let scale = HitScale::new(self.window.view.zoom().factor().value());
            points.pick_for_menu(&self.document.objects, at, scale);
            return;
        }
        if self.tool != Tool::Select || !self.select.selection().is_empty() {
            return;
        }
        let objects = &self.document.objects[..];
        let scale = HitScale::new(self.window.view.zoom().factor().value());
        let step = self.select.press(objects, at, scale);
        // Nothing may have been there.
        if let Some(step) = step.filter(|_| !self.select.selection().is_empty()) {
            self.document.history.push(step);
        }
    }

    pub(super) fn mouse(&mut self, ui: &Ui, rect: egui::Rect, response: &egui::Response) {
        let (modifiers, origin) = ui.input(|input| (input.modifiers, input.pointer.press_origin()));
        let view = self.window.view;
        let pointer = |position: Pos2| pointer_in(&view, rect, position);
        let scale = HitScale::new(view.zoom().factor().value());
        let select = PointerButton::Primary;
        let adjust = PointerButton::Secondary;
        if let Some(at) = response.hover_pos() {
            self.window.pointer = at - rect.min;
            self.draw.pointer_moved(pointer(at).snapped);
        }
        if self.drag.is_none() && response.contains_pointer() {
            self.press(ui, modifiers, scale, pointer);
        }

        if response.drag_started()
            && let Some(origin) = origin
        {
            self.window.last_press = None;
            let start = pointer(origin);
            // Setting the limits finishes editing (`0x921c`).
            if modifiers.ctrl {
                self.finish_points(true);
            }
            self.drag = if let Some(points) = &mut self.points {
                let objects = &self.document.objects;
                let started = response.drag_started_by(adjust)
                    && points.start_drag(objects, start.at, scale, modifiers.shift);
                started.then_some(Drag::Point)
            } else if response.drag_started_by(adjust) && modifiers.shift {
                Some(Drag::Box(BoxDrag::Zoom, start.at))
            } else if response.drag_started_by(select) && modifiers.ctrl {
                Some(Drag::Box(BoxDrag::OuterLimits, start.snapped))
            } else if response.drag_started_by(adjust) && modifiers.ctrl {
                Some(Drag::Box(BoxDrag::InnerLimits, start.snapped))
            } else if self.tool != Tool::Select {
                None
            } else {
                let objects = &self.document.objects[..];
                if response.drag_started_by(select) {
                    self.select
                        .start_drag(objects, start, scale, modifiers.shift);
                } else if response.drag_started_by(adjust) {
                    self.select.start_adjust_drag(objects, start.at, scale);
                }
                self.select.is_dragging().then_some(Drag::Select)
            };
            self.next_edge_scroll = ui.input(|input| input.time);
            let from = (origin - rect.min) * OS_UNITS_PER_POINT;
            let mut scrolled = view;
            self.can_edge_scroll = !scrolled.scroll_at_edge(from.x as i32, from.y as i32);
        }

        // Drags that scroll keep the pointer inside the window (`0x126e8`). In `!Draw` that is not
        // the case for moving objects (`0x88f0`): see `docs/fixes.md`.
        let scrolls = self.drag.is_some();
        let position = response.interact_pointer_pos();
        self.can_edge_scroll |= position.is_some_and(|at| !rect.contains(at));
        let drag_position = position.map(|to| if scrolls { rect.clamp(to) } else { to });
        if scrolls
            && !response.drag_stopped()
            && let Some(to) = drag_position
        {
            self.scroll_at_edge(ui, (to - rect.min) * OS_UNITS_PER_POINT);
        }
        // The window may have scrolled.
        let view = self.window.view;
        let pointer = |position: Pos2| pointer_in(&view, rect, position);
        if matches!(self.drag, Some(Drag::Select))
            && let Some(to) = drag_position
        {
            self.select.drag_to(pointer(to));
        }
        if matches!(self.drag, Some(Drag::Point))
            && let Some(to) = drag_position
            && let Some(points) = &self.points
        {
            points.drag_to(&mut self.document.objects, pointer(to).snapped);
        }
        if response.drag_stopped() {
            match (self.drag.take(), drag_position) {
                (Some(Drag::Select), _) => self.release(),
                (Some(Drag::Point), _) => self.end_point_drag(),
                (Some(Drag::Box(kind, from)), Some(to)) => {
                    self.release_box(kind, from, pointer(to));
                }
                _ => {}
            }
        }

        if modifiers.shift {
            if response.double_clicked_by(adjust) {
                self.apply(ViewCommand::ZoomOut);
            }
        } else if modifiers.ctrl
            && let Some(to) = response.interact_pointer_pos().map(pointer)
        {
            let to = to.snapped;
            if response.clicked_by(select) {
                self.apply(ViewCommand::MoveLimits(LimitCorner::BottomLeft, to));
            } else if response.clicked_by(adjust) {
                self.apply(ViewCommand::MoveLimits(LimitCorner::TopRight, to));
            }
        }
    }

    /// Handles the buttons that were just pressed.
    ///
    /// The Wimp reports clicks then, not when the button is released, so a drag can start
    /// on an object that was not selected before. The events are used because egui forgets where a
    /// button was pressed if it is released in the same frame, as with a quick tap on a touchpad.
    fn press(
        &mut self,
        ui: &Ui,
        modifiers: Modifiers,
        scale: HitScale,
        to_drawing: impl Fn(Pos2) -> Pointer,
    ) {
        let presses: Vec<Press> = ui.input(|input| {
            let press = |event: &Event| match *event {
                Event::PointerButton {
                    pos: at,
                    button: button @ (PointerButton::Primary | PointerButton::Secondary),
                    pressed: true,
                    ..
                } => Some(Press {
                    button,
                    time: input.time,
                    at,
                }),
                _ => None,
            };
            input.events.iter().filter_map(press).collect()
        });
        for press in presses {
            self.press_button(ui, press, modifiers, scale, to_drawing(press.at));
        }
    }

    fn press_button(
        &mut self,
        ui: &Ui,
        press: Press,
        modifiers: Modifiers,
        scale: HitScale,
        pointer: Pointer,
    ) {
        let (delay, distance) = ui.ctx().options(|options| {
            let input = &options.input_options;
            (input.max_double_click_delay, input.max_click_dist)
        });
        let double = self.window.last_press.take().is_some_and(|last| {
            last.button == press.button
                && press.time - last.time <= delay
                && last.at.distance(press.at) <= distance
        });
        if !double {
            self.window.last_press = Some(press);
        }

        if self.points.is_some() {
            self.press_points(press.button, double, modifiers, pointer.at, scale);
            return;
        }
        match self.tool {
            Tool::Select => {}
            Tool::Text => {
                self.press_text(press.button, double, modifiers, pointer, scale);
                return;
            }
            Tool::Path(_) | Tool::Shape(_) => {
                self.press_draw(press.button, double, modifiers, pointer, scale);
                return;
            }
        }
        let objects = &self.document.objects[..];
        let at = pointer.at;
        let step = match (press.button, double) {
            // `!Draw` does not look at Shift or Ctrl here (`0x92c4`).
            (PointerButton::Primary, true) => self.select.double_click(objects, at, scale),
            (PointerButton::Primary, false) if !modifiers.ctrl => {
                self.select.press(objects, at, scale)
            }
            (PointerButton::Secondary, false) if !modifiers.ctrl && !modifiers.shift => {
                self.select.press_adjust(objects, at, scale)
            }
            _ => None,
        };
        if let Some(step) = step {
            self.document.history.push(step);
        }
    }

    /// Handles a button pressed with the Text tool (`0x12d70`, `0x12e04`, `0x13698`).
    fn press_text(
        &mut self,
        button: PointerButton,
        double: bool,
        modifiers: Modifiers,
        pointer: Pointer,
        scale: HitScale,
    ) {
        let at = pointer.snapped;
        let line = match (button, double) {
            (PointerButton::Primary, false) if !modifiers.ctrl => {
                self.text.click(at, &self.document.fonts)
            }
            (PointerButton::Primary, true) => self.text.finish(&self.document.fonts),
            (PointerButton::Secondary, false) if !modifiers.ctrl && !modifiers.shift => {
                if self.text.is_empty() {
                    self.enter_points(pointer.at, scale);
                    return;
                }
                self.text.finish(&self.document.fonts)
            }
            _ => None,
        };
        self.add_entered(line.map(DrawObject::Text));
    }

    /// Handles a button pressed with a path or shape tool (`0x128cc`, `0x12f7c`, `0x13698`).
    ///
    /// ADJUST edits the path that it completes, or the one at the pointer if nothing is started.
    fn press_draw(
        &mut self,
        button: PointerButton,
        double: bool,
        modifiers: Modifiers,
        pointer: Pointer,
        scale: HitScale,
    ) {
        let at = pointer.snapped;
        let path = match (button, double) {
            (PointerButton::Primary, false) if !modifiers.ctrl => {
                self.draw.click(at, &self.style.path)
            }
            (PointerButton::Primary, true) => self.draw.finish(),
            (PointerButton::Secondary, false) if !modifiers.ctrl && !modifiers.shift => {
                if self.draw.is_empty() {
                    self.enter_points(pointer.at, scale);
                } else if let Some(path) = self.draw.finish() {
                    self.add_path(Some(path));
                    self.points = PointTool::open_last(self.objects());
                }
                return;
            }
            _ => None,
        };
        self.add_path(path);
    }

    /// Handles a button pressed while points are edited (`0x10e98`, `0x10ef8`, `0x10f9c`).
    fn press_points(
        &mut self,
        button: PointerButton,
        double: bool,
        modifiers: Modifiers,
        at: Coord,
        scale: HitScale,
    ) {
        let Some(points) = &mut self.points else {
            return;
        };
        let goes_on = match button {
            PointerButton::Primary => modifiers.ctrl,
            // Shift with a double-click zooms out.
            PointerButton::Secondary
                if !double && !modifiers.ctrl || double && !modifiers.shift =>
            {
                points.press_adjust(&mut self.document.objects, at, scale, double)
            }
            _ => true,
        };
        if !goes_on {
            self.finish_points(true);
        }
    }

    pub(super) fn end_point_drag(&mut self) {
        if let Some(points) = &mut self.points
            && points.is_dragging()
        {
            points.end_drag(&self.document.objects);
            self.drag = None;
            self.redraw();
        }
    }

    /// Ends a drag of the Select tool.
    fn release(&mut self) {
        let objects = &mut self.document.objects[..];
        match self.select.release(objects, &self.document.fonts) {
            Ok(Some(step)) => {
                if matches!(step, Step::Move(..) | Step::Change(_)) {
                    self.redraw();
                }
                self.document.history.push(step);
            }
            Ok(None) => {}
            Err(error) => self.status_message = error.to_string(),
        }
    }

    /// Ends a drag that zooms, or that sets the limits, which follow the grid.
    fn release_box(&mut self, kind: BoxDrag, from: Coord, to: Pointer) {
        let area = |to: Coord| DrawBBox {
            x0: from.0,
            y0: from.1,
            x1: to.0,
            y1: to.1,
        };
        self.apply(match kind {
            BoxDrag::Zoom => ViewCommand::ZoomToBox(area(to.at)),
            BoxDrag::OuterLimits => ViewCommand::SetOuterLimits(area(to.snapped)),
            BoxDrag::InnerLimits => ViewCommand::SetInnerLimits(area(to.snapped)),
        });
    }

    /// Scrolls during a drag, if the pointer is near the edge. It is at `offset` from the top
    /// left of the window, in OS units.
    ///
    /// A drag that starts there does not scroll until the pointer has been somewhere else. In
    /// `!Draw` it scrolls at once: see `docs/fixes.md`.
    fn scroll_at_edge(&mut self, ui: &Ui, offset: Vec2) {
        let now = ui.input(|input| input.time);
        let mut moved = self.window.view;
        if !moved.scroll_at_edge(offset.x as i32, offset.y as i32) {
            self.can_edge_scroll = true;
            return;
        }
        if !self.can_edge_scroll {
            return;
        }
        if now >= self.next_edge_scroll {
            self.window.view = moved;
            self.next_edge_scroll = (self.next_edge_scroll + EDGE_SCROLL_INTERVAL).max(now);
        }
        // Scrolling goes on while the pointer is still, which causes no events.
        let wait = (self.next_edge_scroll - now).max(0.0);
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(wait));
    }
}

/// Where the pointer is in the drawing, if the window is at `rect` on the screen.
pub(super) fn pointer_in(view: &View, rect: egui::Rect, position: Pos2) -> Pointer {
    let offset = (position - rect.min) * OS_UNITS_PER_POINT;
    let at = view.to_drawing(f64::from(offset.x), f64::from(offset.y));
    Pointer {
        at,
        snapped: view.snap(at),
    }
}

/// What an event does to the point that is picked.
fn point_entry(event: &Event) -> Option<MenuEntry> {
    match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => shortcuts::point_entry(*modifiers, *key),
        Event::Copy => shortcuts::point_entry(Modifiers::CTRL, Key::C),
        _ => None,
    }
}
