//! Native Xubuntu desktop shell (`eframe` + `egui`) displaying `tiny-skia` rendered DrawFiles.

mod canvas;
mod document;
mod files;
mod input;
mod menus;
mod prompts;

use crate::arrange::{self, Justify};
use crate::blend::{Blend, MAX_GRADATIONS, blend, can_blend};
use crate::clipboard::{self, is_pasted, renumber_fonts};
use crate::desktop_clipboard::{Copied, DesktopClipboard};
use crate::draw_tool::DrawTool;
use crate::drawdefs::{UNITS_PER_INCH, ZOOM_MAX};
use crate::drawfile::{DRAW_UNITS_PER_OS_UNIT, DrawBBox, DrawDocument, DrawObject, PathObject};
use crate::export::{ExportError, Format, page_pdf};
use crate::file_chooser::{
    Chosen, Parent, Request, ask_what_to_insert, ask_what_to_open, ask_where_to_save,
};
use crate::fonts::DrawingFonts;
use crate::grid::{DrawingGrid, GridAxes, GridAxis, GridKind, GridScreen, GridUnit};
use crate::history::{History, Step, Tool};
use crate::import::{self, Contents, ImportError};
use crate::object_type::TEXT_AREA;
use crate::paper::{PaperSize, Printer};
use crate::path_edit::PointKind;
use crate::path_entry::{Coord, PathTool};
use crate::path_menu::{MenuEntry, entered_units};
use crate::platform;
use crate::point_tool::{PointTool, selected_path};
use crate::print::{Job, PrintError};
use crate::recovery::{self, Recovery};
use crate::render::{render_grid, render_in_bands, render_objects, render_paper_limits};
use crate::save::{self, Stamp};
use crate::save_part::{SavedPart, selected_drawing};
use crate::select_tool::{Pointer, SelectTool};
use crate::selection::{HANDLE_SIZE, HitScale, Part, Selection, can_rotate, selectable_bbox};
use crate::shape_entry::ShapeTool;
use crate::shortcuts::{self, Command, label};
use crate::sprite::DESKTOP_COLOURS;
use crate::style::{CurrentStyle, ShownStyle, StyleChange, change_selection};
use crate::style_menu::{MixedColour, StyleChoice, menu_config, palette, style_menu, style_panel};
use crate::text_area::font_names;
use crate::text_entry::{
    MAX_EDITED_LEN, TextEntry, edit_text, editable_text, is_storable, text_of,
};
use crate::to_path::{can_convert, convert_to_path};
use crate::toolbox::{self, Choice, Icons, toolbox};
use crate::transform::{TransformEntry, transform, union};
use crate::view::{NewDrawing, View, ViewCommand};
use crate::zoom::ZoomFactor;
use document::Document;
use egui::scroll_area::ScrollBarVisibility;
use egui::style::ScrollStyle;
use egui::{
    Color32, ColorImage, CursorIcon, Event, Key, Modal, Modifiers, Painter, PointerButton, Pos2,
    ScrollArea, Sense, Shape, TextureHandle, TextureOptions, Ui, Vec2, ViewportBuilder,
    ViewportCommand, ViewportId, pos2, vec2,
};
use files::add_area_fonts;
use input::pointer_in;
use kurbo::{Affine, BezPath, PathEl, Shape as _};
use menus::zoom_title;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;
use tiny_skia::Pixmap;

/// A RISC OS pixel is 2 OS units, and is shown as one `egui` point.
const OS_UNITS_PER_POINT: f32 = 2.0;
/// Seconds between steps of the scrolling during a drag. `!Draw` has no fixed rate: it takes
/// a step each time the Wimp has nothing else to do, so its speed depends on the computer.
const EDGE_SCROLL_INTERVAL: f64 = 0.04;
/// The name suggested for a new drawing, which is `DrawFile` in `!Draw`.
const DEFAULT_NAME: &str = "DrawFile.aff";
const APP_NAME: &str = "plingdraw";
/// Size of the window of a new view, in points. The first window is larger.
const NEW_VIEW_SIZE: [f32; 2] = [800.0, 600.0];
const NOTHING_TO_PASTE: &str = "There are no objects on the clipboard";
/// Seconds to wait for the position of the pointer after files are dropped on the window.
const DROP_WAIT: f64 = 0.5;
/// Width of the scroll bars, in points.
const SCROLL_BAR_WIDTH: f32 = 12.0;
const STYLE_PANEL_WIDTH: f32 = 200.0;
const TEXT_WINDOW_WIDTH: f32 = 400.0;
const OUTSIDE_SHEET: Color32 = Color32::from_gray(160);
/// The boxes and paths that follow the pointer. `!Draw` has only a line, in `0xbb` grey, which is
/// hard to see on white: see `docs/fixes.md`.
const SKELETON: Color32 = Color32::from_gray(0x60);
/// Drawn under the line and on both sides of it, so that it can also be seen on dark objects.
const SKELETON_EDGE: Color32 = Color32::WHITE;

/// Colours of the ends and the control points of a path being edited, from the `endpointcol` and
/// `beziercol` icons in `!Draw`'s `paper` template.
const END_POINT: Color32 = Color32::from_rgb(0, 0xbb, 0xff);
const CONTROL_POINT: Color32 = Color32::from_rgb(0xff, 0xbb, 0);

/// Colour of the `bboxcol` and `highlightco` icons in the same template.
const SELECTION: Color32 = Color32::from_rgb(0xdd, 0, 0);

/// The Wimp's caret is red, which is desktop colour 11.
const CARET: usize = 11;
/// How far the ends of the caret stick out on each side, in points.
const CARET_ENDS: f32 = 2.0;

/// How far a curve being entered can be from its lines, in points.
const FLATNESS: f64 = 0.2;

/// The boxes of the Transform menu take this many characters (`0x1a680`).
const TRANSFORM_LEN: usize = 5;
const TRANSFORM_BOX_WIDTH: f32 = 50.0;
type MakeEntry = fn(f64) -> TransformEntry;
/// The Transform menu: the name of each entry, what it does, its unit, and what its box starts with.
const TRANSFORMS: [(&str, MakeEntry, &str, &str); 5] = [
    ("Rotate", TransformEntry::Rotate, "°", "0.0"),
    ("X scale", TransformEntry::ScaleX, "×", "1.0"),
    ("Y scale", TransformEntry::ScaleY, "×", "1.0"),
    ("Line scale", TransformEntry::ScaleLines, "×", "1.0"),
    ("Magnify", TransformEntry::Magnify, "×", "1.0"),
];

/// How much `egui` zooms for one notch of the wheel with Ctrl, as a natural logarithm: 40 points at
/// 200 for each factor of e.
const WHEEL_NOTCH: f32 = 0.2;

/// What a drag with the mouse will do.
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Whatever the Select tool started.
    Select,
    /// A point of the path being edited.
    Point,
    /// The box from here to the pointer.
    Box(BoxDrag, Coord),
    /// Scrolling with the middle button, from this place on the screen and position of the window.
    Pan(Pos2, (i32, i32)),
}

/// A press of the left button, which may become a double-click.
#[derive(Debug, Clone, Copy)]
struct Press {
    time: f64,
    at: Pos2,
}

/// What a box is pulled out for. `!Draw` has Shift or Ctrl with a drag for these: see `docs/fixes.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoxDrag {
    Zoom,
    OuterLimits,
    InnerLimits,
}

/// Something that loses the drawing, so it must wait if there are changes that are not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Leaving {
    New,
    Open(PathBuf),
    Quit,
}

/// What to do with a file that the user is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loading {
    Open,
    Insert,
}

/// Files dropped on the window, until it is known where.
#[derive(Debug)]
struct Dropped {
    files: Vec<PathBuf>,
    time: f64,
}

/// Asks for a file, starting from this file name or path. It can take as long as it needs,
/// because it has a thread to itself.
type AskForFile = dyn Fn(&Request) -> Chosen + Send + Sync;
/// Gets the answer while the user is being asked for a file.
type Answer = Receiver<Chosen>;

/// A file being made for which the user is choosing a name.
enum Exporting {
    Picture(Format),
    /// Contents that were ready before, as the selection can change in the meantime.
    Part(Vec<u8>),
}

/// Asks the user how to print a page, then prints it. Returns false if the user cancels.
type Print = dyn Fn(&Job) -> Result<bool, PrintError> + Send + Sync;

/// Opens an empty window.
type OpenWindow = dyn Fn(Option<&Path>) -> std::io::Result<()>;

/// What was last copied in this window.
struct Clipboard {
    drawing: DrawDocument,
    /// What was put on the desktop's clipboard for it.
    text: String,
}

/// What is typed in the window for the position of a point.
struct CoordinateEntry {
    x: String,
    y: String,
    unit: GridUnit,
    error: &'static str,
}

impl CoordinateEntry {
    /// `!Draw` shows six decimals.
    fn new((x, y): Coord, unit: GridUnit) -> Self {
        let text = |units: i32| format!("{:.6}", f64::from(units) / f64::from(unit.draw_units()));
        Self {
            x: text(x),
            y: text(y),
            unit,
            error: "",
        }
    }

    fn typed(&self) -> Result<Coord, &'static str> {
        let units = |text: &str| {
            let value = text
                .trim()
                .parse()
                .map_err(|_| "Type a number in each box")?;
            entered_units(value, self.unit).ok_or("That is too large")
        };
        Ok((units(&self.x)?, units(&self.y)?))
    }
}

/// Everything that the picture on the canvas depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RenderKey {
    size: [u32; 2],
    pixels_per_point: f32,
    view: View,
    /// [`PlingDrawApp::drawn`], for the document and the text being typed.
    drawn: u64,
    /// The path whose points are being edited, which is left out.
    edited: Option<usize>,
}

/// One of the windows on the drawing. Each has its own zoom and grid, and the rest is shared.
struct Window {
    /// 0 is the window that the program starts with. Later ones have higher numbers.
    id: u32,
    /// Its paper is that of the drawing, so [`PlingDrawApp::swap_window`] copies it.
    view: View,
    /// The title that the window has now.
    title: String,
    /// Whether the user has closed it.
    closed: bool,
    /// Where the drawing was on the screen in the last frame, without the scroll bars.
    canvas_rect: egui::Rect,
    /// Where the pointer last was in the window, from the top left.
    pointer: Vec2,
    /// Where the menu at the pointer is, if it is open, and the place in the drawing.
    context_menu: Option<(Pos2, Coord)>,
    last_press: Option<Press>,
    /// What the next drag pulls out a box for, once that is chosen in a menu.
    next_box: Option<BoxDrag>,
    /// How far the wheel has been turned with Ctrl since the last step of the zoom.
    wheel_zoom: f32,
    /// Whether the wheel does nothing, as it was turned while it was pressed.
    wheel_blocked: bool,
    canvas: Option<(RenderKey, TextureHandle)>,
    dropped: Option<Dropped>,
    toolbox_shown: bool,
    style_panel_shown: bool,
    /// Whether the last frame ended with the keys going to a box in a menu.
    keys_in_menu: bool,
}

impl Window {
    fn new(id: u32, view: View) -> Self {
        Self {
            id,
            view,
            title: String::new(),
            closed: false,
            canvas_rect: egui::Rect::ZERO,
            pointer: Vec2::ZERO,
            context_menu: None,
            last_press: None,
            next_box: None,
            wheel_zoom: 0.0,
            wheel_blocked: false,
            canvas: None,
            dropped: None,
            toolbox_shown: true,
            style_panel_shown: true,
            keys_in_menu: false,
        }
    }
}

/// How `egui` knows a window.
fn viewport_id(window: u32) -> ViewportId {
    match window {
        0 => ViewportId::ROOT,
        _ => ViewportId::from_hash_of(("view", window)),
    }
}

/// What the system can ask a program to do while it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemRequest {
    Open(PathBuf),
    Quit,
}

/// Asking the user for files, and what to do with the answers.
struct Files {
    /// The window in which the user was asked for a file.
    asked_in: u32,
    /// The first window of the app, if it is a real one.
    parent: Option<Parent>,
    ask_where_to_save: Arc<AskForFile>,
    save_as: Option<Answer>,
    export: Option<(Exporting, Answer)>,
    /// Gets what to tell the user once a picture has been exported.
    exporting: Option<Receiver<Result<String, String>>>,
    print: Arc<Print>,
    /// Gets the result while the user is being asked how to print.
    printing: Option<Receiver<Result<bool, PrintError>>>,
    ask_what_to_open: Arc<AskForFile>,
    ask_what_to_insert: Arc<AskForFile>,
    open: Option<(Loading, Answer)>,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            asked_in: 0,
            parent: None,
            ask_where_to_save: Arc::new(ask_where_to_save),
            save_as: None,
            export: None,
            exporting: None,
            print: Arc::new(platform::print),
            printing: None,
            ask_what_to_open: Arc::new(ask_what_to_open),
            ask_what_to_insert: Arc::new(ask_what_to_insert),
            open: None,
        }
    }
}

/// Copies of changes that are not saved.
#[derive(Default)]
struct Backup {
    /// Keeps a copy of changes that are not saved. Without it, nothing is written.
    store: Option<Recovery>,
    /// When to make the next copy, and how many times the drawing had changed when that was set.
    next: Option<f64>,
    drawn: u64,
    /// A copy that the user has to decide about.
    found: Option<recovery::Copy>,
}

pub struct PlingDrawApp {
    /// The window being drawn or used. Between frames it is the first one.
    window: Window,
    /// The other windows. While one of them is being drawn, the first is here in its place.
    others: Vec<Window>,
    /// The first window was closed but others were not. It is hidden, as the program would end
    /// without it.
    first_closed: bool,
    /// The number for the next window.
    next_window: u32,
    /// The window with the question that has to be answered first.
    prompt_in: Option<u32>,
    /// How many times something changed that is part of the picture on the canvas.
    drawn: u64,
    document: Document,
    status_message: String,
    /// What to do after saving.
    after_saving: Option<Leaving>,
    /// What to do once the user has said whether to save.
    unsaved_prompt: Option<Leaving>,
    /// Whether the user has to say what to do about a file that another program changed.
    changed_prompt: bool,
    /// Something that did not work, until the user has seen it.
    failure: Option<String>,
    quitting: bool,
    new_drawing: NewDrawing,
    printer: Printer,
    tool: Tool,
    select: SelectTool,
    text: TextEntry,
    draw: DrawTool,
    /// The path whose points are being edited. The tool in use is the one to go back to.
    points: Option<PointTool>,
    /// The window for the position of a point, if it is open.
    coordinate: Option<CoordinateEntry>,
    /// What is typed in the window for the selected text, if it is open.
    edited_text: Option<String>,
    /// Whether the keys and menu entries for lines and curves choose the closed tools.
    auto_close: bool,
    /// The style given to new objects.
    style: CurrentStyle,
    /// The colour being mixed in the Style menu.
    mixed_colour: MixedColour,
    /// The same for the style panel.
    mixed_in_panel: MixedColour,
    clipboard: Option<Clipboard>,
    /// Shared with other programs. Without it, `egui` shares only text.
    desktop_clipboard: Option<Box<dyn DesktopClipboard>>,
    /// How many times something was copied.
    copies: u32,
    open_window: Option<Box<OpenWindow>>,
    requests: Option<Receiver<SystemRequest>>,
    last_justify: Justify,
    /// The number in the Interpolate and Grade menus.
    gradations: u32,
    /// What is in each box of the Transform menu, which stays there for the next time.
    transforms: [String; TRANSFORMS.len()],
    drag: Option<Drag>,
    /// When a drag at the edge can scroll the window again.
    next_edge_scroll: f64,
    /// Whether the pointer has been away from the edges of the window during this drag, or outside.
    can_edge_scroll: bool,
    /// Loaded when they are first shown.
    icons: Option<Icons>,
    files: Files,
    backup: Backup,
}

impl Default for PlingDrawApp {
    fn default() -> Self {
        let (new_drawing, printer) = (NewDrawing::default(), Printer::default());
        Self {
            window: Window::new(0, View::new(&new_drawing, &printer)),
            others: Vec::new(),
            files: Files::default(),
            backup: Backup::default(),
            first_closed: false,
            next_window: 1,
            prompt_in: None,
            drawn: 0,
            document: Document::default(),
            status_message: "Ready — open a RISC OS DrawFile, sprite, JPEG or text".to_owned(),
            after_saving: None,
            unsaved_prompt: None,
            changed_prompt: false,
            failure: None,
            quitting: false,
            new_drawing,
            printer,
            tool: Tool::default(),
            select: SelectTool::default(),
            text: TextEntry::default(),
            draw: DrawTool::default(),
            points: None,
            coordinate: None,
            edited_text: None,
            auto_close: false,
            style: CurrentStyle::default(),
            mixed_colour: None,
            mixed_in_panel: None,
            clipboard: None,
            desktop_clipboard: None,
            copies: 0,
            open_window: None,
            requests: None,
            last_justify: Justify::Left,
            gradations: 8,
            transforms: TRANSFORMS.map(|(_, _, _, start)| start.to_owned()),
            drag: None,
            next_edge_scroll: 0.0,
            can_edge_scroll: false,
            icons: None,
        }
    }
}

impl PlingDrawApp {
    pub fn new(initial_file: Option<&Path>) -> Self {
        let mut app = Self::default();
        if let Some(path) = initial_file {
            app.load_file(path);
        }
        app
    }

    pub fn view(&self) -> &View {
        &self.window.view
    }

    pub fn canvas_rect(&self) -> egui::Rect {
        self.window.canvas_rect
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn text_entry(&self) -> &TextEntry {
        &self.text
    }

    /// The path or shape being entered.
    pub fn draw_tool(&self) -> &DrawTool {
        &self.draw
    }

    /// The path whose points are being edited.
    pub fn point_tool(&self) -> Option<&PointTool> {
        self.points.as_ref()
    }

    pub fn select_tool(&self) -> &SelectTool {
        &self.select
    }

    pub fn objects(&self) -> &[DrawObject] {
        &self.document.objects
    }

    /// Starts an empty drawing with the last zoom and paper settings.
    pub fn new_drawing(&mut self) {
        self.document = Document::default();
        self.window.view = View::new(&self.new_drawing, &self.printer);
        self.reset_tools();
        self.status_message = "New drawing".to_owned();
    }

    /// Forgets what was being done to the last drawing.
    fn reset_tools(&mut self) {
        self.forget_copy();
        // An answer that comes later was for the last drawing.
        self.files.save_as = None;
        self.files.export = None;
        self.files
            .open
            .take_if(|(loading, _)| *loading == Loading::Insert);
        self.window.dropped = None;
        self.window.next_box = None;
        self.after_saving = None;
        self.unsaved_prompt = None;
        self.changed_prompt = false;
        self.failure = None;
        self.tool = Tool::default();
        self.select = SelectTool::default();
        self.text = TextEntry::default();
        self.draw = DrawTool::default();
        self.points = None;
        self.coordinate = None;
        self.edited_text = None;
        self.style = CurrentStyle::default();
        self.drag = None;
        for other in &mut self.others {
            other.view = self.window.view;
            other.last_press = None;
            other.dropped = None;
            other.next_box = None;
        }
        self.redraw();
    }

    /// Makes every window draw its picture again.
    fn redraw(&mut self) {
        self.drawn += 1;
    }

    /// Whether the drawing has anything but settings.
    fn has_objects(&self) -> bool {
        self.document.has_objects()
    }

    /// Says how to open another window, with a file or a new drawing. Without this, the menu entry
    /// is grey.
    pub fn set_open_window(
        &mut self,
        open: impl Fn(Option<&Path>) -> std::io::Result<()> + 'static,
    ) {
        self.open_window = Some(Box::new(open));
    }

    /// Says where requests from the system come from.
    pub fn set_requests(&mut self, requests: Receiver<SystemRequest>) {
        self.requests = Some(requests);
    }

    /// Does what the system asked for, once the user has answered any question.
    fn answer_requests(&mut self, ctx: &egui::Context) {
        while !self.has_prompt()
            && let Some(Ok(request)) = self.requests.as_ref().map(Receiver::try_recv)
        {
            let path = match request {
                SystemRequest::Quit => {
                    self.ask_to_leave(ctx, Leaving::Quit);
                    continue;
                }
                SystemRequest::Open(path) => path,
            };
            let is_used =
                self.is_modified() || self.has_objects() || self.document.path().is_some();
            if is_used && self.open_window.is_some() {
                self.open_window(Some(&path));
            } else {
                self.ask_to_leave(ctx, Leaving::Open(path));
            }
        }
    }

    fn open_window(&mut self, file: Option<&Path>) {
        if let Some(Err(error)) = self.open_window.as_ref().map(|open| open(file)) {
            self.status_message = format!("Cannot open a window: {error}");
        }
    }

    /// Shares copied objects with other programs, and pastes those of other windows.
    pub fn set_desktop_clipboard(&mut self, clipboard: impl DesktopClipboard + 'static) {
        self.desktop_clipboard = Some(Box::new(clipboard));
    }

    /// Opens another window on the same drawing (`0xb4b8`), which starts as a copy of this one. In
    /// `!Draw` it has the zoom and grid of a new drawing: see `docs/fixes.md`.
    fn new_view(&mut self) {
        self.others.push(Window {
            toolbox_shown: self.window.toolbox_shown,
            style_panel_shown: self.window.style_panel_shown,
            ..Window::new(self.next_window, self.window.view)
        });
        self.next_window += 1;
    }

    /// How many windows are open on the drawing.
    pub fn view_count(&self) -> usize {
        self.others.len() + usize::from(!self.first_closed)
    }

    /// Closes this window. The drawing stays if it has others, and otherwise the program ends.
    fn close_window(&mut self, ctx: &egui::Context) {
        if self.view_count() > 1 {
            if self.drag.is_some() {
                self.cancel();
            }
            self.window.closed = true;
        } else {
            self.ask_to_leave(ctx, Leaving::Quit);
        }
    }

    /// Makes one of the other windows the one in use, or puts it back.
    fn swap_window(&mut self, index: usize) {
        let paper = *self.window.view.paper();
        std::mem::swap(&mut self.window, &mut self.others[index]);
        self.window.view.share_paper(&paper);
    }

    /// Gives what the closed window was waiting for to one that is still open.
    fn forget_window(&mut self, id: u32) {
        let other = self.others.first().filter(|_| self.first_closed);
        let heir = other.map_or(0, |window| window.id);
        if self.files.asked_in == id {
            self.files.asked_in = heir;
        }
        self.prompt_in.take_if(|window| *window == id);
    }

    /// Draws one frame of every window and handles its input.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        self.finish_print();
        self.finish_exporting();
        // `egui` would use the keys for zoom to change the size of the menus.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        if !self.first_closed {
            self.show_window(ui);
            if std::mem::take(&mut self.window.closed) {
                self.first_closed = true;
                self.forget_window(0);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
        }
        let mut index = 0;
        // A window can open another one.
        while index < self.others.len() {
            self.swap_window(index);
            let id = self.window.id;
            let window = ViewportBuilder::default()
                .with_app_id(APP_NAME)
                .with_title(APP_NAME)
                .with_inner_size(NEW_VIEW_SIZE);
            ctx.show_viewport_immediate(viewport_id(id), window, |ui, _| self.show_window(ui));
            self.swap_window(index);
            if self.others[index].closed {
                self.others.remove(index);
                self.forget_window(id);
                // The titles of the others say how many there are.
                ctx.request_repaint();
            } else {
                index += 1;
            }
        }
    }

    fn show_window(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        if self.files.asked_in == self.window.id {
            self.finish_save_as(ctx);
            self.finish_export(ctx);
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.quitting {
            if self.is_modified() || self.view_count() > 1 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            self.close_window(ctx);
        }
        self.answer_requests(ctx);
        self.update_title(ctx);
        // A prompt gets all the keys.
        let tab = !self.has_prompt() && self.keys(ctx);

        egui::Panel::top(panel_id(ctx, "top_bar")).show(ui, |ui| {
            egui::MenuBar::new().config(menu_config()).ui(ui, |ui| {
                ui.menu_button("File", |ui| self.file_menu(ui));
                ui.menu_button("Edit", |ui| self.edit_menu(ui));
                ui.menu_button("View", |ui| self.view_menu(ui));
                ui.menu_button("Tools", |ui| self.tools_menu(ui));
                ui.menu_button("Object", |ui| self.object_menu(ui));
                ui.menu_button("Style", |ui| self.style_menu(ui));
            });
        });

        egui::Panel::bottom(panel_id(ctx, "status_bar")).show(ui, |ui| {
            ui.horizontal(|ui| {
                use egui::{Align, Layout};
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(zoom_title(self.window.view.zoom().factor()));
                    ui.separator();
                    ui.label(self.hint());
                    ui.separator();
                    // A long path gets what is left.
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(&self.status_message).truncate());
                    });
                });
            });
        });

        if self.window.toolbox_shown {
            self.toolbox(ui);
        }
        if self.window.style_panel_shown {
            self.style_panel(ui);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.canvas(ui));
        if self.prompt_is_here() {
            self.recovery_prompt(ctx);
            self.unsaved_prompt(ctx);
            self.changed_prompt(ctx);
            self.failure_prompt(ctx);
            self.coordinate_prompt(ctx);
            self.text_prompt(ctx);
        } else {
            self.wait_for_prompt(ctx);
        }
        if self.files.asked_in == self.window.id {
            self.finish_open(ctx);
            // So that no other window shows what this one asks.
            self.prompt_is_here();
        }

        ctx.memory_mut(|memory| {
            // `egui` also takes Tab as a move to the first button.
            if tab && let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
            self.window.keys_in_menu = memory.focused().is_some();
        });
        self.keep_copy(ctx);
    }

    /// Puts the name of the drawing in the title of the window, with a star if it has changes.
    fn update_title(&mut self, ctx: &egui::Context) {
        let name = self.document.name().unwrap_or("Untitled".into());
        let star = if self.is_modified() { "*" } else { "" };
        // `!Draw` also has the number of windows in the title (`0xaf68`).
        let views = match self.view_count() {
            1 => String::new(),
            count => format!(" ({count} views)"),
        };
        let title = format!("{star}{name}{views} - {APP_NAME}");
        if title != self.window.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window.title = title;
        }
    }

    /// Changes the objects or the selection in one step. Not during a drag, which depends on
    /// where the objects were.
    fn arrange(
        &mut self,
        change: impl FnOnce(&mut Vec<DrawObject>, &mut Selection, &DrawingFonts),
    ) {
        // Nothing is selected while points are edited.
        if self.select.is_dragging() || self.points.is_some() {
            return;
        }
        if self.document.arrange(self.select.selection_mut(), change) {
            // The next press is not the second half of a double-click on what was there.
            self.window.last_press = None;
            self.redraw();
        }
    }

    fn change_selection(&mut self, to: Selection) {
        self.arrange(|_, selection, _| *selection = to);
    }

    /// Selects everything, with the Select tool so that it can be moved.
    fn select_all(&mut self) {
        if self.select.is_dragging() {
            return;
        }
        self.set_tool(Tool::Select);
        let mut all = Selection::default();
        for (index, object) in self.objects().iter().enumerate() {
            if selectable_bbox(object).is_some() {
                all.add(index);
            }
        }
        self.change_selection(all);
    }

    /// Snap to grid needs the grid to be shown or locked (`0x18fa4`).
    fn can_snap(&self) -> bool {
        let grid = self.window.view.grid();
        grid.shown || grid.locked
    }

    fn justify(&mut self, to: Justify) {
        self.last_justify = to;
        self.arrange(|doc, selection, _| arrange::justify(doc, selection, to));
    }

    /// Copies the selection. Returns whether there was one.
    ///
    /// `egui` only says that something should be pasted if the desktop's clipboard has text,
    /// so some goes there too. It also shows whether anything else was copied since.
    fn copy(&mut self, ctx: &egui::Context) -> bool {
        if self.select.is_dragging() {
            return false;
        }
        let selection = self.select.selection();
        let Some(drawing) = selected_drawing(self.objects(), selection, &self.document.fonts)
        else {
            return false;
        };
        let count = drawing.objects.iter().filter(is_pasted).count();
        self.copies += 1;
        let objects = if count == 1 { "object" } else { "objects" };
        let (window, copy) = (std::process::id(), self.copies);
        let text = format!("{count} {objects} from plingdraw ({window}-{copy})");
        let shared = self.desktop_clipboard.as_mut();
        if !shared.is_some_and(|shared| shared.set(Copied::new(text.clone(), &drawing))) {
            ctx.copy_text(text.clone());
        }
        self.status_message = format!("Copied {count} {objects}");
        self.clipboard = Some(Clipboard { drawing, text });
        true
    }

    /// The objects on the clipboard, if that is what was copied last. `text` is the text there,
    /// if `egui` has already said what it is.
    fn copied_drawing(&mut self, text: Option<&str>) -> Option<DrawDocument> {
        let own = self.clipboard.as_ref();
        let Some(shared) = &mut self.desktop_clipboard else {
            let own = own.filter(|own| text.is_none_or(|text| own.text == text));
            return own.map(|own| own.drawing.clone());
        };
        // It may be too large to share, but this window still has it.
        let is_own = |own: &&Clipboard| match text {
            Some(text) => own.text == text,
            None => shared.text().is_some_and(|text| own.text == text),
        };
        if let Some(own) = own.filter(is_own) {
            return Some(own.drawing.clone());
        }
        let drawing = DrawDocument::parse(&shared.drawing()?).ok()?;
        let has_objects = drawing.objects.iter().any(|object| is_pasted(&object));
        has_objects.then_some(drawing)
    }

    /// Pastes at the pointer, or if something is selected, next to it by as much as Duplicate.
    /// `!Draw` replaces the selection instead (`0x2b398`): see `docs/fixes.md`.
    fn paste(&mut self, drawing: &DrawDocument) {
        if self.select.is_dragging() {
            return;
        }
        let fonts = &mut self.document.fonts;
        let objects = clipboard::objects_to_paste(drawing, |name| fonts.number(name));
        add_area_fonts(fonts, &objects);
        // `!Draw` abandons what is being entered (`0x2b398`): see `docs/fixes.md`.
        self.complete_entry();
        self.cancel();
        self.finish_points(true);
        let window = egui::Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
        let pointer = pointer_in(&self.window.view, window, self.window.pointer.to_pos2()).snapped;
        let grid = self.window.view.resolved_grid();
        let by = grid.nudge(self.window.view.grid().locked);
        self.arrange(|doc, selection, _| {
            let selected = selection.objects().iter().filter_map(|&i| doc.get(i));
            let beside = union(selected.filter_map(selectable_bbox));
            let at = beside.map_or(pointer, |b| {
                (b.x0.saturating_add(by.0), b.y0.saturating_add(by.1))
            });
            // So that it is not replaced.
            selection.clear();
            clipboard::paste_objects(doc, selection, objects, at);
        });
    }

    /// Drops the drag or whatever is being entered (`0x8518`). The tool stays.
    fn cancel(&mut self) {
        if let Some(points) = &mut self.points
            && points.is_dragging()
        {
            points.cancel_drag(&mut self.document.objects);
            self.redraw();
        }
        self.select.cancel();
        self.drag = None;
        self.draw.cancel();
        if !self.text.is_empty() {
            self.text.cancel();
            self.redraw();
        }
    }

    /// Changes the tool (`0x8668`). What is being entered is completed in the same step, except
    /// that a path goes on with another path tool, and leaving the Select tool clears the selection.
    fn set_tool(&mut self, tool: Tool) {
        self.window.next_box = None;
        // A step by itself, and the Select tool selects the path again, unlike in `!Draw`: see
        // `docs/fixes.md`.
        self.finish_points(tool == Tool::Select);
        if self.tool == tool {
            return;
        }
        let mut steps = Vec::new();
        if let Some(line) = self.text.finish(&self.document.fonts) {
            steps.push(self.add_object(DrawObject::Text(line)));
        }
        if let Some(path) = self.draw.set_tool(tool) {
            steps.push(self.add_object(DrawObject::Path(path)));
        }
        if let Tool::Path(path) = tool {
            self.auto_close = path.closed;
        }
        // A path that goes on is not abandoned.
        if self.draw.is_empty() {
            self.cancel();
        }
        self.window.last_press = None;
        steps.push(Step::Tool(std::mem::replace(&mut self.tool, tool)));
        if !self.select.selection().is_empty() {
            steps.push(Step::Select(std::mem::take(self.select.selection_mut())));
        }
        self.document.history.push(Step::All(steps));
    }

    /// Adds something that was completed, if there is anything, as a step.
    fn add_entered(&mut self, object: Option<DrawObject>) {
        if let Some(object) = object {
            let step = self.add_object(object);
            self.document.history.push(step);
        }
    }

    fn add_path(&mut self, path: Option<PathObject>) {
        self.add_entered(path.map(DrawObject::Path));
    }

    /// Completes the line of text, path or shape in progress. The tool stays.
    fn complete_entry(&mut self) {
        let line = self.text.finish(&self.document.fonts);
        self.add_entered(line.map(DrawObject::Text));
        let path = self.draw.finish();
        self.add_path(path);
    }

    fn is_entering(&self) -> bool {
        !self.text.is_empty() || !self.draw.is_empty()
    }

    fn add_object(&mut self, object: DrawObject) -> Step {
        self.redraw();
        self.document.add(object)
    }

    /// Changes between the open and closed tools, also for the path being entered.
    fn toggle_auto_close(&mut self) {
        self.auto_close = !self.auto_close;
        if let Tool::Path(path) = self.tool {
            let closed = self.auto_close;
            self.set_tool(Tool::Path(PathTool { closed, ..path }));
        }
    }

    fn transform(&mut self, entry: TransformEntry) {
        let mut result = Ok(());
        self.arrange(|doc, selection, fonts| result = transform(doc, selection, entry, fonts));
        if let Err(error) = result {
            self.status_message = error.to_string();
        }
    }

    /// Chooses a font by its RISC OS name, or the system font.
    pub fn change_font(&mut self, name: Option<&str>) {
        let font_id = name.map_or(0, |name| self.document.fonts.number(name));
        self.change_style(&[StyleChange::Font(font_id)]);
    }

    /// Changes the selected objects in one step, and the style of new ones (`0x182bc`), which
    /// undo does not change back. The line of text being typed changes too.
    pub fn change_style(&mut self, changes: &[StyleChange]) {
        let selection = self.select.selection();
        if !selection.is_empty() {
            self.document
                .history
                .push(Step::change(&self.document.objects, selection));
            for change in changes {
                change_selection(
                    &mut self.document.objects,
                    selection,
                    change,
                    &self.document.fonts,
                );
            }
        }
        for change in changes {
            self.style.change(change);
        }
        self.text.set_style(self.style.text);
        self.redraw();
    }

    /// Whether there is a step to undo. As in `!Draw`, there is none during a drag, while there is a
    /// caret, or while points are edited (`0x29f38`), but the keys do something else then.
    pub fn can_undo(&self) -> bool {
        self.is_idle() && self.document.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.is_idle() && self.document.history.can_redo()
    }

    fn is_idle(&self) -> bool {
        !self.select.is_dragging() && !self.is_entering() && self.points.is_none()
    }

    /// Reverses the last change to the objects or the selection.
    pub fn undo(&mut self) {
        if self.can_undo() {
            self.step_history(Document::undo);
        }
    }

    /// Undo for those who expect it to work while typing, which it does not in `!Draw`: see
    /// `docs/fixes.md`. It removes the last letter, or the caret if there are none. In a path it
    /// removes the last point. While points are edited it reverses the last change to them.
    fn undo_typing_or_step(&mut self) {
        if let Some(points) = &mut self.points {
            points.undo(&mut self.document.objects);
            self.redraw();
            return;
        }
        if !self.draw.is_empty() {
            self.draw.delete_point();
            return;
        }
        let Some(line) = self.text.preview(&self.document.fonts) else {
            self.undo();
            return;
        };
        if line.text.is_empty() {
            self.cancel();
        } else {
            self.text.delete_char();
            self.redraw();
        }
    }

    /// The counterpart of [`Self::undo_typing_or_step`].
    fn redo_point_or_step(&mut self) {
        if let Some(points) = &mut self.points {
            points.redo(&mut self.document.objects);
            self.redraw();
            return;
        }
        self.redo();
    }

    pub fn redo(&mut self) {
        if self.can_redo() {
            self.step_history(Document::redo);
        }
    }

    fn step_history(&mut self, step: impl FnOnce(&mut Document, &mut Selection, &mut Tool)) {
        step(
            &mut self.document,
            self.select.selection_mut(),
            &mut self.tool,
        );
        // Nothing was being entered, so nothing is completed.
        let _ = self.draw.set_tool(self.tool);
        // The next press is not the second half of a double-click on what was there before.
        self.window.last_press = None;
        self.redraw();
    }

    fn apply(&mut self, command: ViewCommand) {
        self.window
            .view
            .apply(command, &mut self.new_drawing, &self.printer);
    }

    /// Edits the path at the pointer, if the topmost object there is one (`0x13698`).
    fn enter_points(&mut self, at: Coord, scale: HitScale) {
        self.points = PointTool::enter(self.objects(), at, scale);
        self.window.last_press = None;
    }

    /// Edits the selected path or text, if it is the only object selected (`0x115bc`, `0x12514`).
    fn edit(&mut self) {
        if self.select.is_dragging() || self.points.is_some() {
            return;
        }
        match editable_text(self.objects(), self.select.selection()) {
            Some(index) => self.edited_text = text_of(&self.objects()[index]),
            None => self.edit_points(),
        }
    }

    /// Edits the points of the selected path.
    fn edit_points(&mut self) {
        if self.select.is_dragging() || self.points.is_some() {
            return;
        }
        let selection = self.select.selection_mut();
        self.points = PointTool::open_selected(&self.document.objects, selection);
        self.window.last_press = None;
    }

    /// Goes back to the tool that was in use. `reselect` is whether the path can be selected.
    fn finish_points(&mut self, reselect: bool) {
        self.end_point_drag();
        self.coordinate = None;
        if let Some(points) = self.points.take() {
            let selection = self.select.selection_mut();
            if let Some(step) = points.finish(&mut self.document.objects, selection, reselect) {
                self.document.history.push(step);
            }
            self.redraw();
        }
    }

    /// The boxes of edited paths are out of date until editing finishes, but files need them.
    fn update_boxes(&mut self) {
        if let Some(points) = &self.points {
            points.update_boxes(&mut self.document.objects);
        }
    }

    fn choose_point_entry(&mut self, entry: MenuEntry) {
        let (grid, locked) = (
            self.window.view.resolved_grid(),
            self.window.view.grid().locked,
        );
        let grid_in_use = self.can_snap();
        let Some(points) = &mut self.points else {
            return;
        };
        let objects = &mut self.document.objects;
        if !points.can_choose(objects, entry, grid_in_use) {
            return;
        }
        if entry == MenuEntry::EnterCoordinate {
            let at = points.coordinate(objects);
            self.coordinate = at.map(|at| CoordinateEntry::new(at, GridUnit::Inch));
            return;
        }
        let goes_on = points.choose(objects, entry, &grid, locked);
        self.redraw();
        if !goes_on {
            self.finish_points(false);
        }
    }
}

impl eframe::App for PlingDrawApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if self.files.parent.is_none() {
            self.files.parent = Parent::new(frame);
        }
        self.show(ui);
    }
}

/// Each window needs panels of its own, or an open menu or a dragged scroll bar would be shared.
fn panel_id(ctx: &egui::Context, name: &str) -> egui::Id {
    match ctx.viewport_id() {
        ViewportId::ROOT => egui::Id::new(name),
        window => egui::Id::new((name, window)),
    }
}
