//! The menus, the toolbox and the style panel.

use super::*;
use egui::containers::menu::menu_style;
use egui::{Align, Layout, Popup, PopupCloseBehavior, PopupKind};

impl PlingDrawApp {
    pub(super) fn toolbox(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        let can_move = self.draw.can_end_subpath();
        let panel = egui::Panel::left(panel_id(ctx, "toolbox"))
            .resizable(false)
            .exact_size(toolbox::WIDTH)
            .frame(egui::Frame::side_top_panel(&ctx.global_style()).inner_margin(toolbox::MARGIN))
            .show(ui, |ui| {
                let icons = Icons::for_scale(&mut self.icons, ctx);
                // `!Draw` shows none as pressed while points are edited (`0x1cd70`).
                let tool = self.points.is_none().then_some(self.tool);
                toolbox(ui, icons, tool, can_move)
            });
        match panel.inner {
            Some(Choice::Tool(tool)) => self.set_tool(tool),
            Some(Choice::Move) => self.draw.end_subpath(),
            None => {}
        }
    }

    pub(super) fn file_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        item(ui, true, "New", Command::New, &mut chosen);
        let can_open = self.open_window.is_some();
        item(ui, can_open, "New window", Command::NewWindow, &mut chosen);
        for (text, command) in [("Open", Command::Open), ("Insert file", Command::Insert)] {
            item(ui, true, text, command, &mut chosen);
        }
        ui.separator();
        item(ui, true, "Save", Command::Save, &mut chosen);
        item(ui, true, "Save as", Command::SaveAs, &mut chosen);
        for part in SavedPart::ALL {
            let enabled = part.is_in(self.objects(), self.select.selection());
            item(
                ui,
                enabled,
                part.name(),
                Command::SavePart(part),
                &mut chosen,
            );
        }
        ui.separator();
        for format in Format::ALL {
            if ui.button(format!("Export {}", format.name())).clicked() {
                self.export(ui.ctx(), format);
                ui.close();
            }
        }
        ui.separator();
        item(ui, true, "Print", Command::Print, &mut chosen);
        ui.separator();
        item(ui, true, "Quit", Command::Quit, &mut chosen);
        self.run_chosen(ui, chosen);
    }

    pub(super) fn edit_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        let (can_undo, can_redo) = match &self.points {
            Some(points) => (points.can_undo(), points.can_redo()),
            None => (self.can_undo() || self.is_entering(), self.can_redo()),
        };
        item(ui, can_undo, "Undo", Command::Undo, &mut chosen);
        item(ui, can_redo, "Redo", Command::Redo, &mut chosen);
        ui.separator();
        self.clipboard_items(ui, &mut chosen);
        ui.separator();
        let any = !self.select.selection().is_empty();
        let can_select = self.objects().iter().any(|o| selectable_bbox(o).is_some());
        let all = Command::SelectAll;
        item(ui, can_select, "Select all", all, &mut chosen);
        let none = Command::ClearSelection;
        item(ui, any, "Clear selection", none, &mut chosen);
        self.run_chosen(ui, chosen);
    }

    fn clipboard_items(&self, ui: &mut Ui, chosen: &mut Option<Command>) {
        let any = !self.select.selection().is_empty();
        for (enabled, text, command) in [
            (any, "Cut", Command::Cut),
            (any, "Copy", Command::Copy),
            // Asking other programs for each frame would take too long.
            (
                self.clipboard.is_some() || self.desktop_clipboard.is_some(),
                "Paste",
                Command::Paste,
            ),
            (any, "Duplicate", Command::Duplicate),
            (any, "Delete", Command::Delete),
        ] {
            item(ui, enabled, text, command, chosen);
        }
    }

    pub(super) fn view_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        let factor = self.window.view.zoom().factor();
        ui.menu_button(zoom_title(factor), |ui| chosen = zoom_menu(ui, factor));
        if ui.button("Zoom to box").clicked() {
            self.window.next_box = Some(BoxDrag::Zoom);
            ui.close();
        }
        let lock = ViewCommand::ToggleZoomLock;
        let locked = self.window.view.zoom().locked;
        if ticked_item(ui, locked, "Zoom lock", Command::View(lock)) {
            chosen = Some(lock);
        }
        ui.separator();
        let grid = self.window.view.grid();
        ui.menu_button("Grid", |ui| chosen = chosen.or(grid_menu(ui, grid)));
        let Window { view, next_box, .. } = &mut self.window;
        ui.menu_button("Paper", |ui| {
            chosen = chosen.or(paper_menu(ui, view, next_box));
        });
        ui.separator();
        if ticked_item(ui, self.window.toolbox_shown, "Toolbox", Command::Toolbox) {
            self.window.toolbox_shown = !self.window.toolbox_shown;
        }
        let shown = &mut self.window.style_panel_shown;
        if ui.selectable_label(*shown, "Style panel").clicked() {
            *shown = !*shown;
            ui.close();
        }
        if let Some(command) = chosen {
            self.apply(command);
        }
        ui.separator();
        let mut chosen = None;
        item(ui, true, "New view", Command::NewView, &mut chosen);
        let close = Command::CloseWindow;
        item(ui, self.view_count() > 1, "Close view", close, &mut chosen);
        self.run_chosen(ui, chosen);
    }

    /// `!Draw`'s Enter menu, and Select.
    pub(super) fn tools_menu(&mut self, ui: &mut Ui) {
        let in_use = self.points.is_none().then_some(self.tool);
        let path = |curved: bool| matches!(in_use, Some(Tool::Path(p)) if p.curved == curved);
        let is = |tool: Tool| in_use == Some(tool);
        let ellipse = Tool::Shape(ShapeTool::Ellipse);
        let rectangle = Tool::Shape(ShapeTool::Rectangle);
        let mut chosen = None;
        for (ticked, text, command) in [
            (is(Tool::Select), "Select", Command::Tool(Tool::Select)),
            (path(false), "Line", Command::Path { curved: false }),
            (path(true), "Curve", Command::Path { curved: true }),
            (is(ellipse), "Ellipse", Command::Tool(ellipse)),
            (is(rectangle), "Rectangle", Command::Tool(rectangle)),
            (is(Tool::Text), "Text", Command::Tool(Tool::Text)),
        ] {
            if ticked_item(ui, ticked, text, command) {
                chosen = Some(command);
            }
        }
        self.run_chosen(ui, chosen);
        ui.separator();
        let entering = self.is_entering();
        let can_move = self.draw.can_end_subpath();
        if ui
            .add_enabled(can_move, egui::Button::new("Move"))
            .clicked()
        {
            self.draw.end_subpath();
            ui.close();
        }
        let button = with_key(ui, false, "Complete", Some("Return".into()));
        if ui.add_enabled(entering, button).clicked() {
            self.complete_entry();
            ui.close();
        }
        if ui.selectable_label(self.auto_close, "Auto-close").clicked() {
            self.toggle_auto_close();
            ui.close();
        }
        let button = with_key(ui, false, "Abandon", Some("Esc".into()));
        if ui.add_enabled(entering, button).clicked() {
            self.cancel();
            ui.close();
        }
    }

    fn arrange_items(&self, ui: &mut Ui, chosen: &mut Option<Command>) {
        let (objects, selection) = (self.objects(), self.select.selection());
        let any = !selection.is_empty();
        let several = selection.objects().len() > 1;
        let has_group = has_group(objects, selection);
        item(ui, any, "Bring to front", Command::Front, chosen);
        item(ui, any, "Send to back", Command::Back, chosen);
        ui.separator();
        item(ui, several, "Group", Command::Group, chosen);
        item(ui, has_group, "Ungroup", Command::Ungroup, chosen);
    }

    fn run_chosen(&mut self, ui: &mut Ui, chosen: Option<Command>) {
        if let Some(command) = chosen {
            self.run(ui.ctx(), command);
            ui.close();
        }
    }

    /// The part of `!Draw`'s Select menu that is about how objects are arranged. `0x18fa4`
    /// decides what can be chosen.
    pub(super) fn object_menu(&mut self, ui: &mut Ui) {
        if self.points.is_some() {
            self.point_items(ui);
            return;
        }
        let mut chosen = None;
        self.edit_item(ui, &mut chosen);
        ui.separator();
        self.arrange_items(ui, &mut chosen);
        ui.separator();
        let (objects, selection) = (self.objects(), self.select.selection());
        let any = !selection.is_empty();
        let has_group = has_group(objects, selection);
        let can_blend = can_blend(objects, selection);
        let can_convert = can_convert(objects, selection);
        let can_snap = any && self.can_snap();
        let snap = Command::SnapToGrid;
        item(ui, can_snap, "Snap to grid", snap, &mut chosen);
        self.run_chosen(ui, chosen);

        ui.add_enabled_ui(has_group, |ui| {
            ui.menu_button(label("Justify", Command::Justify), |ui| {
                for (text, to) in [
                    ("Left", Justify::Left),
                    ("Centre", Justify::Centre),
                    ("Right", Justify::Right),
                    ("Top", Justify::Top),
                    ("Middle", Justify::Middle),
                    ("Bottom", Justify::Bottom),
                ] {
                    if ui.selectable_label(self.last_justify == to, text).clicked() {
                        self.justify(to);
                        ui.close();
                    }
                }
            });
        });
        ui.add_enabled_ui(any, |ui| {
            ui.menu_button("Transform", |ui| self.transform_menu(ui));
        });
        for (text, kind) in [("Interpolate", Blend::Interpolate), ("Grade", Blend::Grade)] {
            ui.add_enabled_ui(can_blend, |ui| {
                ui.menu_button(text, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Gradations");
                        let range = 2..=MAX_GRADATIONS;
                        ui.add(egui::DragValue::new(&mut self.gradations).range(range));
                    });
                    if ui.button("OK").clicked() {
                        let count = self.gradations;
                        self.arrange(|doc, selection, _| blend(doc, selection, kind, count));
                        ui.close();
                    }
                });
            });
        }
        let convert = egui::Button::new("Convert to path");
        if ui.add_enabled(can_convert, convert).clicked() {
            self.arrange(|doc, selection, fonts| convert_to_path(doc, selection, fonts));
            ui.close();
        }
    }

    /// `!Draw`'s Transform menu. As there, Return in a box or a click on the name uses the number.
    fn transform_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        egui::Grid::new("transform").num_columns(2).show(ui, |ui| {
            for ((name, entry, unit, _), text) in TRANSFORMS.iter().zip(&mut self.transforms) {
                let kind = entry(1.0);
                let objects = &self.document.objects[..];
                let enabled = kind.is_available(objects, self.select.selection());
                let button = egui::Button::new(*name);
                let mut accept = ui.add_enabled(enabled, button).clicked();
                ui.horizontal(|ui| {
                    let number = egui::TextEdit::singleline(text)
                        .char_limit(TRANSFORM_LEN)
                        .desired_width(TRANSFORM_BOX_WIDTH);
                    let response = ui.add_enabled(enabled, number);
                    text.retain(|c| kind.accepts(c));
                    let enter = ui.input(|input| input.key_pressed(Key::Enter));
                    accept |= response.lost_focus() && enter;
                    ui.label(*unit);
                });
                ui.end_row();
                if accept {
                    chosen = Some(TransformEntry::typed(*entry, text));
                }
            }
        });
        let Some(entry) = chosen else {
            return;
        };
        match entry {
            Some(entry) => self.transform(entry),
            None => self.status_message = "Type a number in the box".to_owned(),
        }
        ui.close();
    }

    pub(super) fn style_menu(&mut self, ui: &mut Ui) {
        let shown = self.shown_style();
        let chosen = style_menu(ui, &shown, &self.document.fonts, &mut self.mixed_colour);
        self.choose_style(chosen);
    }

    /// Shows the style of the selection, or that of new objects, beside the drawing.
    pub(super) fn style_panel(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        let shown = self.shown_style();
        let selection = self.select.selection();
        let has_column = |&index: &usize| selection.column_of(index).is_some();
        let title = match (self.tool, selection.objects().len()) {
            _ if self.points.is_some() => "Editing points".to_owned(),
            (Tool::Select, 0) => "Nothing selected".to_owned(),
            (Tool::Select, 1) if selection.objects().iter().any(has_column) => {
                "1 column of text selected".to_owned()
            }
            (Tool::Select, 1) => "1 object selected".to_owned(),
            (Tool::Select, count) => format!("{count} objects selected"),
            _ => "New objects".to_owned(),
        };
        let panel = egui::Panel::right(panel_id(ctx, "style_panel"))
            .resizable(false)
            .exact_size(STYLE_PANEL_WIDTH)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(title);
                ui.separator();
                let area = ScrollArea::vertical().auto_shrink(false);
                let (fonts, mixed) = (&self.document.fonts, &mut self.mixed_in_panel);
                area.show(ui, |ui| style_panel(ui, &shown, fonts, mixed))
                    .inner
            });
        self.choose_style(panel.inner);
    }

    fn shown_style(&self) -> ShownStyle {
        if self.tool == Tool::Select {
            ShownStyle::of_selection(self.objects(), self.select.selection())
        } else {
            ShownStyle::of_new_objects(&self.style)
        }
    }

    fn choose_style(&mut self, chosen: Option<StyleChoice>) {
        match chosen {
            Some(StyleChoice::Changes(changes)) => self.change_style(&changes),
            Some(StyleChoice::Font(name)) => self.change_font(name.as_deref()),
            None => {}
        }
    }

    /// Shows a menu at the pointer when the right button is pressed, or finishes what is being
    /// entered. In RISC OS the middle button is MENU and the right one ADJUST: see `docs/fixes.md`.
    pub(super) fn show_context_menu(
        &mut self,
        ui: &Ui,
        rect: egui::Rect,
        response: &egui::Response,
    ) {
        let pressed = ui.input(|input| {
            let pointer = &input.pointer;
            let at = pointer.interact_pos().filter(|_| pointer.any_pressed());
            at.map(|at| (at, pointer.button_pressed(PointerButton::Secondary)))
        });
        // A menu is above the drawing, and so are its submenus.
        if let Some((at, right)) = pressed
            && ui.ctx().layer_id_at(at) == Some(response.layer_id)
        {
            self.window.context_menu = None;
            if right && response.contains_pointer() && self.drag.is_none() {
                self.window.last_press = None;
                if self.window.next_box.take().is_some() {
                    // It only cancels the box.
                } else if self.is_entering() {
                    self.complete_entry();
                } else {
                    let in_drawing = pointer_in(&self.window.view, rect, at).at;
                    self.select_for_menu(in_drawing);
                    self.window.context_menu = Some((at, in_drawing));
                }
            }
        }
        let Some((at, in_drawing)) = self.window.context_menu else {
            return;
        };
        let mut open = true;
        let id = response.id.with("menu");
        let menu = Popup::new(id, ui.ctx().clone(), at, response.layer_id)
            .kind(PopupKind::Menu)
            .layout(Layout::top_down_justified(Align::Min))
            .style(menu_style)
            // Letting go of the button that opened it would count as a click outside.
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .open_bool(&mut open);
        menu.show(|ui| {
            if self.points.is_some() {
                self.point_items(ui);
                return;
            }
            let mut chosen = None;
            if self.tool == Tool::Select {
                self.edit_item(ui, &mut chosen);
            } else {
                self.edit_here_item(ui, in_drawing);
            }
            ui.separator();
            self.clipboard_items(ui, &mut chosen);
            ui.separator();
            self.arrange_items(ui, &mut chosen);
            self.run_chosen(ui, chosen);
        });
        if !open {
            self.window.context_menu = None;
        }
    }

    fn edit_item(&self, ui: &mut Ui, chosen: &mut Option<Command>) {
        let (objects, selection) = (self.objects(), self.select.selection());
        let is_text = editable_text(objects, selection).is_some();
        let can_edit = is_text || selected_path(objects, selection).is_some();
        let text = if is_text { "Edit text" } else { "Edit points" };
        item(ui, can_edit, text, Command::Edit, chosen);
    }

    /// Edits the path under the menu while a drawing tool is in use, when nothing is selected.
    fn edit_here_item(&mut self, ui: &mut Ui, at: Coord) {
        let scale = HitScale::new(self.window.view.zoom().factor().value());
        let can_edit = PointTool::can_enter(self.objects(), at, scale);
        let button = egui::Button::new("Edit points");
        if ui.add_enabled(can_edit, button).clicked() {
            self.enter_points(at, scale);
            ui.close();
        }
    }

    /// `!Draw`'s path edit menu (`0x18b24`).
    fn point_items(&mut self, ui: &mut Ui) {
        let Some(points) = &self.points else {
            return;
        };
        let mut chosen = None;
        for (text, entry) in [
            ("Change to curve", MenuEntry::ChangeToCurve),
            ("Change to line", MenuEntry::ChangeToLine),
            ("Change to move", MenuEntry::ChangeToMove),
            ("Add point", MenuEntry::AddPoint),
            ("Delete segment", MenuEntry::DeleteSegment),
            ("Flatten join", MenuEntry::FlattenJoin),
            ("Open path", MenuEntry::OpenPath),
            ("Close path", MenuEntry::ClosePath),
            ("Enter coordinate", MenuEntry::EnterCoordinate),
            ("Snap to grid", MenuEntry::SnapToGrid),
        ] {
            let enabled = points.can_choose(self.objects(), entry, self.can_snap());
            let button = with_key(ui, false, text, shortcuts::point_key_name(entry));
            if ui.add_enabled(enabled, button).clicked() {
                chosen = Some(entry);
            }
        }
        if let Some(entry) = chosen {
            self.choose_point_entry(entry);
            ui.close();
        }
    }
}

/// A menu entry with the key for its command on the right.
pub(super) fn entry<'a>(
    ui: &Ui,
    ticked: bool,
    text: &'a str,
    command: Command,
) -> egui::Button<'a> {
    with_key(ui, ticked, text, shortcuts::key_name(command))
}

fn with_key<'a>(ui: &Ui, ticked: bool, text: &'a str, key: Option<String>) -> egui::Button<'a> {
    let button = egui::Button::new(text).selected(ticked);
    let Some(key) = key else {
        return button;
    };
    // `egui` would use a colour that can hardly be read, above all on a ticked entry.
    let visuals = ui.visuals();
    let colour = if ticked {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    button.shortcut_text(egui::RichText::new(key).color(colour))
}

/// Adds a menu entry. Sets `chosen` if it is clicked.
fn item(ui: &mut Ui, enabled: bool, text: &str, command: Command, chosen: &mut Option<Command>) {
    if ui
        .add_enabled(enabled, entry(ui, false, text, command))
        .clicked()
    {
        *chosen = Some(command);
    }
}

/// The same for something that can be in use. Returns whether it was clicked.
fn ticked_item(ui: &mut Ui, ticked: bool, text: &str, command: Command) -> bool {
    let clicked = ui.add(entry(ui, ticked, text, command)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn has_group(objects: &[DrawObject], selection: &Selection) -> bool {
    let mut selected = selection.objects().iter().filter_map(|&i| objects.get(i));
    selected.any(|object| matches!(object, DrawObject::Group(_)))
}

pub(super) fn zoom_title(factor: ZoomFactor) -> String {
    format!("Zoom {}:{}", factor.multiplier(), factor.divider())
}

/// `!Draw`'s Paper limits menu.
fn paper_menu(ui: &mut Ui, view: &View, next_box: &mut Option<BoxDrag>) -> Option<ViewCommand> {
    let mut chosen = None;
    let mut entry = |ui: &mut Ui, ticked: bool, text: &str, command: ViewCommand| {
        if ui.selectable_label(ticked, text).clicked() {
            chosen = Some(command);
            ui.close();
        }
    };
    let paper = view.paper();
    entry(
        ui,
        paper.is_shown(),
        "Show limits",
        ViewCommand::ToggleLimitsShown,
    );
    let reset = ViewCommand::ResetLimits;
    entry(ui, paper.has_printer_limits(), "Reset limits", reset);
    for (text, kind) in [
        ("Set paper edges", BoxDrag::OuterLimits),
        ("Set area inside margins", BoxDrag::InnerLimits),
    ] {
        if ui.button(text).clicked() {
            *next_box = Some(kind);
            ui.close();
        }
    }
    ui.separator();
    for (text, landscape) in [("Portrait", false), ("Landscape", true)] {
        let ticked = paper.is_landscape() == landscape;
        entry(ui, ticked, text, ViewCommand::SetLandscape(landscape));
    }
    ui.separator();
    for size in PaperSize::ALL {
        let ticked = paper.size() == Some(size);
        let text = format!("{size:?}");
        entry(ui, ticked, &text, ViewCommand::SetPaperSize(size));
    }
    chosen
}

/// `!Draw`'s Grid menu.
fn grid_menu(ui: &mut Ui, grid: &DrawingGrid) -> Option<ViewCommand> {
    let mut chosen = None;
    for (ticked, text, command) in [
        (grid.shown, "Show", ViewCommand::ToggleGridShown),
        (grid.locked, "Lock", ViewCommand::ToggleGridLock),
    ] {
        if ticked_item(ui, ticked, text, Command::View(command)) {
            chosen = Some(command);
        }
    }
    let mut entry = |ui: &mut Ui, ticked: bool, text: &str, command: ViewCommand| {
        if ui.selectable_label(ticked, text).clicked() {
            chosen = Some(command);
            ui.close();
        }
    };
    let auto = ViewCommand::ToggleGridAutoAdjust;
    entry(ui, grid.auto_adjust, "Auto adjust", auto);
    ui.separator();
    ui.menu_button("Colour", |ui| {
        let now = DESKTOP_COLOURS.get(usize::from(grid.colour));
        if let Some(index) = palette(ui, |rgb| Some(&rgb) == now) {
            chosen = Some(ViewCommand::SetGridColour(index as u8));
            ui.close();
        }
    });
    ui.separator();
    let settings = grid.settings();
    for (text, unit, axes) in [
        ("Inch", GridUnit::Inch, GridAxes::Both),
        ("cm", GridUnit::Centimetre, GridAxes::Both),
        ("Inch (y only)", GridUnit::Inch, GridAxes::YOnly),
        ("cm (y only)", GridUnit::Centimetre, GridAxes::YOnly),
    ] {
        let size = match axes {
            GridAxes::Both => settings.x,
            GridAxes::YOnly => settings.y,
        };
        ui.menu_button(text, |ui| {
            if let Some(command) = grid_size_menu(ui, unit, axes, size) {
                chosen = Some(command);
            }
        });
    }
    ui.separator();
    for (text, kind) in [
        ("Rectangular", GridKind::Rectangular),
        ("Isometric", GridKind::Isometric),
    ] {
        if ui.selectable_label(grid.kind == kind, text).clicked() {
            chosen = Some(ViewCommand::SetGridKind(kind));
            ui.close();
        }
    }
    chosen
}

/// The menu for one unit: the ready-made grids, and boxes for other sizes.
fn grid_size_menu(
    ui: &mut Ui,
    unit: GridUnit,
    axes: GridAxes,
    size: GridAxis,
) -> Option<ViewCommand> {
    let mut chosen = None;
    let in_use = size.unit == unit;
    if ui.selectable_label(in_use, "Use this unit").clicked() {
        chosen = Some(ViewCommand::SetGridUnit(unit, axes));
    }
    ui.separator();
    for preset in (0..).map_while(|index| GridAxis::preset(unit, index)) {
        let text = format!("{} × {}", preset.spacing, preset.divisions);
        if ui.selectable_label(size == preset, text).clicked() {
            chosen = Some(ViewCommand::SetGridSize(preset, axes));
        }
    }
    ui.separator();
    let (mut spacing, mut divisions) = if in_use {
        (size.spacing, size.divisions)
    } else {
        (1.0, 1)
    };
    let mut changed = false;
    for (text, value) in [
        (
            "Spacing",
            egui::DragValue::new(&mut spacing)
                .speed(0.05)
                .max_decimals(3),
        ),
        (
            "Subdivision",
            egui::DragValue::new(&mut divisions).speed(0.1),
        ),
    ] {
        ui.horizontal(|ui| {
            ui.label(text);
            // Otherwise half a number would be used while typing.
            changed |= ui.add(value.update_while_editing(false)).changed();
        });
    }
    if changed {
        let screen = ui
            .input(|input| input.viewport().monitor_size)
            .unwrap_or_else(|| ui.ctx().content_rect().size());
        let units =
            |points: f32| (f64::from(points * OS_UNITS_PER_POINT) * DRAW_UNITS_PER_OS_UNIT) as i32;
        let screen = GridScreen {
            pixel_height: units(1.0),
            height: units(screen.y),
        };
        let size = GridAxis::typed(unit, spacing, divisions.clamp(0, 99), screen);
        return Some(ViewCommand::SetGridSize(size, axes));
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// `!Draw`'s Zoom dialog, and the keys that change the zoom.
fn zoom_menu(ui: &mut Ui, factor: ZoomFactor) -> Option<ViewCommand> {
    let (mut multiplier, mut divider) = (factor.multiplier(), factor.divider());
    let mut chosen = None;
    ui.horizontal(|ui| {
        let multiplier_box = egui::DragValue::new(&mut multiplier)
            .range(1..=ZOOM_MAX)
            .speed(0.05);
        let mut changed = ui.add(multiplier_box).changed();
        ui.label(":");
        let divider_box = egui::DragValue::new(&mut divider)
            .range(1..=ZOOM_MAX)
            .speed(0.05);
        changed |= ui.add(divider_box).changed();
        if changed {
            chosen = Some(ViewCommand::SetZoom(ZoomFactor::new(multiplier, divider)));
        }
    });
    ui.separator();
    for (text, command) in [
        ("Zoom in", ViewCommand::ZoomIn),
        ("Zoom out", ViewCommand::ZoomOut),
        ("1:1", ViewCommand::ZoomReset),
        ("Previous zoom", ViewCommand::ZoomPrevious),
    ] {
        if ui
            .add(entry(ui, false, text, Command::View(command)))
            .clicked()
        {
            chosen = Some(command);
        }
    }
    chosen
}
