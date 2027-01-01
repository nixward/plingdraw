//! Native Xubuntu desktop shell (`eframe` + `egui`) displaying `tiny-skia` rendered DrawFiles.

use crate::arrange::{self, Justify};
use crate::blend::{Blend, MAX_GRADATIONS, blend, can_blend};
use crate::clipboard::{self, is_pasted, renumber_fonts};
use crate::desktop_clipboard::{Copied, DesktopClipboard};
use crate::draw_tool::DrawTool;
use crate::drawdefs::{UNITS_PER_INCH, ZOOM_MAX};
use crate::drawfile::{
    DRAW_MAJOR_VERSION, DRAW_UNITS_PER_OS_UNIT, DrawBBox, DrawDocument, DrawObject, PathObject,
};
use crate::export::{ExportError, Format, page_pdf};
use crate::fonts::DrawingFonts;
use crate::grid::{DrawingGrid, GridAxes, GridAxis, GridKind, GridScreen, GridUnit};
use crate::history::{History, Step, Tool};
use crate::import::{self, Contents, ImportError};
use crate::object_type::TEXT_AREA;
use crate::paper::{LimitCorner, PaperSize, Printer};
use crate::path_edit::PointKind;
use crate::path_entry::{Coord, PathTool};
use crate::path_menu::{MenuEntry, entered_units};
use crate::point_tool::{PointTool, selected_path};
use crate::print::{self, Job, PrintError};
use crate::recovery::{self, Recovery};
use crate::render::{render_grid, render_objects, render_paper_limits};
use crate::save;
use crate::save_part::{SavedPart, selected_drawing};
use crate::select_tool::{Pointer, SelectTool};
use crate::selection::{HANDLE_SIZE, HitScale, Part, Selection, can_rotate, selectable_bbox};
use crate::shape_entry::ShapeTool;
use crate::shortcuts::{self, Command, label};
use crate::sprite::DESKTOP_COLOURS;
use crate::style::{CurrentStyle, ShownStyle, StyleChange, change_selection};
use crate::style_menu::{MixedColour, StyleChoice, palette, style_menu, style_panel};
use crate::text_area::font_names;
use crate::text_entry::{
    MAX_EDITED_LEN, TextEntry, edit_text, editable_text, is_storable, text_of,
};
use crate::to_path::{can_convert, convert_to_path};
use crate::toolbox::{self, Choice, Icons, toolbox};
use crate::transform::{TransformEntry, transform, union};
use crate::view::{NewDrawing, View, ViewCommand};
use crate::zoom::ZoomFactor;
use egui::menu::{MenuRoot, MenuRootManager};
use egui::scroll_area::ScrollBarVisibility;
use egui::style::ScrollStyle;
use egui::{
    Color32, ColorImage, CursorIcon, Event, Key, Modal, Modifiers, Painter, PointerButton, Pos2,
    ScrollArea, Sense, Shape, TextureHandle, TextureOptions, Ui, Vec2, ViewportBuilder,
    ViewportCommand, ViewportId, pos2, vec2,
};
use kurbo::{Affine, BezPath, PathEl, Shape as _};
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

/// What a drag with the mouse will do.
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Whatever the Select tool started.
    Select,
    /// A point of the path being edited.
    Point,
    /// The box from here to the pointer.
    Box(BoxDrag, Coord),
}

/// A button that was pressed, which may become a double-click.
#[derive(Debug, Clone, Copy)]
struct Press {
    button: PointerButton,
    time: f64,
    at: Pos2,
}

#[derive(Debug, Clone, Copy)]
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
/// because it has a thread to itself. Returns `None` if the user cancels.
type AskForFile = dyn Fn(&Path) -> Option<PathBuf> + Send + Sync;
/// Gets the answer while the user is being asked for a file.
type Answer = Receiver<Option<PathBuf>>;

/// A file being made for which the user is choosing a name.
enum Exporting {
    Picture(Format),
    /// Contents that were ready before, as the selection can change in the meantime.
    Part(Vec<u8>),
}

/// Asks the user how to print a page, then prints it. Returns false if the user cancels.
type Print = dyn Fn(&Job) -> Result<bool, PrintError> + Send + Sync;

/// Opens an empty window.
type OpenWindow = dyn Fn() -> std::io::Result<()>;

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
    /// The menu at the pointer, if it is open.
    context_menu: MenuRootManager,
    last_press: Option<Press>,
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
            context_menu: MenuRootManager::default(),
            last_press: None,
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
    /// The window in which the user was asked for a file.
    asked_in: u32,
    /// The window with the question that has to be answered first.
    prompt_in: Option<u32>,
    /// How many times something changed that is part of the picture on the canvas.
    drawn: u64,
    document: Option<DrawDocument>,
    fonts: DrawingFonts,
    loaded_path: Option<PathBuf>,
    status_message: String,
    /// The objects when the drawing was last saved or loaded.
    saved: Vec<DrawObject>,
    ask_where_to_save: Arc<AskForFile>,
    save_as: Option<Answer>,
    export: Option<(Exporting, Answer)>,
    print: Arc<Print>,
    /// Gets the result while the user is being asked how to print.
    printing: Option<Receiver<Result<bool, PrintError>>>,
    ask_what_to_open: Arc<AskForFile>,
    ask_what_to_insert: Arc<AskForFile>,
    open: Option<(Loading, Answer)>,
    /// What to do after saving.
    after_saving: Option<Leaving>,
    /// What to do once the user has said whether to save.
    unsaved_prompt: Option<Leaving>,
    quitting: bool,
    /// Keeps a copy of changes that are not saved. Without it, nothing is written.
    recovery: Option<Recovery>,
    /// When to make the next copy, and how many times the drawing had changed when that was set.
    next_copy: Option<f64>,
    drawn_at_copy: u64,
    /// A copy that the user has to decide about.
    recovering: Option<recovery::Copy>,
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
    history: History,
    clipboard: Option<Clipboard>,
    /// Shared with other programs. Without it, `egui` shares only text.
    desktop_clipboard: Option<Box<dyn DesktopClipboard>>,
    /// How many times something was copied.
    copies: u32,
    open_window: Option<Box<OpenWindow>>,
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
}

impl Default for PlingDrawApp {
    fn default() -> Self {
        let (new_drawing, printer) = (NewDrawing::default(), Printer::default());
        Self {
            window: Window::new(0, View::new(&new_drawing, &printer)),
            others: Vec::new(),
            first_closed: false,
            next_window: 1,
            asked_in: 0,
            prompt_in: None,
            drawn: 0,
            document: None,
            fonts: DrawingFonts::default(),
            loaded_path: None,
            status_message: "Ready — open a RISC OS DrawFile, sprite, JPEG or text".to_owned(),
            saved: Vec::new(),
            ask_where_to_save: Arc::new(ask_where_to_save),
            save_as: None,
            export: None,
            print: Arc::new(print::print),
            printing: None,
            ask_what_to_open: Arc::new(ask_what_to_open),
            ask_what_to_insert: Arc::new(ask_what_to_insert),
            open: None,
            after_saving: None,
            unsaved_prompt: None,
            quitting: false,
            recovery: None,
            next_copy: None,
            drawn_at_copy: 0,
            recovering: None,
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
            history: History::default(),
            clipboard: None,
            desktop_clipboard: None,
            copies: 0,
            open_window: None,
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
        self.document.as_ref().map_or(&[], |doc| &doc.objects)
    }

    /// Starts an empty drawing with the last zoom and paper settings.
    pub fn new_drawing(&mut self) {
        self.document = None;
        self.fonts = DrawingFonts::default();
        self.loaded_path = None;
        self.window.view = View::new(&self.new_drawing, &self.printer);
        self.reset_tools();
        self.status_message = "New drawing".to_owned();
    }

    /// Forgets what was being done to the last drawing.
    fn reset_tools(&mut self) {
        self.forget_copy();
        self.saved = self.objects().to_vec();
        // An answer that comes later was for the last drawing.
        self.save_as = None;
        self.export = None;
        self.open
            .take_if(|(loading, _)| *loading == Loading::Insert);
        self.window.dropped = None;
        self.after_saving = None;
        self.unsaved_prompt = None;
        self.tool = Tool::default();
        self.select = SelectTool::default();
        self.text = TextEntry::default();
        self.draw = DrawTool::default();
        self.points = None;
        self.coordinate = None;
        self.edited_text = None;
        self.style = CurrentStyle::default();
        self.history = History::default();
        self.drag = None;
        for other in &mut self.others {
            other.view = self.window.view;
            other.last_press = None;
            other.dropped = None;
        }
        self.redraw();
    }

    /// Makes every window draw its picture again.
    fn redraw(&mut self) {
        self.drawn += 1;
    }

    /// Opens a file in place of the drawing, which stays if that fails. Anything but a
    /// DrawFile becomes a new drawing without a name.
    pub fn load_file(&mut self, path: &Path) {
        match import::read_file(path) {
            Ok(Contents::Drawing(doc)) => {
                let count = doc.objects.len();
                self.open_drawing(doc, Some(path.to_path_buf()));
                self.status_message =
                    format!("Loaded {} ({count} top-level objects)", path.display());
            }
            Ok(contents) => {
                self.new_drawing();
                self.add_contents(vec![contents], Some((0, 0)));
                // In a new window, `!Draw` selects nothing and there is nothing to undo.
                self.select = SelectTool::default();
                self.history = History::default();
                self.status_message = format!("Loaded {}", path.display());
            }
            Err(error) => {
                self.status_message = format!("Cannot load {}: {error}", path.display());
            }
        }
    }

    fn open_drawing(&mut self, doc: DrawDocument, path: Option<PathBuf>) {
        self.window.view = View::open(&doc, &self.new_drawing, &self.printer);
        self.fonts = DrawingFonts::new(&doc.objects);
        self.document = Some(doc);
        self.loaded_path = path;
        self.reset_tools();
    }

    /// Keeps copies of changes that are not saved, and asks about one that a program left
    /// behind when it stopped.
    ///
    /// If a file was opened, that one stays, and the user is only told about the copy.
    pub fn set_recovery(&mut self, recovery: Recovery) {
        if let Some((copy, _)) = recovery.left_behind() {
            if self.loaded_path.is_none() && !self.has_objects() {
                self.recovering = Some(copy);
            } else {
                self.status_message
                    .push_str(". There are changes to recover: choose New window");
            }
        }
        self.recovery = Some(recovery);
    }

    /// Copies the drawing a while after it changed. This is done once the changes have been
    /// drawn, so one that stops the program does not replace the last copy.
    fn keep_copy(&mut self, ctx: &egui::Context) {
        if self.quitting || self.recovery.is_none() {
            return;
        }
        let (now, touched) = ctx.input(|input| (input.time, !input.events.is_empty()));
        if self.next_copy.is_none() && (touched || self.drawn != self.drawn_at_copy) {
            self.next_copy = Some(now + recovery::INTERVAL);
            self.drawn_at_copy = self.drawn;
        }
        let Some(due) = self.next_copy else {
            return;
        };
        if now < due {
            ctx.request_repaint_after(Duration::from_secs_f64(due - now));
            return;
        }
        self.next_copy = None;
        if !self.is_modified() {
            self.forget_copy();
            return;
        }
        let drawing = self.copy_of_drawing();
        let path = self.loaded_path.as_deref();
        let written = self
            .recovery
            .as_mut()
            .map(|recovery| recovery.write(drawing.to_bytes(), path));
        if let Some(Err(error)) = written {
            self.status_message = format!("Cannot keep a copy of the changes: {error}");
        }
    }

    /// The drawing as it would be saved now, without completing what is being entered.
    fn copy_of_drawing(&self) -> DrawDocument {
        let mut objects = self.objects().to_vec();
        let line = self.text.preview(&self.fonts);
        let line = line.filter(|line| !line.text.is_empty());
        objects.extend(line.map(DrawObject::Text));
        objects.extend(self.draw.clone().finish().map(DrawObject::Path));
        save::document(&objects, &self.fonts, &self.window.view, self.tool)
    }

    fn forget_copy(&mut self) {
        self.next_copy = None;
        if let Some(recovery) = &mut self.recovery {
            recovery.clear();
        }
    }

    /// Asks what to do with changes that were not saved when a program stopped.
    fn recovery_prompt(&mut self, ctx: &egui::Context) {
        let Some(copy) = &self.recovering else {
            return;
        };
        let text = match copy.name() {
            Some(name) => format!("{APP_NAME} stopped before changes to '{name}' were saved"),
            None => format!("{APP_NAME} stopped before a new drawing was saved"),
        };
        let (mut recover, mut discard, mut later) = (false, false, false);
        let prompt = Modal::new("recovery".into()).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                let button = ui.button("Recover");
                if ui.memory(|memory| memory.focused().is_none()) {
                    button.request_focus();
                }
                recover = button.clicked();
                discard = ui.button("Discard").clicked();
                later = ui.button("Ask later").clicked();
            });
        });
        later |= prompt.should_close();
        if !(recover || discard || later) {
            return;
        }
        release_keys(ctx);
        let Some(copy) = self.recovering.take() else {
            return;
        };
        if recover {
            self.recover(copy);
        } else if discard {
            copy.delete();
        }
        // Otherwise it is let go, and the next program to start asks about it.
        if !later && let Some(recovery) = &self.recovery {
            // Each drawing needs a program of its own.
            match recovery.left_behind() {
                Some((next, _)) if discard => self.recovering = Some(next),
                Some((_, others)) => {
                    let message = format!(
                        ". Drawings left to recover: {}. Choose New window",
                        others + 1
                    );
                    self.status_message.push_str(&message);
                }
                None => {}
            }
        }
        ctx.request_repaint();
    }

    fn recover(&mut self, copy: recovery::Copy) {
        let path = copy.path();
        match import::read_file(&path) {
            Ok(Contents::Drawing(doc)) => {
                self.open_drawing(doc, copy.original());
                // So that it counts as changed.
                self.saved = Vec::new();
                if let Some(recovery) = &mut self.recovery {
                    recovery.adopt(copy);
                }
                self.status_message = "Recovered the changes, which are not saved yet".to_owned();
            }
            Ok(_) => {
                self.status_message = format!("{} is not a drawing", path.display());
            }
            Err(error) => {
                self.status_message = format!("Cannot recover {}: {error}", path.display());
            }
        }
    }

    /// Adds files to the drawing in one step, and selects what was in them (`0x164a8`).
    ///
    /// The bottom left of each goes where they were dropped, or if that is `None`, at the bottom
    /// left of what can be seen. Text dropped on a text area replaces its text. `!Draw` uses the origin then, and dropped files replace the
    /// selection: see `docs/fixes.md`.
    pub fn insert_files(&mut self, files: &[PathBuf], dropped_at: Option<Coord>) {
        let is_empty = !self.has_objects();
        let (mut loaded, mut names, mut messages) = (Vec::new(), Vec::new(), Vec::new());
        for path in files {
            let contents = import::read_file(path).and_then(|contents| match &contents {
                Contents::Drawing(doc)
                    if !is_empty && !doc.objects.iter().any(|o| is_pasted(&o)) =>
                {
                    Err(ImportError::Empty)
                }
                _ => Ok(contents),
            });
            match contents {
                Ok(contents) => {
                    loaded.push(contents);
                    names.push(path.display().to_string());
                }
                Err(error) => messages.push(format!("Cannot load {}: {error}", path.display())),
            }
        }
        if !loaded.is_empty() {
            messages.insert(0, format!("Inserted {}", names.join(", ")));
            self.add_contents(loaded, dropped_at);
        }
        self.status_message = messages.join(". ");
    }

    /// Whether the drawing has anything but settings.
    fn has_objects(&self) -> bool {
        self.objects().iter().any(|object| is_pasted(&object))
    }

    fn add_contents(&mut self, files: Vec<Contents>, dropped_at: Option<Coord>) {
        // `!Draw` abandons what is being entered (`0x8518`): see `docs/fixes.md`.
        self.complete_entry();
        self.cancel();
        self.finish_points(true);
        self.window.last_press = None;
        let was_empty = !self.has_objects();
        let at = dropped_at.unwrap_or_else(|| self.window.view.bottom_left());
        let scale = HitScale::new(self.window.view.zoom().factor().value());
        let objects = &mut self.document.get_or_insert_with(empty_document).objects;

        let selection_before = std::mem::take(self.select.selection_mut());
        let mut steps = vec![Step::Select(selection_before)];
        let before = objects.len();
        let mut replaced_areas = Vec::new();
        for (index, contents) in files.into_iter().enumerate() {
            let mut added = match contents {
                Contents::Drawing(doc) => {
                    let mut added: Vec<_> = doc.objects.iter().filter(is_pasted).cloned().collect();
                    let first = was_empty && index == 0;
                    if first && self.fonts.names().next().is_none() {
                        self.fonts = DrawingFonts::new(&doc.objects);
                    } else {
                        renumber_fonts(&mut added, &doc.objects, |name| self.fonts.number(name));
                    }
                    add_area_fonts(&mut self.fonts, &added);
                    if first {
                        // The drawing takes its settings, and nothing is moved. `!Draw` also takes
                        // its name, so saving would replace the file: see `docs/fixes.md`.
                        self.window.view = View::open(&doc, &self.new_drawing, &self.printer);
                        steps.extend(added.iter().map(|_| Step::Add(None)));
                        objects.extend(added);
                        continue;
                    }
                    added
                }
                Contents::Picture(picture) => vec![picture],
                Contents::Line(text) => vec![import::line(text, &self.style.text, &self.fonts)],
                Contents::Area(text, columns) => {
                    // Only areas that were there before, and each only once.
                    let under = dropped_at
                        .and_then(|at| import::text_area_at(&objects[..before], at, scale));
                    let under = under.filter(|under| !replaced_areas.contains(under));
                    let area = import::text_area(&text, columns, under.map(|i| &objects[i]));
                    add_area_fonts(&mut self.fonts, std::slice::from_ref(&area));
                    if let Some(under) = under {
                        let area = std::mem::replace(&mut objects[under], area);
                        steps.push(Step::Change(vec![(under, area)]));
                        replaced_areas.push(under);
                        continue;
                    }
                    vec![area]
                }
            };
            import::place(&mut added, at);
            steps.extend(added.iter().map(|_| Step::Add(None)));
            objects.extend(added);
        }

        let selection = self.select.selection_mut();
        for index in (before..objects.len()).chain(replaced_areas) {
            selection.add(index);
        }
        self.history.push(Step::All(steps));
        self.redraw();
    }

    /// Inserts files that were dropped on the window, which is at `rect` on the screen.
    fn finish_drop(&mut self, ui: &Ui, rect: egui::Rect) {
        let (now, files, moved, latest) = ui.input(|input| {
            let files = input.raw.dropped_files.iter();
            let files: Vec<_> = files.filter_map(|file| file.path.clone()).collect();
            let moved = input.events.iter().rev().find_map(|event| match event {
                Event::PointerMoved(at) => Some(*at),
                _ => None,
            });
            (input.time, files, moved, input.pointer.latest_pos())
        });
        // The prompt is about the drawing as it is, and the window about the selection.
        if self.unsaved_prompt.is_some() || self.edited_text.is_some() {
            self.window.dropped = None;
            return;
        }
        if !files.is_empty() {
            let dropped = self.window.dropped.get_or_insert_with(|| Dropped {
                files: Vec::new(),
                time: now,
            });
            dropped.files.extend(files);
        }
        let Some(Dropped { time, .. }) = self.window.dropped else {
            return;
        };
        // X11 does not report the pointer while files are dragged, only just after.
        let left = time + DROP_WAIT - now;
        if moved.is_none() && left > 0.0 {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(left));
            return;
        }
        let at = moved.or(latest).map_or((0, 0), |position| {
            pointer_in(&self.window.view, rect, rect.clamp(position)).snapped
        });
        if let Some(dropped) = self.window.dropped.take() {
            self.insert_files(&dropped.files, Some(at));
            ui.ctx().request_repaint();
        }
    }

    /// Replaces the window that asks where to save.
    pub fn set_ask_where_to_save(
        &mut self,
        ask: impl Fn(&Path) -> Option<PathBuf> + Send + Sync + 'static,
    ) {
        self.ask_where_to_save = Arc::new(ask);
    }

    /// Replaces the window that asks what to open.
    pub fn set_ask_what_to_open(
        &mut self,
        ask: impl Fn(&Path) -> Option<PathBuf> + Send + Sync + 'static,
    ) {
        self.ask_what_to_open = Arc::new(ask);
    }

    /// Says how to open another window. Without this, the menu entry is grey.
    pub fn set_open_window(&mut self, open: impl Fn() -> std::io::Result<()> + 'static) {
        self.open_window = Some(Box::new(open));
    }

    /// Replaces the desktop's print window.
    pub fn set_print(
        &mut self,
        print: impl Fn(&Job) -> Result<bool, PrintError> + Send + Sync + 'static,
    ) {
        self.print = Arc::new(print);
    }

    /// Shares copied objects with other programs, and pastes those of other windows.
    pub fn set_desktop_clipboard(&mut self, clipboard: impl DesktopClipboard + 'static) {
        self.desktop_clipboard = Some(Box::new(clipboard));
    }

    /// Whether anything would be lost without saving, which includes what is being entered.
    pub fn is_modified(&self) -> bool {
        let typed = self.text.preview(&self.fonts);
        typed.is_some_and(|line| !line.text.is_empty())
            || self.draw.clone().finish().is_some()
            || self.objects() != self.saved
    }

    /// Replaces the window that asks what to insert.
    pub fn set_ask_what_to_insert(
        &mut self,
        ask: impl Fn(&Path) -> Option<PathBuf> + Send + Sync + 'static,
    ) {
        self.ask_what_to_insert = Arc::new(ask);
    }

    /// Saves the drawing as a DrawFile. Returns whether it worked.
    ///
    /// The zoom and grid are those of the window in use. `!Draw` takes them from the window that
    /// was opened last (`0x1449c`): see `docs/fixes.md`.
    pub fn save_file(&mut self, path: &Path) -> bool {
        // The line being typed is not one of the objects yet.
        self.complete_entry();
        self.update_boxes();
        let document = save::document(self.objects(), &self.fonts, &self.window.view, self.tool);
        match save::write_file(path, &document.to_bytes()) {
            Ok(()) => {
                self.saved = self.objects().to_vec();
                self.forget_copy();
                self.loaded_path = Some(path.to_path_buf());
                self.status_message = format!("Saved {}", path.display());
                true
            }
            Err(error) => {
                self.status_message = format!("Cannot save {}: {error}", path.display());
                false
            }
        }
    }

    /// Saves to the same file as before, or asks where if there is none.
    fn save(&mut self, ctx: &egui::Context) {
        match self.loaded_path.clone() {
            // The user is already choosing another file.
            _ if self.save_as.is_some() => {}
            Some(path) => {
                self.save_file(&path);
            }
            None => self.save_as(ctx),
        }
    }

    /// Asks where to save (`F3`). The window goes on working until there is an answer.
    fn save_as(&mut self, ctx: &egui::Context) {
        if self.save_as.is_some() {
            return;
        }
        self.asked_in = self.window.id;
        self.save_as = Some(self.ask_for_file(&self.ask_where_to_save, self.start_path(), ctx));
    }

    /// Asks what to open (`F2` or `^O`). The drawing stays until there is an answer, and after that if
    /// the file cannot be opened.
    fn open(&mut self, ctx: &egui::Context) {
        self.ask_what_to_load(Loading::Open, ctx);
    }

    /// Asks what to add to the drawing (`⇧F2`).
    fn insert(&mut self, ctx: &egui::Context) {
        self.ask_what_to_load(Loading::Insert, ctx);
    }

    fn ask_what_to_load(&mut self, loading: Loading, ctx: &egui::Context) {
        // One window at a time.
        if self.open.is_none() && self.save_as.is_none() && self.export.is_none() {
            let ask = match loading {
                Loading::Open => &self.ask_what_to_open,
                Loading::Insert => &self.ask_what_to_insert,
            };
            self.asked_in = self.window.id;
            self.open = Some((loading, self.ask_for_file(ask, self.start_path(), ctx)));
        }
    }

    /// The drawing's file, or the name suggested for one.
    fn start_path(&self) -> PathBuf {
        let path = self.loaded_path.clone();
        path.unwrap_or_else(|| PathBuf::from(DEFAULT_NAME))
    }

    fn ask_for_file(&self, ask: &Arc<AskForFile>, start: PathBuf, ctx: &egui::Context) -> Answer {
        let (sender, answer) = channel();
        let ask = Arc::clone(ask);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Nobody is waiting if the drawing was replaced.
            let _ = sender.send(ask(&start));
            ctx.request_repaint();
        });
        answer
    }

    /// Opens or inserts the file if the user has chosen one.
    fn finish_open(&mut self, ctx: &egui::Context) {
        // The user may still be deciding what to do with this drawing for another reason.
        let has_window = self.unsaved_prompt.is_some() || self.edited_text.is_some();
        if has_window || self.save_as.is_some() {
            return;
        }
        let Some((loading, answer)) = &self.open else {
            return;
        };
        let loading = *loading;
        let path = match answer.try_recv() {
            Ok(path) => path,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Cannot ask what to open".to_owned();
                None
            }
        };
        self.open = None;
        if let Some(path) = path {
            match loading {
                Loading::Open => self.ask_to_leave(ctx, Leaving::Open(path)),
                Loading::Insert => self.insert_files(&[path], None),
            }
        }
        // This frame has already been drawn.
        ctx.request_repaint();
    }

    /// Saves if the user has said where.
    fn finish_save_as(&mut self, ctx: &egui::Context) {
        let Some(answer) = &self.save_as else {
            return;
        };
        let path = match answer.try_recv() {
            Ok(path) => path,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Cannot ask where to save".to_owned();
                None
            }
        };
        self.save_as = None;
        let leaving = self.after_saving.take();
        if let Some(path) = path
            && self.save_file(&path)
            && let Some(leaving) = leaving
        {
            self.leave(ctx, leaving);
        }
    }

    /// Makes a file for other programs. It does not count as saving the drawing. Returns whether
    /// it worked.
    pub fn export_file(&mut self, path: &Path, format: Format) -> bool {
        // As when saving, the line being typed is part of the drawing.
        self.complete_entry();
        self.update_boxes();
        let exported = format.export(self.objects(), &self.fonts);
        let written = exported
            .map_err(|error| error.to_string())
            .and_then(|file| save::write_file(path, &file).map_err(|error| error.to_string()));
        self.status_message = match &written {
            Ok(()) => format!("Exported {}", path.display()),
            Err(error) => format!("Cannot export {}: {error}", path.display()),
        };
        written.is_ok()
    }

    /// Asks where to export.
    fn export(&mut self, ctx: &egui::Context, format: Format) {
        let start = format.file_name(&self.start_path());
        self.ask_where_to_export(ctx, Exporting::Picture(format), start);
    }

    /// Asks where to save part of the drawing, if there is anything like it in the selection.
    fn save_part(&mut self, ctx: &egui::Context, part: SavedPart) {
        self.update_boxes();
        match part.contents(self.objects(), self.select.selection(), &self.fonts) {
            Ok(file) => {
                let start = part.file_name(&self.start_path());
                self.ask_where_to_export(ctx, Exporting::Part(file), start);
            }
            Err(error) => self.status_message = error.to_string(),
        }
    }

    fn ask_where_to_export(&mut self, ctx: &egui::Context, what: Exporting, start: PathBuf) {
        // One window at a time.
        if self.open.is_none() && self.save_as.is_none() && self.export.is_none() {
            let answer = self.ask_for_file(&self.ask_where_to_save, start, ctx);
            self.asked_in = self.window.id;
            self.export = Some((what, answer));
        }
    }

    /// Exports if the user has said where.
    fn finish_export(&mut self) {
        let Some((_, answer)) = &self.export else {
            return;
        };
        let path = match answer.try_recv() {
            Ok(path) => path,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Cannot ask where to export".to_owned();
                None
            }
        };
        let (Some((what, _)), Some(path)) = (self.export.take(), path) else {
            return;
        };
        match what {
            Exporting::Picture(format) => {
                self.export_file(&path, format);
            }
            Exporting::Part(file) => {
                self.status_message = match save::write_file(&path, &file) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(error) => format!("Cannot save {}: {error}", path.display()),
                };
            }
        }
    }

    /// Prints the page inside the outer paper limits, as in `!Draw`, at its real size.
    fn print(&mut self, ctx: &egui::Context) {
        if self.printing.is_some() {
            return;
        }
        self.complete_entry();
        self.update_boxes();
        let paper = self.window.view.paper();
        let page = paper.outer_limits();
        let pdf = match page_pdf(self.objects(), &self.fonts, page) {
            Ok(pdf) => pdf,
            Err(ExportError::Empty) => {
                self.status_message = "Nothing to print".to_owned();
                return;
            }
            Err(error) => {
                self.status_message = format!("Cannot print: {error}");
                return;
            }
        };
        let size = paper.size().filter(|_| page == paper.sheet());
        let millimetres = |from: i32, to: i32| {
            (f64::from(to) - f64::from(from)) / f64::from(UNITS_PER_INCH) * 25.4
        };
        let title = self.start_path();
        let title = title.file_name().unwrap_or_default().to_string_lossy();
        let job = Job {
            title: title.into_owned(),
            paper: size.map(|size| format!("iso_{size:?}").to_ascii_lowercase()),
            size: (millimetres(page.x0, page.x1), millimetres(page.y0, page.y1)),
            pdf,
        };
        let (sender, result) = channel();
        let (print, ctx) = (Arc::clone(&self.print), ctx.clone());
        std::thread::spawn(move || {
            // Nobody is waiting if the app was closed.
            let _ = sender.send(print(&job));
            ctx.request_repaint();
        });
        self.printing = Some(result);
    }

    fn finish_print(&mut self) {
        let Some(result) = &self.printing else {
            return;
        };
        let error = match result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(printed)) => {
                if printed {
                    self.status_message = "Sent to the printer".to_owned();
                }
                None
            }
            Ok(Err(error)) => Some(error),
            Err(TryRecvError::Disconnected) => Some(PrintError::NoAnswer),
        };
        if let Some(error) = error {
            self.status_message = format!("Cannot print: {error}");
        }
        self.printing = None;
    }

    /// Leaves the drawing, or asks first if it has changes that are not saved.
    fn ask_to_leave(&mut self, ctx: &egui::Context, leaving: Leaving) {
        if self.is_modified() {
            self.unsaved_prompt = Some(leaving);
        } else {
            self.leave(ctx, leaving);
        }
    }

    fn leave(&mut self, ctx: &egui::Context, leaving: Leaving) {
        match leaving {
            Leaving::New => self.new_drawing(),
            Leaving::Open(path) => self.load_file(&path),
            Leaving::Quit => {
                self.quitting = true;
                self.forget_copy();
                // Which closes the others too.
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
    }

    /// `!Draw`'s `close` window.
    fn unsaved_prompt(&mut self, ctx: &egui::Context) {
        let Some(leaving) = self.unsaved_prompt.clone() else {
            return;
        };
        let text = match self.loaded_path.as_deref().and_then(Path::file_name) {
            Some(name) => format!("Drawing '{}' has been modified", name.to_string_lossy()),
            None => "This drawing has been modified".to_owned(),
        };
        let prompt = Modal::new("unsaved".into()).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                let visuals = ui.visuals().selection;
                let text = egui::RichText::new("Save").color(visuals.stroke.color);
                let save = ui.add(egui::Button::new(text).fill(visuals.bg_fill));
                // So that Return saves, which loses nothing.
                if ui.memory(|memory| memory.focused().is_none()) {
                    save.request_focus();
                }
                if save.clicked() {
                    self.unsaved_prompt = None;
                    self.after_saving = Some(leaving.clone());
                    self.save_as(ui.ctx());
                }
                if ui.button("Discard").clicked() {
                    self.unsaved_prompt = None;
                    self.leave(ui.ctx(), leaving.clone());
                }
                if ui.button("Cancel").clicked() {
                    self.unsaved_prompt = None;
                }
            });
        });
        if prompt.should_close() {
            self.unsaved_prompt = None;
        }
        if self.unsaved_prompt.is_none() {
            release_keys(ctx);
        }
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
        if self.asked_in == id {
            self.asked_in = heir;
        }
        self.prompt_in.take_if(|window| *window == id);
    }

    /// Draws one frame of every window and handles its input.
    pub fn show(&mut self, ctx: &egui::Context) {
        self.finish_print();
        // `egui` would use the keys for zoom to change the size of the menus.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        if !self.first_closed {
            self.show_window(ctx);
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
            ctx.show_viewport_immediate(viewport_id(id), window, |ctx, _| self.show_window(ctx));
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

    fn show_window(&mut self, ctx: &egui::Context) {
        if self.asked_in == self.window.id {
            self.finish_save_as(ctx);
            self.finish_export();
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.quitting {
            if self.is_modified() || self.view_count() > 1 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            self.close_window(ctx);
        }
        self.update_title(ctx);
        // A prompt gets all the keys.
        let tab = !self.has_prompt() && self.keys(ctx);

        egui::TopBottomPanel::top(panel_id(ctx, "top_bar")).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| self.file_menu(ui));
                ui.menu_button("Edit", |ui| self.edit_menu(ui));
                ui.menu_button("View", |ui| self.view_menu(ui));
                ui.menu_button("Tools", |ui| self.tools_menu(ui));
                ui.menu_button("Object", |ui| self.object_menu(ui));
                ui.menu_button("Style", |ui| self.style_menu(ui));
            });
        });

        egui::TopBottomPanel::bottom(panel_id(ctx, "status_bar")).show(ctx, |ui| {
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
            self.toolbox(ctx);
        }
        if self.window.style_panel_shown {
            self.style_panel(ctx);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.canvas(ui));
        if self.prompt_is_here() {
            self.recovery_prompt(ctx);
            self.unsaved_prompt(ctx);
            self.coordinate_prompt(ctx);
            self.text_prompt(ctx);
        } else {
            self.wait_for_prompt(ctx);
        }
        if self.asked_in == self.window.id {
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
        let name = self.loaded_path.as_deref().and_then(Path::file_name);
        let name = name.map_or("Untitled".into(), |name| name.to_string_lossy());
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

    fn toolbox(&mut self, ctx: &egui::Context) {
        let can_move = self.draw.can_end_subpath();
        let panel = egui::SidePanel::left(panel_id(ctx, "toolbox"))
            .resizable(false)
            .exact_width(toolbox::WIDTH)
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(toolbox::MARGIN))
            .show(ctx, |ui| {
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

    /// Handles the keys, in the order they were pressed. Returns whether one that went to a
    /// tool was Tab.
    fn keys(&mut self, ctx: &egui::Context) -> bool {
        // `egui` has already handled an Escape that leaves a box.
        let in_box = self.window.keys_in_menu || ctx.wants_keyboard_input();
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
    fn run(&mut self, ctx: &egui::Context, command: Command) {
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
        let Some(document) = &mut self.document else {
            return;
        };
        let objects = &mut document.objects;
        let selection = self.select.selection_mut();
        let (objects_before, selection_before) = (objects.clone(), selection.clone());
        change(objects, selection, &self.fonts);

        let mut steps = Vec::new();
        if *selection != selection_before {
            steps.push(Step::Select(selection_before));
        }
        steps.extend(Step::replace(objects_before, objects));
        if !steps.is_empty() {
            self.history.push(Step::All(steps));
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
        let Some(drawing) = selected_drawing(self.objects(), selection, &self.fonts) else {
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
        let fonts = &mut self.fonts;
        let objects = clipboard::objects_to_paste(drawing, |name| fonts.number(name));
        add_area_fonts(fonts, &objects);
        // `!Draw` abandons what is being entered (`0x2b398`): see `docs/fixes.md`.
        self.complete_entry();
        self.cancel();
        self.finish_points(true);
        let window = egui::Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
        let pointer = pointer_in(&self.window.view, window, self.window.pointer.to_pos2()).snapped;
        self.document.get_or_insert_with(empty_document);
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
                        let line = self.text.new_line(&self.fonts);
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
                    let line = self.text.new_line(&self.fonts);
                    self.add_entered(line.map(DrawObject::Text));
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Drops the drag or whatever is being entered (`0x8518`). The tool stays.
    fn cancel(&mut self) {
        if let (Some(points), Some(document)) = (&mut self.points, &mut self.document)
            && points.is_dragging()
        {
            points.cancel_drag(&mut document.objects);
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
        // A step by itself, and the Select tool selects the path again, unlike in `!Draw`: see
        // `docs/fixes.md`.
        self.finish_points(tool == Tool::Select);
        if self.tool == tool {
            return;
        }
        let mut steps = Vec::new();
        if let Some(line) = self.text.finish(&self.fonts) {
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
        self.history.push(Step::All(steps));
    }

    /// Adds something that was completed, if there is anything, as a step.
    fn add_entered(&mut self, object: Option<DrawObject>) {
        if let Some(object) = object {
            let step = self.add_object(object);
            self.history.push(step);
        }
    }

    fn add_path(&mut self, path: Option<PathObject>) {
        self.add_entered(path.map(DrawObject::Path));
    }

    /// Completes the line of text, path or shape in progress. The tool stays.
    fn complete_entry(&mut self) {
        let line = self.text.finish(&self.fonts);
        self.add_entered(line.map(DrawObject::Text));
        let path = self.draw.finish();
        self.add_path(path);
    }

    fn is_entering(&self) -> bool {
        !self.text.is_empty() || !self.draw.is_empty()
    }

    fn add_object(&mut self, object: DrawObject) -> Step {
        let document = self.document.get_or_insert_with(empty_document);
        document.objects.push(object);
        self.redraw();
        Step::Add(None)
    }

    fn file_menu(&mut self, ui: &mut Ui) {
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
                ui.close_menu();
            }
        }
        ui.separator();
        item(ui, true, "Print", Command::Print, &mut chosen);
        ui.separator();
        item(ui, true, "Quit", Command::Quit, &mut chosen);
        self.run_chosen(ui, chosen);
    }

    fn edit_menu(&mut self, ui: &mut Ui) {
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

    fn view_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        let factor = self.window.view.zoom().factor();
        ui.menu_button(zoom_title(factor), |ui| chosen = zoom_menu(ui, factor));
        let lock = ViewCommand::ToggleZoomLock;
        let locked = self.window.view.zoom().locked;
        if ticked_item(ui, locked, "Zoom lock", Command::View(lock)) {
            chosen = Some(lock);
        }
        ui.separator();
        let grid = self.window.view.grid();
        ui.menu_button("Grid", |ui| chosen = chosen.or(grid_menu(ui, grid)));
        let view = &self.window.view;
        ui.menu_button("Paper", |ui| chosen = chosen.or(paper_menu(ui, view)));
        ui.separator();
        if ticked_item(ui, self.window.toolbox_shown, "Toolbox", Command::Toolbox) {
            self.window.toolbox_shown = !self.window.toolbox_shown;
        }
        let shown = &mut self.window.style_panel_shown;
        if ui.selectable_label(*shown, "Style panel").clicked() {
            *shown = !*shown;
            ui.close_menu();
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
    fn tools_menu(&mut self, ui: &mut Ui) {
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
            ui.close_menu();
        }
        let button = with_key(ui, false, "Complete", Some("Return".into()));
        if ui.add_enabled(entering, button).clicked() {
            self.complete_entry();
            ui.close_menu();
        }
        if ui.selectable_label(self.auto_close, "Auto-close").clicked() {
            self.toggle_auto_close();
            ui.close_menu();
        }
        let button = with_key(ui, false, "Abandon", Some("Esc".into()));
        if ui.add_enabled(entering, button).clicked() {
            self.cancel();
            ui.close_menu();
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
            ui.close_menu();
        }
    }

    /// Changes between the open and closed tools, also for the path being entered.
    fn toggle_auto_close(&mut self) {
        self.auto_close = !self.auto_close;
        if let Tool::Path(path) = self.tool {
            let closed = self.auto_close;
            self.set_tool(Tool::Path(PathTool { closed, ..path }));
        }
    }

    /// The part of `!Draw`'s Select menu that is about how objects are arranged. `0x18fa4`
    /// decides what can be chosen.
    fn object_menu(&mut self, ui: &mut Ui) {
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
                        ui.close_menu();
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
                        ui.close_menu();
                    }
                });
            });
        }
        let convert = egui::Button::new("Convert to path");
        if ui.add_enabled(can_convert, convert).clicked() {
            self.arrange(|doc, selection, fonts| convert_to_path(doc, selection, fonts));
            ui.close_menu();
        }
    }

    /// `!Draw`'s Transform menu. As there, Return in a box or a click on the name uses the number.
    fn transform_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        egui::Grid::new("transform").num_columns(2).show(ui, |ui| {
            for ((name, entry, unit, _), text) in TRANSFORMS.iter().zip(&mut self.transforms) {
                let kind = entry(1.0);
                let objects = self.document.as_ref().map_or(&[][..], |doc| &doc.objects);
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
        ui.close_menu();
    }

    fn transform(&mut self, entry: TransformEntry) {
        let mut result = Ok(());
        self.arrange(|doc, selection, fonts| result = transform(doc, selection, entry, fonts));
        if let Err(error) = result {
            self.status_message = error.to_string();
        }
    }

    fn style_menu(&mut self, ui: &mut Ui) {
        let shown = self.shown_style();
        let chosen = style_menu(ui, &shown, &self.fonts, &mut self.mixed_colour);
        self.choose_style(chosen);
    }

    /// Shows the style of the selection, or that of new objects, beside the drawing.
    fn style_panel(&mut self, ctx: &egui::Context) {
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
        let panel = egui::SidePanel::right(panel_id(ctx, "style_panel"))
            .resizable(false)
            .exact_width(STYLE_PANEL_WIDTH)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.label(title);
                ui.separator();
                let area = ScrollArea::vertical().auto_shrink(false);
                let (fonts, mixed) = (&self.fonts, &mut self.mixed_in_panel);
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

    /// Chooses a font by its RISC OS name, or the system font.
    pub fn change_font(&mut self, name: Option<&str>) {
        let font_id = name.map_or(0, |name| self.fonts.number(name));
        self.change_style(&[StyleChange::Font(font_id)]);
    }

    /// Changes the selected objects in one step, and the style of new ones (`0x182bc`), which
    /// undo does not change back. The line of text being typed changes too.
    pub fn change_style(&mut self, changes: &[StyleChange]) {
        let selection = self.select.selection();
        if let Some(document) = &mut self.document
            && !selection.is_empty()
        {
            self.history
                .push(Step::change(&document.objects, selection));
            for change in changes {
                change_selection(&mut document.objects, selection, change, &self.fonts);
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
        self.is_idle() && self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.is_idle() && self.history.can_redo()
    }

    fn is_idle(&self) -> bool {
        !self.select.is_dragging() && !self.is_entering() && self.points.is_none()
    }

    /// Reverses the last change to the objects or the selection.
    pub fn undo(&mut self) {
        if self.can_undo() {
            self.step_history(History::undo);
        }
    }

    /// Undo for those who expect it to work while typing, which it does not in `!Draw`: see
    /// `docs/fixes.md`. It removes the last letter, or the caret if there are none. In a path it
    /// removes the last point. While points are edited it reverses the last change to them.
    fn undo_typing_or_step(&mut self) {
        if let (Some(points), Some(document)) = (&mut self.points, &mut self.document) {
            points.undo(&mut document.objects);
            self.redraw();
            return;
        }
        if !self.draw.is_empty() {
            self.draw.delete_point();
            return;
        }
        let Some(line) = self.text.preview(&self.fonts) else {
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
        if let (Some(points), Some(document)) = (&mut self.points, &mut self.document) {
            points.redo(&mut document.objects);
            self.redraw();
            return;
        }
        self.redo();
    }

    pub fn redo(&mut self) {
        if self.can_redo() {
            self.step_history(History::redo);
        }
    }

    fn step_history(
        &mut self,
        step: impl FnOnce(&mut History, &mut Vec<DrawObject>, &mut Selection, &mut Tool),
    ) {
        // Without a document there are no objects, but clicks are still steps.
        let mut none = Vec::new();
        let objects = self.document.as_mut().map_or(&mut none, |d| &mut d.objects);
        let selection = self.select.selection_mut();
        step(&mut self.history, objects, selection, &mut self.tool);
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

    fn canvas(&mut self, ui: &mut Ui) {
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

    /// Shows a menu at the pointer when the middle button is pressed, which is MENU in RISC OS.
    /// The right button is ADJUST, as in `!Draw`.
    fn show_context_menu(&mut self, ui: &Ui, rect: egui::Rect, response: &egui::Response) {
        let pressed = ui.input(|input| {
            let pointer = &input.pointer;
            let at = pointer.interact_pos().filter(|_| pointer.any_pressed());
            at.map(|at| (at, pointer.button_pressed(PointerButton::Middle)))
        });
        if let Some((at, middle)) = pressed {
            let inside = |root: &MenuRoot| root.menu_state.read().area_contains(at);
            if !self.window.context_menu.as_ref().is_some_and(inside) {
                *self.window.context_menu = None;
                if middle && response.contains_pointer() && self.drag.is_none() {
                    self.select_for_menu(pointer_in(&self.window.view, rect, at).at);
                    *self.window.context_menu = Some(MenuRoot::new(at, response.id));
                }
            }
        }
        let mut menu = std::mem::take(&mut self.window.context_menu);
        menu.show(response, |ui| {
            if self.points.is_some() {
                self.point_items(ui);
                return;
            }
            let mut chosen = None;
            self.edit_item(ui, &mut chosen);
            ui.separator();
            self.clipboard_items(ui, &mut chosen);
            ui.separator();
            self.arrange_items(ui, &mut chosen);
            self.run_chosen(ui, chosen);
        });
        self.window.context_menu = menu;
    }

    /// Selects the object here, or picks the point, so that the menu is about it, unless
    /// something is selected.
    fn select_for_menu(&mut self, at: Coord) {
        if let (Some(points), Some(document)) = (&mut self.points, &self.document) {
            let scale = HitScale::new(self.window.view.zoom().factor().value());
            points.pick_for_menu(&document.objects, at, scale);
            return;
        }
        if self.tool != Tool::Select || !self.select.selection().is_empty() {
            return;
        }
        let objects = self.document.as_ref().map_or(&[][..], |doc| &doc.objects);
        let scale = HitScale::new(self.window.view.zoom().factor().value());
        let step = self.select.press(objects, at, scale);
        // Nothing may have been there.
        if let Some(step) = step.filter(|_| !self.select.selection().is_empty()) {
            self.history.push(step);
        }
    }

    /// The shape of the pointer, which says what the mouse does here.
    fn cursor(&self, at: Coord) -> CursorIcon {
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
    fn hint(&self) -> &'static str {
        if self.points.is_some() {
            return "Drag points with the right button. Click with the left to finish";
        }
        match self.tool {
            Tool::Select if self.select.selection().is_empty() => {
                "Click an object, or drag a box around several"
            }
            Tool::Select => {
                let mut selected = self.select.selection().objects().iter();
                // The system font has no circle, for example.
                if selected.any(|&i| self.objects().get(i).is_some_and(can_rotate)) {
                    "Drag to move, the square to stretch, or the circle to rotate"
                } else {
                    "Drag to move, or the square to stretch"
                }
            }
            Tool::Text if self.text.is_empty() => "Click where the text starts",
            Tool::Text => "Type the text. Return starts another line",
            Tool::Path(_) if self.draw.is_empty() => "Click where the path starts",
            Tool::Path(_) => "Click for each point. Double-click to finish",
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
        // `!Draw`'s window always has both bars.
        let area = ScrollArea::both()
            .auto_shrink(false)
            .drag_to_scroll(false)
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
        if let Some(caret) = self.text.caret(&self.fonts) {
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

    fn mouse(&mut self, ui: &Ui, rect: egui::Rect, response: &egui::Response) {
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
            self.drag = if let (Some(points), Some(document)) = (&mut self.points, &self.document) {
                let objects = &document.objects;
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
                let objects = self.document.as_ref().map_or(&[][..], |doc| &doc.objects);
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
            && let (Some(points), Some(document)) = (&self.points, &mut self.document)
        {
            points.drag_to(&mut document.objects, pointer(to).snapped);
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

    /// Handles a button that was just pressed.
    ///
    /// The Wimp reports clicks then, not when the button is released, so a drag can start
    /// on an object that was not selected before.
    fn press(
        &mut self,
        ui: &Ui,
        modifiers: Modifiers,
        scale: HitScale,
        to_drawing: impl Fn(Pos2) -> Pointer,
    ) {
        let press = ui.input(|input| {
            [PointerButton::Primary, PointerButton::Secondary]
                .into_iter()
                .find(|&button| input.pointer.button_pressed(button))
                .zip(input.pointer.press_origin())
                .map(|(button, at)| Press {
                    button,
                    time: input.time,
                    at,
                })
        });
        let Some(press) = press else {
            return;
        };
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

        let pointer = to_drawing(press.at);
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
        let objects = self.document.as_ref().map_or(&[][..], |doc| &doc.objects);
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
            self.history.push(step);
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
            (PointerButton::Primary, false) if !modifiers.ctrl => self.text.click(at, &self.fonts),
            (PointerButton::Primary, true) => self.text.finish(&self.fonts),
            (PointerButton::Secondary, false) if !modifiers.ctrl && !modifiers.shift => {
                if self.text.is_empty() {
                    self.enter_points(pointer.at, scale);
                    return;
                }
                self.text.finish(&self.fonts)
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

    /// Edits the path at the pointer, if the topmost object there is one (`0x13698`).
    fn enter_points(&mut self, at: Coord, scale: HitScale) {
        self.points = PointTool::enter(self.objects(), at, scale);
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
        if let Some(document) = &self.document {
            let selection = self.select.selection_mut();
            self.points = PointTool::open_selected(&document.objects, selection);
            self.window.last_press = None;
        }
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
        let (Some(points), Some(document)) = (&mut self.points, &mut self.document) else {
            return;
        };
        let goes_on = match button {
            PointerButton::Primary => modifiers.ctrl,
            // Shift with a double-click zooms out.
            PointerButton::Secondary
                if !double && !modifiers.ctrl || double && !modifiers.shift =>
            {
                points.press_adjust(&mut document.objects, at, scale, double)
            }
            _ => true,
        };
        if !goes_on {
            self.finish_points(true);
        }
    }

    fn end_point_drag(&mut self) {
        if let (Some(points), Some(document)) = (&mut self.points, &self.document)
            && points.is_dragging()
        {
            points.end_drag(&document.objects);
            self.drag = None;
            self.redraw();
        }
    }

    /// Goes back to the tool that was in use. `reselect` is whether the path can be selected.
    fn finish_points(&mut self, reselect: bool) {
        self.end_point_drag();
        self.coordinate = None;
        if let (Some(points), Some(document)) = (self.points.take(), &mut self.document) {
            let selection = self.select.selection_mut();
            if let Some(step) = points.finish(&mut document.objects, selection, reselect) {
                self.history.push(step);
            }
            self.redraw();
        }
    }

    /// The boxes of edited paths are out of date until editing finishes, but files need them.
    fn update_boxes(&mut self) {
        if let (Some(points), Some(document)) = (&self.points, &mut self.document) {
            points.update_boxes(&mut document.objects);
        }
    }

    fn edit_item(&self, ui: &mut Ui, chosen: &mut Option<Command>) {
        let (objects, selection) = (self.objects(), self.select.selection());
        let is_text = editable_text(objects, selection).is_some();
        let can_edit = is_text || selected_path(objects, selection).is_some();
        let text = if is_text { "Edit text" } else { "Edit points" };
        item(ui, can_edit, text, Command::Edit, chosen);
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
            ui.close_menu();
        }
    }

    fn choose_point_entry(&mut self, entry: MenuEntry) {
        let (grid, locked) = (
            self.window.view.resolved_grid(),
            self.window.view.grid().locked,
        );
        let grid_in_use = self.can_snap();
        let (Some(points), Some(document)) = (&mut self.points, &mut self.document) else {
            return;
        };
        let objects = &mut document.objects;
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

    /// Whether a window is open that the user has to answer first.
    fn has_prompt(&self) -> bool {
        self.recovering.is_some()
            || self.unsaved_prompt.is_some()
            || self.coordinate.is_some()
            || self.edited_text.is_some()
    }

    /// Whether a prompt would be in this window, which is the one where it was opened.
    fn prompt_is_here(&mut self) -> bool {
        if !self.has_prompt() {
            self.prompt_in = None;
            return true;
        }
        *self.prompt_in.get_or_insert(self.window.id) == self.window.id
    }

    /// Keeps the user from changing the drawing here while another window has a prompt about it.
    fn wait_for_prompt(&self, ctx: &egui::Context) {
        let Some(window) = self.prompt_in else {
            return;
        };
        let id = egui::Id::new(("waiting", ctx.viewport_id()));
        let waiting = Modal::new(id).show(ctx, |ui| {
            ui.label("Another window of this drawing has a question");
            ui.button("Show it").clicked()
        });
        if waiting.inner {
            ctx.send_viewport_cmd_to(viewport_id(window), ViewportCommand::Focus);
        }
    }

    /// `!Draw`'s `NumPoint` window, for the position of the point that was picked.
    fn coordinate_prompt(&mut self, ctx: &egui::Context) {
        let Some(entry) = &mut self.coordinate else {
            return;
        };
        let (mut accept, mut close) = (false, false);
        let prompt = Modal::new("coordinate".into()).show(ctx, |ui| {
            for (name, text) in [("X", &mut entry.x), ("Y", &mut entry.y)] {
                ui.horizontal(|ui| {
                    ui.label(name);
                    let response = ui.text_edit_singleline(text);
                    if name == "X" && ui.memory(|memory| memory.focused().is_none()) {
                        response.request_focus();
                    }
                });
            }
            ui.horizontal(|ui| {
                for (name, unit) in [("Inches", GridUnit::Inch), ("cm", GridUnit::Centimetre)] {
                    if ui.radio(entry.unit == unit, name).clicked() && entry.unit != unit {
                        match entry.typed() {
                            Ok(at) => *entry = CoordinateEntry::new(at, unit),
                            Err(_) => entry.unit = unit,
                        }
                    }
                }
            });
            if !entry.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, entry.error);
            }
            ui.horizontal(|ui| {
                accept = ui.button("OK").clicked();
                close = ui.button("Cancel").clicked();
            });
            accept |= ui.input(|input| input.key_pressed(Key::Enter));
        });
        if prompt.should_close() || close {
            self.coordinate = None;
        } else if accept {
            match entry.typed() {
                Ok(to) => {
                    self.coordinate = None;
                    if let (Some(points), Some(document)) = (&mut self.points, &mut self.document) {
                        points.move_to(&mut document.objects, to);
                        self.redraw();
                    }
                }
                Err(error) => entry.error = error,
            }
        }
        if self.coordinate.is_none() {
            release_keys(ctx);
            ctx.request_repaint();
        }
    }

    /// `!Draw`'s window for changing text. As there, nothing typed deletes the object.
    fn text_prompt(&mut self, ctx: &egui::Context) {
        let Some(text) = &mut self.edited_text else {
            return;
        };
        let (mut accept, mut close) = (false, false);
        let prompt = Modal::new("text".into()).show(ctx, |ui| {
            ui.label("Text");
            let line = egui::TextEdit::singleline(text)
                .char_limit(MAX_EDITED_LEN)
                .desired_width(TEXT_WINDOW_WIDTH);
            let mut line = line.show(ui);
            if ui.memory(|memory| memory.focused().is_none()) {
                line.response.request_focus();
                let end = egui::text::CCursor::new(text.chars().count());
                let end = egui::text::CCursorRange::one(end);
                line.state.cursor.set_char_range(Some(end));
                line.state.store(ui.ctx(), line.response.id);
            }
            // A DrawFile cannot hold others, so the user should see that they are left out.
            text.retain(is_storable);
            ui.horizontal(|ui| {
                accept = ui.button("OK").clicked();
                close = ui.button("Cancel").clicked();
            });
            accept |= ui.input(|input| input.key_pressed(Key::Enter)) && !close;
        });
        if prompt.should_close() || close {
            self.edited_text = None;
        } else if accept && let Some(text) = self.edited_text.take() {
            self.arrange(|doc, selection, fonts| {
                edit_text(doc, selection, &text, fonts);
            });
        }
        if self.edited_text.is_none() {
            release_keys(ctx);
            ctx.request_repaint();
        }
    }

    /// Ends a drag of the Select tool.
    fn release(&mut self) {
        let objects = self
            .document
            .as_mut()
            .map_or(&mut [][..], |doc| &mut doc.objects);
        match self.select.release(objects, &self.fonts) {
            Ok(Some(step)) => {
                if matches!(step, Step::Move(..) | Step::Change(_)) {
                    self.redraw();
                }
                self.history.push(step);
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
        if let Some(document) = &self.document {
            // `!Draw` leaves out the path being edited too (`0x8df0`). Only its outline is shown,
            // so nothing is left where a segment was before it was dragged.
            let objects = &document.objects[..];
            let edited = key.edited.filter(|&index| index < objects.len());
            let (below, above) = edited.map_or((objects, &[][..]), |index| {
                (&objects[..index], &objects[index + 1..])
            });
            for objects in [below, above] {
                render_objects(&mut pixmap.as_mut(), objects, &self.fonts, transform);
            }
        }
        // The caret alone has no text to draw.
        if let Some(line) = self.text.preview(&self.fonts) {
            let line = [DrawObject::Text(line)];
            render_objects(&mut pixmap.as_mut(), &line, &self.fonts, transform);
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

impl eframe::App for PlingDrawApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
    }
}

/// Each window needs panels of its own, or an open menu or a dragged scroll bar would be shared.
fn panel_id(ctx: &egui::Context, name: &str) -> egui::Id {
    match ctx.viewport_id() {
        ViewportId::ROOT => egui::Id::new(name),
        window => egui::Id::new((name, window)),
    }
}

/// Gives the keys back to the drawing when a window closes.
fn release_keys(ctx: &egui::Context) {
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
    });
}

fn empty_document() -> DrawDocument {
    DrawDocument {
        major_version: DRAW_MAJOR_VERSION,
        minor_version: 0,
        creator: *b"Draw        ",
        bbox: DrawBBox {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        },
        objects: Vec::new(),
    }
}

/// Adds the fonts that text areas ask for by name, so that they are saved with the drawing.
fn add_area_fonts(fonts: &mut DrawingFonts, objects: &[DrawObject]) {
    for object in objects {
        match object {
            DrawObject::Group(group) => add_area_fonts(fonts, &group.children),
            DrawObject::Raw {
                object_type: TEXT_AREA,
                payload,
                ..
            } => {
                for name in font_names(payload) {
                    fonts.number(&name);
                }
            }
            _ => {}
        }
    }
}

/// Shows the desktop's own window for choosing where to save.
fn ask_where_to_save(start: &Path) -> Option<PathBuf> {
    let mut dialog = file_dialog(start).set_title("Save as");
    if let Some(name) = start.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    dialog.save_file()
}

/// Shows the desktop's own window for choosing a file to open.
///
/// It lists all files, because `rfd` can only filter by what follows a dot, and files from
/// RISC OS can end in `,aff`.
fn ask_what_to_open(start: &Path) -> Option<PathBuf> {
    file_dialog(start).set_title("Open").pick_file()
}

fn ask_what_to_insert(start: &Path) -> Option<PathBuf> {
    file_dialog(start).set_title("Insert file").pick_file()
}

/// A window that starts in the folder of this file.
fn file_dialog(start: &Path) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    // The path can be relative, as it can come from the command line.
    match std::path::absolute(start) {
        Ok(start) => match start.parent() {
            Some(folder) => dialog.set_directory(folder),
            None => dialog,
        },
        Err(_) => dialog,
    }
}

/// Where the pointer is in the drawing, if the window is at `rect` on the screen.
fn pointer_in(view: &View, rect: egui::Rect, position: Pos2) -> Pointer {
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

/// A menu entry with the key for its command on the right.
fn entry<'a>(ui: &Ui, ticked: bool, text: &'a str, command: Command) -> egui::Button<'a> {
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
        ui.close_menu();
    }
    clicked
}

fn has_group(objects: &[DrawObject], selection: &Selection) -> bool {
    let mut selected = selection.objects().iter().filter_map(|&i| objects.get(i));
    selected.any(|object| matches!(object, DrawObject::Group(_)))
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

fn zoom_title(factor: ZoomFactor) -> String {
    format!("Zoom {}:{}", factor.multiplier(), factor.divider())
}

/// `!Draw`'s Paper limits menu.
fn paper_menu(ui: &mut Ui, view: &View) -> Option<ViewCommand> {
    let mut chosen = None;
    let mut entry = |ui: &mut Ui, ticked: bool, text: &str, command: ViewCommand| {
        if ui.selectable_label(ticked, text).clicked() {
            chosen = Some(command);
            ui.close_menu();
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
            ui.close_menu();
        }
    };
    let auto = ViewCommand::ToggleGridAutoAdjust;
    entry(ui, grid.auto_adjust, "Auto adjust", auto);
    ui.separator();
    ui.menu_button("Colour", |ui| {
        let now = DESKTOP_COLOURS.get(usize::from(grid.colour));
        if let Some(index) = palette(ui, |rgb| Some(&rgb) == now) {
            chosen = Some(ViewCommand::SetGridColour(index as u8));
            ui.close_menu();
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
            ui.close_menu();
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
            .unwrap_or_else(|| ui.ctx().screen_rect().size());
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
        ui.close_menu();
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
