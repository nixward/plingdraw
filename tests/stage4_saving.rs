//! Stage 4 Verification Tests:
//! - Saved files are the same as those of `!Draw` 1.47
//! - Saving, exporting and opening from the app, and the prompt before changes are lost

use egui::{
    Event, Key, Modifiers, PointerButton, Pos2, ViewportCommand, ViewportEvent, ViewportId,
};
use plingdraw::app::{PlingDrawApp, SystemRequest};
use plingdraw::drawfile::{DrawDocument, DrawObject, FontEntry};
use plingdraw::export::Format;
use plingdraw::file_chooser::{ChooserError, Request};
use plingdraw::fonts::DrawingFonts;
use plingdraw::grid::{GridAxes, GridAxis, GridUnit};
use plingdraw::history::Tool;
use plingdraw::paper::Printer;
use plingdraw::print::PrintError;
use plingdraw::save;
use plingdraw::view::{NewDrawing, View, ViewCommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// A new folder, which is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("plingdraw-{test}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> Vec<String> {
        let files = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Opens and saves without changing anything.
fn resaved(document: &DrawDocument) -> DrawDocument {
    let view = View::open(document, &NewDrawing::default(), &Printer::default());
    let fonts = DrawingFonts::new(&document.objects);
    save::document(&document.objects, &fonts, &view, Tool::Select)
}

#[test]
fn stage4_files_saved_by_draw_are_saved_the_same() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut compared = 0;
    for file in fs::read_dir(data).unwrap() {
        let path = file.unwrap().path();
        let bytes = fs::read(&path).unwrap();
        let mut document = DrawDocument::parse(&bytes).unwrap();
        // The others were made for the tests, and have not been saved by `!Draw`.
        let is_settings = |object: &DrawObject| {
            matches!(
                object,
                DrawObject::Raw {
                    object_type: 17,
                    ..
                }
            )
        };
        if !document.objects.iter().any(is_settings) {
            continue;
        }
        for object in &mut document.objects {
            if let DrawObject::Options(options) = object {
                // The tool is that of the session, which can be one that is not in the app.
                options.entry_mode = 1 << 7;
            }
        }
        let saved = resaved(&document);
        assert_eq!(saved, document, "{}", path.display());
        assert_eq!(saved.to_bytes(), document.to_bytes(), "{}", path.display());
        compared += 1;
    }
    assert!(compared > 40, "{compared}");
}

#[test]
fn stage4_only_fonts_that_are_used_are_saved() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let bytes = fs::read(data.join("draw147_style_3.aff")).unwrap();
    let mut document = DrawDocument::parse(&bytes).unwrap();
    let DrawObject::FontTable(fonts) = &mut document.objects[0] else {
        panic!("no fonts");
    };
    let used = fonts.clone();
    fonts.push(FontEntry {
        id: 9,
        name: "Sidney".into(),
    });
    assert_eq!(resaved(&document).objects[0], DrawObject::FontTable(used));

    // `!Draw` does not look in tagged objects, so their fonts would be lost.
    let all = document.objects[0].clone();
    document.objects.push(DrawObject::Raw {
        object_type: 7,
        bbox: None,
        payload: vec![0; 44].into(),
    });
    assert_eq!(resaved(&document).objects[0], all);
}

#[test]
fn stage4_both_grid_axes_and_the_colour_are_saved() {
    let (mut defaults, printer) = (NewDrawing::default(), Printer::default());
    let mut view = View::new(&defaults, &printer);
    let size = GridAxis {
        unit: GridUnit::Inch,
        spacing: 0.3,
        divisions: 7,
    };
    for command in [
        ViewCommand::SetGridSize(size, GridAxes::YOnly),
        ViewCommand::SetGridColour(11),
        ViewCommand::ToggleGridLock,
        ViewCommand::ToggleLimitsShown,
        ViewCommand::ZoomIn,
    ] {
        view.apply(command, &mut defaults, &printer);
    }
    let document = save::document(&[], &DrawingFonts::default(), &view, Tool::Text);
    let document = DrawDocument::parse(&document.to_bytes()).unwrap();
    let opened = View::open(&document, &NewDrawing::default(), &printer);
    assert_eq!(opened.grid(), view.grid());
    assert_eq!(opened.paper(), view.paper());
    assert_eq!(opened.zoom().factor(), view.zoom().factor());
}

#[test]
fn stage4_a_file_is_replaced_completely_or_not_at_all() {
    let folder = Folder::new("replace");
    let file = folder.0.join("a.aff");
    save::write_file(&file, b"a long one").unwrap();
    save::write_file(&file, b"short").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"short");

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        let link = folder.0.join("link.aff");
        symlink(&file, &link).unwrap();
        save::write_file(&link, b"by link").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&file).unwrap(), b"by link");
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
        for path in [&file, &link] {
            let error = save::write_file(path, b"no").unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        }
        assert_eq!(fs::read(&file).unwrap(), b"by link");
        fs::remove_file(link).unwrap();
    }

    fs::create_dir(folder.0.join("b.aff")).unwrap();
    assert!(save::write_file(&folder.0.join("b.aff"), b"x").is_err());
    assert!(save::write_file(&folder.0.join("none/c.aff"), b"x").is_err());
    assert_eq!(folder.files(), ["a.aff", "b.aff"], "nothing left behind");
}

#[cfg(unix)]
#[test]
fn stage4_files_are_saved_through_links_and_with_any_name_and_directory() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    let folder = Folder::new("save-edges");
    fs::create_dir(folder.0.join("sub")).unwrap();
    // A link to a link to a file that is not there yet.
    symlink("sub/second", folder.0.join("first")).unwrap();
    symlink("new.aff", folder.0.join("sub/second")).unwrap();
    save::write_file(&folder.0.join("first"), b"by links").unwrap();
    assert_eq!(fs::read(folder.0.join("sub/new.aff")).unwrap(), b"by links");
    assert!(folder.0.join("first").is_symlink() && folder.0.join("sub/second").is_symlink());

    symlink("circle", folder.0.join("circle")).unwrap();
    assert!(save::write_file(&folder.0.join("circle"), b"x").is_err());
    assert!(folder.0.join("circle").is_symlink());

    // The longest name that there can be.
    let long = folder.0.join("n".repeat(255));
    for contents in [b"one", b"two"] {
        save::write_file(&long, contents).unwrap();
        assert_eq!(fs::read(&long).unwrap(), contents);
    }

    // Nothing can be added to this directory, but the file in it can be changed.
    let (locked, file) = (folder.0.join("sub"), folder.0.join("sub/new.aff"));
    let inode = fs::metadata(&file).unwrap().ino();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let written = save::write_file(&file, b"short").unwrap();
    let other = save::write_file(&locked.join("other.aff"), b"x");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"short");
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
    assert_eq!(written, save::Stamp::of(&file));
    assert!(other.is_err());
}

/// Runs the app without a window.
struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
    labels: Vec<(String, egui::Rect)>,
    commands: Vec<ViewportCommand>,
}

const NONE: Modifiers = Modifiers::NONE;

impl Driver {
    /// The user always gives this answer when asked where to save.
    fn new(answer: Option<PathBuf>) -> Self {
        let mut app = PlingDrawApp::default();
        app.set_ask_where_to_save(move |_| Ok(answer.clone()));
        let mut driver = Self {
            app,
            ctx: egui::Context::default(),
            time: 0.0,
            labels: Vec::new(),
            commands: Vec::new(),
        };
        driver.frames();
        driver
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>, close: bool) {
        self.time += 0.05;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(860.0, 500.0),
            )),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        if close {
            let window = input.viewports.entry(ViewportId::ROOT).or_default();
            window.events.push(ViewportEvent::Close);
        }
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        let window = &output.viewport_output[&ViewportId::ROOT];
        self.commands.extend(window.commands.iter().cloned());
        let labels = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    Some((text.galley.text().to_owned(), rect))
                }
                _ => None,
            });
        self.labels = labels.collect();
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.frame(NONE, vec![], false);
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(modifiers, vec![event], false);
    }

    fn click(&mut self, at: Pos2) {
        for pressed in [true, false] {
            let event = Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: NONE,
            };
            self.frame(NONE, vec![Event::PointerMoved(at), event], false);
        }
        self.frames();
    }

    fn shows(&self, label: &str) -> bool {
        self.labels.iter().any(|(text, _)| text == label)
    }

    /// Clicks on a label. The last one is used, as windows are drawn on top.
    fn choose(&mut self, label: &str) {
        let found = self.labels.iter().rev().find(|(text, _)| text == label);
        let at = found.unwrap_or_else(|| panic!("no {label:?}: {:?}", self.labels));
        self.click(at.1.center());
    }

    /// Starts a line of text, without completing it.
    fn type_line(&mut self, text: &str) {
        self.key(Key::F7, Modifiers::CTRL);
        self.click(Pos2::new(150.0, 200.0));
        self.frame(NONE, vec![Event::Text(text.into())], false);
    }

    /// Runs until something happens, as another thread asks where to save.
    fn wait_for(&mut self, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "nothing happened"
            );
            std::thread::sleep(Duration::from_millis(1));
            self.frame(NONE, vec![], false);
        }
    }

    /// Whether the window would be closed.
    fn close(&mut self) -> bool {
        self.commands.clear();
        self.frame(NONE, vec![], true);
        let closed = !self.commands.contains(&ViewportCommand::CancelClose);
        self.frames();
        closed
    }
}

fn texts(path: &Path) -> Vec<String> {
    let document = DrawDocument::parse(&fs::read(path).unwrap()).unwrap();
    let objects = document.objects.into_iter();
    objects
        .filter_map(|object| match object {
            DrawObject::Text(text) => Some(text.text),
            _ => None,
        })
        .collect()
}

#[test]
fn stage4_f3_saves_what_was_typed() {
    let folder = Folder::new("f3");
    let file = folder.0.join("typed.aff");
    let mut driver = Driver::new(Some(file.clone()));
    assert!(!driver.app.is_modified());
    driver.type_line("unfinished");
    assert!(driver.app.is_modified());
    driver.key(Key::F3, NONE);
    driver.wait_for(|driver| !driver.app.is_modified());
    assert_eq!(texts(&file), ["unfinished"]);
    assert_eq!(folder.files(), ["typed.aff"]);

    // The file can be opened again.
    let mut app = PlingDrawApp::new(Some(&file));
    assert!(!app.is_modified());
    assert_eq!(app.tool(), Tool::Select);
    // Saving did not change the steps for undo, and undoing is a change.
    driver.app.undo();
    assert!(driver.app.is_modified());
    driver.app.redo();
    assert!(!driver.app.is_modified());
    // Selecting is not.
    app.new_drawing();
    assert!(!app.is_modified() && app.objects().is_empty());
}

#[test]
fn stage4_exporting_does_not_count_as_saving() {
    for format in Format::ALL {
        let folder = Folder::new(&format!("export {}", format.name()));
        let file = folder.0.join("exported");
        let mut driver = Driver::new(Some(file.clone()));
        driver.choose("File");
        driver.choose(&format!("Export {}", format.name()));
        driver.wait_for(|driver| {
            let error = "there is nothing in the drawing";
            driver.labels.iter().any(|(text, _)| text.contains(error))
        });
        assert!(folder.files().is_empty());
        driver.frames();
        driver.choose("OK");

        driver.type_line("exported");
        driver.choose("File");
        driver.choose(&format!("Export {}", format.name()));
        let exported = format!("Exported {}", file.display());
        driver.wait_for(|driver| driver.shows(&exported));
        assert!(driver.app.is_modified() && has_text(&driver, "exported"));
        // Save still asks where, as the drawing has no file.
        fs::remove_file(&file).unwrap();
        driver.key(Key::S, Modifiers::CTRL);
        driver.wait_for(|driver| !driver.app.is_modified());
        assert_eq!(texts(&file), ["exported"]);
    }
}

#[test]
fn stage4_the_selection_can_be_saved_without_the_rest() {
    let folder = Folder::new("selection");
    let file = folder.0.join("part.aff");
    let mut driver = Driver::new(Some(file.clone()));
    driver.key(Key::F3, Modifiers::SHIFT);
    driver.frames();
    assert!(driver.shows("Nothing is selected"));

    driver.type_line("one");
    driver.key(Key::Enter, NONE);
    driver.key(Key::A, Modifiers::CTRL);
    driver.key(Key::F3, Modifiers::SHIFT);
    // What was selected when it was chosen is saved.
    driver.key(Key::F6, Modifiers::SHIFT);
    driver.wait_for(|driver| driver.shows(&format!("Saved {}", file.display())));
    assert_eq!(texts(&file), ["one"]);
    assert!(driver.app.is_modified(), "the drawing itself is not saved");

    driver.key(Key::F3, Modifiers::CTRL);
    driver.frames();
    assert!(driver.shows("No selected sprites"));
}

#[test]
fn stage4_cancelling_or_failing_to_save_changes_nothing() {
    let mut driver = Driver::new(None);
    driver.type_line("still here");
    driver.key(Key::F3, NONE);
    std::thread::sleep(Duration::from_millis(50));
    driver.frames();
    assert!(!driver.app.text_entry().is_empty(), "still typing");
    assert!(driver.app.is_modified());

    let folder = Folder::new("fail");
    let file = folder.0.join("none/a.aff");
    driver
        .app
        .set_ask_where_to_save(move |_| Ok(Some(file.clone())));
    // A window says so, also when the drawing would have been closed after saving.
    assert!(!driver.close());
    driver.choose("Save");
    driver.wait_for(|driver| driver.shows("OK"));
    let error = |(text, _): &(String, egui::Rect)| text.starts_with("Cannot save ");
    assert!(driver.labels.iter().filter(|label| error(label)).count() > 1);
    driver.frames();
    driver.choose("OK");
    assert!(!driver.shows("OK") && driver.app.is_modified());
    assert!(!driver.commands.contains(&ViewportCommand::Close));

    // So does one for a picture.
    driver.choose("File");
    driver.choose("Export SVG");
    driver.wait_for(|driver| driver.shows("OK"));
    driver.frames();
    driver.key(Key::Enter, NONE);
    driver.frames();
    assert!(!driver.shows("OK"));
}

#[test]
fn stage4_the_user_is_told_if_the_desktop_cannot_ask_for_a_file() {
    let mut driver = Driver::new(None);
    let missing = |_: &Request| Err(ChooserError::Missing);
    driver.app.set_ask_where_to_save(missing);
    driver.app.set_ask_what_to_open(missing);
    driver.app.set_ask_what_to_insert(missing);
    for (key, modifiers, what) in [
        (Key::S, Modifiers::CTRL, "where to save"),
        (Key::O, Modifiers::CTRL, "what to open"),
        (Key::F2, Modifiers::SHIFT, "what to open"),
    ] {
        driver.app.new_drawing();
        driver.type_line("not lost");
        driver.key(key, modifiers);
        driver.wait_for(|driver| {
            let error = format!("Cannot ask {what}: the desktop has no window for it");
            driver.labels.iter().any(|(text, _)| text.contains(&error))
        });
        assert!(driver.app.is_modified());
    }
}

#[test]
fn stage4_a_picture_is_exported_before_the_program_ends() {
    let folder = Folder::new("export-quit");
    let file = folder.0.join("picture.png");
    let mut driver = Driver::new(Some(file.clone()));
    driver.type_line("exported");
    driver.choose("File");
    driver.choose("Export PNG");
    let exported = format!("Exported {}", file.display());
    driver.wait_for(|driver| driver.shows(&exported));
    assert!(fs::read(&file).unwrap().starts_with(b"\x89PNG"));
    assert!(driver.app.is_modified(), "exporting is not saving");

    fs::remove_file(&file).unwrap();
    driver.choose("File");
    driver.choose("Export PNG");
    let exporting = format!("Exporting {}", file.display());
    driver.wait_for(|driver| driver.shows(&exporting) || file.exists());
    driver.key(Key::Q, Modifiers::CTRL);
    driver.frames();
    driver.choose("Discard");
    assert!(driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(folder.files(), ["picture.png"]);
}

#[test]
fn stage4_closing_asks_before_changes_are_lost() {
    let folder = Folder::new("close");
    let file = folder.0.join("kept.aff");
    let mut driver = Driver::new(Some(file.clone()));
    assert!(driver.close(), "nothing to save");

    let mut driver = Driver::new(Some(file.clone()));
    driver.type_line("kept");
    assert!(!driver.close());
    assert!(driver.shows("This drawing has been modified"));
    // Keys do not go to the drawing behind.
    driver.frame(NONE, vec![Event::Text("x".into())], false);
    driver.choose("Cancel");
    assert!(!driver.shows("Discard"));
    assert!(driver.app.is_modified() && !file.exists());

    assert!(!driver.close());
    driver.choose("Save");
    driver.wait_for(|driver| driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(texts(&file), ["kept"]);
    assert!(driver.close());
}

#[test]
fn stage4_closing_saves_to_the_file_of_the_drawing() {
    let folder = Folder::new("close-named");
    let (file, other) = (folder.0.join("named.aff"), folder.0.join("other.aff"));
    let mut driver = Driver::new(Some(other.clone()));
    driver.type_line("one");
    assert!(driver.app.save_file(&file));
    driver.type_line("two");
    assert!(!driver.close());
    driver.choose("Save");
    assert!(driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(texts(&file), ["one", "two"]);

    // If another program changed it, closing waits for the answer about that.
    let mut driver = Driver::new(Some(other.clone()));
    driver.app.load_file(&file);
    driver.type_line("three");
    fs::write(&file, b"theirs").unwrap();
    assert!(!driver.close());
    driver.choose("Save");
    assert!(!driver.commands.contains(&ViewportCommand::Close));
    driver.choose("Save as");
    driver.wait_for(|driver| driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(texts(&other), ["one", "two", "three"]);
    assert_eq!(fs::read(&file).unwrap(), b"theirs");
}

#[test]
fn stage4_changes_can_be_discarded() {
    let mut driver = Driver::new(None);
    driver.type_line("gone");
    driver.choose("File");
    driver.choose("New");
    assert!(driver.app.is_modified(), "asks first");
    driver.choose("Discard");
    assert!(!driver.app.is_modified());

    // If no place to save is chosen, the drawing stays.
    driver.type_line("stays");
    driver.choose("File");
    driver.choose("New");
    driver.choose("Save");
    std::thread::sleep(Duration::from_millis(50));
    driver.frames();
    assert!(driver.app.is_modified());

    assert!(!driver.close());
    driver.choose("Discard");
    assert!(driver.commands.contains(&ViewportCommand::Close));
    assert!(driver.close());
}

/// Starts a line of text in an app that opens this file when asked.
fn about_to_open(file: &Path, save_to: Option<PathBuf>) -> Driver {
    let mut driver = Driver::new(save_to);
    let file = file.to_path_buf();
    driver
        .app
        .set_ask_what_to_open(move |_| Ok(Some(file.clone())));
    driver.type_line("old");
    driver
}

fn saved_drawing(folder: &Folder) -> PathBuf {
    let file = folder.0.join("Other,aff");
    let mut driver = Driver::new(None);
    driver.type_line("other");
    assert!(driver.app.save_file(&file));
    file
}

fn has_text(driver: &Driver, expected: &str) -> bool {
    let mut objects = driver.app.objects().iter();
    objects.any(|object| matches!(object, DrawObject::Text(text) if text.text == expected))
}

const PROMPT: &str = "This drawing has been modified";

#[test]
fn stage4_open_replaces_a_drawing_without_changes() {
    let folder = Folder::new("open");
    let file = saved_drawing(&folder);
    let mut driver = about_to_open(&file, None);
    driver.app.new_drawing();
    driver.key(Key::O, Modifiers::CTRL);
    driver.wait_for(|driver| has_text(driver, "other"));
    driver.frames();
    assert!(!driver.shows(PROMPT) && !driver.app.is_modified());
    assert!(!driver.app.can_undo());

    // The menu bar does the same.
    driver.app.new_drawing();
    driver.choose("File");
    driver.choose("Open");
    driver.wait_for(|driver| has_text(driver, "other"));
}

#[test]
fn stage4_open_asks_before_changes_are_lost() {
    let folder = Folder::new("open-modified");
    let file = saved_drawing(&folder);
    let kept = folder.0.join("kept.aff");
    let mut driver = about_to_open(&file, Some(kept.clone()));
    driver.key(Key::O, Modifiers::CTRL);
    driver.wait_for(|driver| driver.shows(PROMPT));
    driver.frames();
    driver.choose("Cancel");
    assert!(driver.app.is_modified() && !driver.app.text_entry().is_empty());

    driver.key(Key::O, Modifiers::CTRL);
    driver.wait_for(|driver| driver.shows(PROMPT));
    driver.frames();
    driver.choose("Save");
    driver.wait_for(|driver| has_text(driver, "other"));
    assert_eq!(texts(&kept), ["old"]);
    assert_eq!(texts(&file), ["other"]);

    let mut driver = about_to_open(&file, None);
    driver.key(Key::O, Modifiers::CTRL);
    driver.wait_for(|driver| driver.shows(PROMPT));
    driver.frames();
    driver.choose("Discard");
    assert!(has_text(&driver, "other") && !driver.app.is_modified());
}

#[test]
fn stage4_the_drawing_stays_if_nothing_can_be_opened() {
    let folder = Folder::new("open-bad");
    let bad = folder.0.join("bad.aff");
    fs::write(&bad, b"not a drawing").unwrap();
    for file in [&bad, &folder.0.join("none.aff"), &folder.0] {
        let mut driver = about_to_open(file, None);
        driver.key(Key::O, Modifiers::CTRL);
        driver.wait_for(|driver| driver.shows(PROMPT));
        driver.frames();
        driver.choose("Discard");
        assert!(driver.app.is_modified(), "{}", file.display());
        assert!(!driver.app.text_entry().is_empty());
    }

    let mut driver = about_to_open(&bad, None);
    driver.app.set_ask_what_to_open(|_| Ok(None));
    driver.key(Key::O, Modifiers::CTRL);
    std::thread::sleep(Duration::from_millis(50));
    driver.frames();
    assert!(!driver.shows(PROMPT) && driver.app.is_modified());
}

#[test]
fn stage4_open_waits_for_another_prompt() {
    let folder = Folder::new("open-wait");
    let file = saved_drawing(&folder);
    let mut driver = about_to_open(&file, None);
    let (choose, chosen) = channel();
    let chosen = Mutex::new(chosen);
    driver
        .app
        .set_ask_what_to_open(move |_| Ok(chosen.lock().unwrap().recv().ok()));
    driver.key(Key::O, Modifiers::CTRL);
    // The file is chosen while the prompt for New is shown.
    driver.choose("File");
    driver.choose("New");
    choose.send(file).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    driver.frames();
    driver.choose("Cancel");
    driver.wait_for(|driver| driver.shows(PROMPT));
    driver.frames();
    driver.choose("Discard");
    assert!(has_text(&driver, "other"));
}

/// An object, or a group around the objects in `body`.
fn object(object_type: u32, body: &[u32]) -> Vec<u32> {
    let size = 4 * (body.len() as u32 + 2);
    [&[object_type, size], body].concat()
}

fn write_drawing(file: &Path, objects: &[u32]) {
    let header = [0x7761_7244, 201, 0, 0, 0, 0, 0, 0, 0, 0];
    let words = header.iter().chain(objects);
    let bytes: Vec<u8> = words.flat_map(|word| word.to_le_bytes()).collect();
    fs::write(file, bytes).unwrap();
}

#[test]
fn stage4_damaged_files_are_refused_or_shown() {
    let folder = Folder::new("damaged");
    let file = folder.0.join("damaged.aff");
    let mut driver = Driver::new(None);

    // Paths that start with a line, a curve or a close.
    for tag in [8, 6, 5] {
        let mut path = vec![0, 0, 640, 640, 0, 0, 0, 0, tag];
        path.extend([0; 7]);
        write_drawing(&file, &object(2, &path));
        driver.app.load_file(&file);
        assert!(driver.app.objects().is_empty(), "{tag}");
    }

    let nested = |depth: usize| {
        (0..depth).fold(Vec::new(), |inside, _| {
            object(6, &[&[0, 0, 640, 640, 0, 0, 0], &inside[..]].concat())
        })
    };
    write_drawing(&file, &nested(5000));
    driver.app.load_file(&file);
    assert!(driver.app.objects().is_empty());
    write_drawing(&file, &nested(100));
    driver.app.load_file(&file);
    assert_eq!(driver.app.objects().len(), 1);
    driver.frames();

    // Transformed text whose position is too large to add up.
    let most = i32::MAX as u32;
    let mut text = vec![0, 0, 640, 640, 1 << 16, 0, 0, 1 << 16, most, most];
    text.extend([0, 0, 0, 0, 6400, 6400, most, most, 0x41]);
    write_drawing(&file, &object(12, &text));
    driver.app.load_file(&file);
    assert_eq!(driver.app.objects().len(), 1);
    driver.frames();
}

/// Keys that other programs have, which `!Draw` does not or uses for something else.
#[test]
fn stage4_ctrl_s_saves_to_the_same_file_and_only_asks_if_there_is_none() {
    let folder = Folder::new("ctrl-s");
    let (first, second) = (folder.0.join("first.aff"), folder.0.join("second.aff"));
    let mut driver = Driver::new(Some(first.clone()));
    driver.type_line("one");
    driver.key(Key::S, Modifiers::CTRL);
    driver.wait_for(|driver| !driver.app.is_modified());
    assert_eq!(texts(&first), ["one"]);

    let answer = second.clone();
    driver
        .app
        .set_ask_where_to_save(move |_| Ok(Some(answer.clone())));
    driver.type_line("two");
    driver.key(Key::S, Modifiers::CTRL);
    assert!(!driver.app.is_modified(), "saved without asking");
    assert_eq!(texts(&first), ["one", "two"]);
    assert!(!second.exists());

    driver.key(Key::S, Modifiers::CTRL | Modifiers::SHIFT);
    driver.wait_for(|_| second.exists());
}

#[test]
fn stage4_a_file_changed_by_another_program_is_not_replaced_without_asking() {
    const CHANGED: &str =
        "Another program has changed 'shared.aff' since it was opened or saved here";
    let folder = Folder::new("changed");
    let (file, other) = (folder.0.join("shared.aff"), folder.0.join("other.aff"));
    let mut driver = Driver::new(Some(other.clone()));
    driver.type_line("one");
    assert!(driver.app.save_file(&file));
    driver.key(Key::S, Modifiers::CTRL);
    driver.frames();
    assert!(!driver.shows(CHANGED), "only changed here");

    let save = |driver: &mut Driver| {
        driver.key(Key::S, Modifiers::CTRL);
        driver.frames();
        assert!(driver.shows(CHANGED));
        assert_eq!(fs::read(&file).unwrap(), b"theirs");
    };
    driver.type_line("two");
    fs::write(&file, b"theirs").unwrap();
    save(&mut driver);
    driver.choose("Cancel");
    assert!(driver.app.is_modified() && !driver.shows(CHANGED));

    save(&mut driver);
    driver.choose("Replace");
    assert_eq!(texts(&file), ["one", "two"]);
    assert!(!driver.app.is_modified());

    // Return chooses another file.
    fs::write(&file, b"theirs").unwrap();
    save(&mut driver);
    driver.key(Key::Enter, NONE);
    driver.wait_for(|_| other.exists());
    assert_eq!(fs::read(&file).unwrap(), b"theirs");

    // There is nothing to lose if the file is gone.
    driver.frames();
    fs::remove_file(&other).unwrap();
    driver.key(Key::S, Modifiers::CTRL);
    assert_eq!(texts(&other), ["one", "two"]);
}

#[test]
fn stage4_ctrl_n_q_and_w_ask_before_changes_are_lost() {
    for key in [Key::N, Key::Q, Key::W] {
        let mut driver = Driver::new(None);
        driver.type_line("old");
        driver.commands.clear();
        driver.key(key, Modifiers::CTRL);
        driver.frames();
        assert!(driver.shows(PROMPT), "{key:?}");
        assert!(!driver.commands.contains(&ViewportCommand::Close));
        driver.choose("Discard");
        let closes = driver.commands.contains(&ViewportCommand::Close);
        assert_eq!(closes, key != Key::N);
        assert_eq!(driver.app.is_modified(), key != Key::N);
    }
    // Without changes there is nothing to ask.
    let mut driver = Driver::new(None);
    driver.key(Key::Q, Modifiers::CTRL);
    assert!(driver.commands.contains(&ViewportCommand::Close));
}

#[test]
fn stage4_the_page_inside_the_paper_limits_is_printed() {
    let mut driver = Driver::new(None);
    let (sent, jobs) = channel();
    let answers = Mutex::new(vec![
        Err(PrintError::File(std::io::Error::other("no paper"))),
        Ok(false),
        Ok(true),
    ]);
    driver.app.set_print(move |job| {
        sent.send(job.clone()).unwrap();
        answers.lock().unwrap().pop().unwrap()
    });
    let print = |driver: &mut Driver| driver.key(Key::P, Modifiers::CTRL);
    let printed = if cfg!(target_os = "linux") {
        "Sent to the printer"
    } else {
        "The page is open in another program, which can print it"
    };
    print(&mut driver);
    driver.frames();
    assert!(driver.shows("Nothing to print"));
    assert_eq!(jobs.try_iter().count(), 0);

    driver.type_line("on paper");
    print(&mut driver);
    driver.wait_for(|driver| driver.shows(printed));
    let job = jobs.try_recv().unwrap();
    assert!(driver.app.is_modified(), "printing is not saving");
    assert_eq!(job.title, "DrawFile.aff");
    assert_eq!(job.paper.as_deref(), Some("iso_a4"));
    // As the paper sizes of `!Draw` are rounded.
    let (width, height) = job.size;
    assert!((width - 210.0).abs() < 0.5 && (height - 297.0).abs() < 0.5);
    assert!(job.pdf.starts_with(b"%PDF"));
    // The page is the paper, not just the text on it.
    let page = String::from_utf8_lossy(&job.pdf).into_owned();
    let size = page.split("/MediaBox [").nth(1).unwrap();
    let size: Vec<f64> = size[..size.find(']').unwrap()]
        .split(' ')
        .map(|number| number.parse().unwrap())
        .collect();
    assert!((size[2] - width / 25.4 * 72.0).abs() < 0.1, "{size:?}");
    assert!((size[3] - height / 25.4 * 72.0).abs() < 0.1, "{size:?}");

    // Cancelling says nothing, and an error is shown.
    print(&mut driver);
    std::thread::sleep(Duration::from_millis(50));
    driver.frames();
    assert!(driver.shows(printed));
    print(&mut driver);
    driver.wait_for(|driver| driver.shows("Cannot print: no paper"));
}

#[test]
fn stage4_another_window_leaves_the_drawing_alone() {
    let mut driver = Driver::new(None);
    let (opened, windows) = channel();
    driver
        .app
        .set_open_window(move |_| opened.send(()).map_err(std::io::Error::other));
    driver.type_line("unfinished");
    driver.key(Key::N, Modifiers::CTRL | Modifiers::SHIFT);
    driver.choose("File");
    driver.choose("New window");
    assert_eq!(windows.try_iter().count(), 2);
    assert!(!driver.app.text_entry().is_empty(), "still typing");
    assert!(!driver.shows("Discard"));
    drop(windows);
    driver.key(Key::N, Modifiers::CTRL | Modifiers::SHIFT);
    driver.frames();
    let error = |(text, _): &(String, egui::Rect)| text.starts_with("Cannot open a window");
    assert!(driver.labels.iter().any(error));
}

#[test]
fn stage4_files_that_the_system_opens_do_not_replace_a_drawing() {
    let sign = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/draw147_caps.aff");
    let mut driver = Driver::new(None);
    let (opened, windows) = channel();
    driver.app.set_open_window(move |file| {
        let file = file.map(Path::to_path_buf);
        opened.send(file).map_err(std::io::Error::other)
    });
    let (system, requests) = channel();
    driver.app.set_requests(requests);

    // The first one takes the place of the new drawing, and the next has its own window.
    for _ in 0..2 {
        system.send(SystemRequest::Open(sign.clone())).unwrap();
    }
    driver.frames();
    let title = ViewportCommand::Title("draw147_caps.aff - plingdraw".to_owned());
    assert!(driver.commands.contains(&title));
    assert_eq!(windows.try_iter().collect::<Vec<_>>(), [Some(sign.clone())]);

    // Typing is a change, which is not lost without asking.
    driver.type_line("unsaved");
    system.send(SystemRequest::Quit).unwrap();
    system.send(SystemRequest::Open(sign.clone())).unwrap();
    driver.frames();
    assert!(driver.shows("Discard"));
    assert!(!driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(windows.try_iter().count(), 0, "after the answer");
    driver.choose("Cancel");
    driver.frames();
    assert_eq!(windows.try_iter().count(), 1);
}

#[test]
fn stage4_the_title_of_the_window_has_the_name_and_whether_there_are_changes() {
    let folder = Folder::new("title");
    let file = folder.0.join("My drawing.aff");
    let mut driver = Driver::new(Some(file));
    let title = |driver: &Driver| {
        let titles = driver.commands.iter().filter_map(|command| match command {
            ViewportCommand::Title(title) => Some(title.clone()),
            _ => None,
        });
        titles.collect::<Vec<_>>()
    };
    assert_eq!(title(&driver), ["Untitled - plingdraw"], "sent only once");
    driver.type_line("a");
    driver.frames();
    assert_eq!(title(&driver).last().unwrap(), "*Untitled - plingdraw");
    driver.key(Key::S, Modifiers::CTRL);
    driver.wait_for(|driver| !driver.app.is_modified());
    driver.frames();
    assert_eq!(title(&driver).last().unwrap(), "My drawing.aff - plingdraw");
}

#[test]
fn stage4_return_saves_and_escape_cancels_in_the_prompt() {
    let folder = Folder::new("prompt-keys");
    let file = folder.0.join("kept.aff");
    let mut driver = Driver::new(Some(file.clone()));
    driver.type_line("kept");
    assert!(!driver.close());
    driver.key(Key::Escape, NONE);
    driver.frames();
    assert!(!driver.shows("Discard"));
    // The line is still there, and typing goes on.
    driver.frame(NONE, vec![Event::Text("!".into())], false);
    assert!(!driver.close());
    driver.key(Key::Enter, NONE);
    driver.wait_for(|driver| driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(texts(&file), ["kept!"]);
}
