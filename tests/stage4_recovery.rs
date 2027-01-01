//! Stage 4: changes that were not saved when the program stopped, without a real window.
//!
//! An app that is dropped here has stopped without quitting, as its lock is let go in the same way.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, ViewportCommand};
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{DrawDocument, DrawObject};
use plingdraw::recovery::{INTERVAL, Recovery};
use std::fs;
use std::path::{Path, PathBuf};

const NONE: Modifiers = Modifiers::NONE;
const NEW: &str = "plingdraw stopped before a new drawing was saved";

/// A new folder, which is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let name = format!("plingdraw-recovery-{test}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn copies(&self) -> PathBuf {
        self.0.join("state/recovery")
    }

    /// How many files there are for recovery: two for each copy.
    fn count(&self) -> usize {
        fs::read_dir(self.copies()).map_or(0, Iterator::count)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
    labels: Vec<(String, egui::Rect)>,
    commands: Vec<ViewportCommand>,
}

impl Driver {
    fn start(folder: &Folder, file: Option<&Path>) -> Self {
        let mut app = PlingDrawApp::new(file);
        app.set_recovery(Recovery::new(folder.copies()));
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

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        self.time += 0.05;
        let size = egui::vec2(860.0, 500.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            modifiers,
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| self.app.show(ui));
        for window in output.viewport_output.values() {
            self.commands.extend(window.commands.iter().cloned());
        }
        let shapes = output.shapes.iter();
        let labels = shapes.filter_map(|clipped| match &clipped.shape {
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
            self.frame(NONE, vec![]);
        }
    }

    /// Waits until a copy is made, if there is something to copy.
    fn wait(&mut self) {
        self.frames();
        self.time += INTERVAL;
        self.frames();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(modifiers, vec![event]);
    }

    fn click(&mut self, at: Pos2) {
        for pressed in [true, false] {
            let button = Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: NONE,
            };
            self.frame(NONE, vec![Event::PointerMoved(at), button]);
        }
        self.frames();
    }

    fn shows(&self, label: &str) -> bool {
        self.labels.iter().any(|(text, _)| text.contains(label))
    }

    fn choose(&mut self, label: &str) {
        let found = self.labels.iter().rev().find(|(text, _)| text == label);
        let at = found.unwrap_or_else(|| panic!("no {label:?}: {:?}", self.labels));
        self.click(at.1.center());
    }

    /// Starts a line of text, without completing it.
    fn type_line(&mut self, text: &str) {
        self.key(Key::F7, Modifiers::CTRL);
        self.click(Pos2::new(150.0, 200.0));
        self.frame(NONE, vec![Event::Text(text.into())]);
    }

    fn texts(&self) -> Vec<&str> {
        let objects = self.app.objects().iter();
        let texts = objects.filter_map(|object| match object {
            DrawObject::Text(text) => Some(text.text.as_str()),
            _ => None,
        });
        texts.collect()
    }
}

/// A drawing with changes, and a program that stopped before they were saved.
fn stop_while_typing(folder: &Folder, text: &str) {
    let mut driver = Driver::start(folder, None);
    driver.type_line(text);
    driver.wait();
}

#[test]
fn stage4_changes_are_recovered_after_the_program_stops() {
    let folder = Folder::new("stop");
    let mut driver = Driver::start(&folder, None);
    driver.wait();
    assert_eq!(folder.count(), 0, "nothing to copy");
    driver.type_line("not saved");
    assert_eq!(folder.count(), 0, "not yet");
    driver.wait();
    assert_eq!(folder.count(), 2);
    // What is being typed stays as it is.
    assert!(driver.texts().is_empty() && !driver.app.text_entry().is_empty());

    // This one is still running, so its copy is left alone.
    let other = Driver::start(&folder, None);
    assert!(!other.shows(NEW));
    drop((other, driver));

    let mut driver = Driver::start(&folder, None);
    assert!(driver.shows(NEW));
    driver.choose("Recover");
    assert_eq!(driver.texts(), ["not saved"]);
    assert!(driver.app.is_modified() && !driver.shows(NEW));

    // It is kept until it is saved.
    drop(driver);
    let mut driver = Driver::start(&folder, None);
    driver.choose("Recover");
    assert!(driver.app.save_file(&folder.0.join("saved.aff")));
    assert_eq!(folder.count(), 0);
    drop(driver);
    assert!(!Driver::start(&folder, None).shows(NEW));
}

#[test]
fn stage4_changes_to_a_file_are_recovered_with_its_name() {
    let folder = Folder::new("name");
    let file = folder.0.join("sign.aff");
    let sign = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/insert/sign,aff");
    fs::copy(sign, &file).unwrap();
    let before = fs::read(&file).unwrap();
    let mut driver = Driver::start(&folder, Some(&file));
    driver.type_line("new");
    driver.wait();
    drop(driver);
    assert_eq!(fs::read(&file).unwrap(), before, "only saving changes it");

    // A file that was opened is not replaced.
    let driver = Driver::start(&folder, Some(&file));
    assert!(driver.shows("There are changes to recover"));
    drop(driver);

    let mut driver = Driver::start(&folder, None);
    assert!(driver.shows("before changes to 'sign.aff' were saved"));
    driver.choose("Recover");
    assert!(driver.app.is_modified());
    driver.key(Key::S, Modifiers::CTRL);
    assert!(!driver.app.is_modified());
    let saved = DrawDocument::parse(&fs::read(&file).unwrap()).unwrap();
    assert!(
        saved
            .objects
            .iter()
            .any(|o| matches!(o, DrawObject::Text(t) if t.text == "new"))
    );
    assert_eq!(folder.count(), 0);
}

#[test]
fn stage4_a_file_changed_before_the_copy_was_made_is_not_replaced() {
    let folder = Folder::new("changed");
    let file = folder.0.join("a.aff");
    let mut driver = Driver::start(&folder, None);
    driver.type_line("first");
    assert!(driver.app.save_file(&file));
    fs::write(&file, b"from another program").unwrap();
    driver.type_line("second");
    driver.wait();
    drop(driver);

    let mut driver = Driver::start(&folder, None);
    driver.choose("Recover");
    driver.key(Key::S, Modifiers::CTRL);
    driver.frames();
    assert!(driver.shows("Another program has changed 'a.aff'"));
    assert_eq!(fs::read(&file).unwrap(), b"from another program");
}

#[test]
fn stage4_a_file_saved_after_the_copy_is_not_replaced() {
    let folder = Folder::new("newer");
    let file = folder.0.join("a.aff");
    stop_while_typing(&folder, "old");
    let mut driver = Driver::start(&folder, None);
    driver.choose("Recover");
    driver.app.save_file(&file);
    driver.type_line("lost");
    driver.wait();
    drop(driver);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    let saved = fs::File::options().write(true).open(&file).unwrap();
    saved.set_modified(later).unwrap();

    let recovery = Recovery::new(folder.copies());
    let (copy, others) = recovery.left_behind().unwrap();
    assert_eq!((copy.original(), others), (None, 0));
    assert_eq!(copy.name().as_deref(), Some("a.aff"));
}

#[test]
fn stage4_copies_are_deleted_only_when_the_user_says_so() {
    let folder = Folder::new("discard");
    stop_while_typing(&folder, "one");
    stop_while_typing_beside(&folder, "two");
    assert_eq!(folder.count(), 4);

    let mut driver = Driver::start(&folder, None);
    driver.choose("Ask later");
    assert!(!driver.shows(NEW));
    drop(driver);
    assert_eq!(folder.count(), 4);

    // The last one comes first, then the other.
    let mut driver = Driver::start(&folder, None);
    driver.choose("Discard");
    assert_eq!(folder.count(), 2);
    assert!(driver.shows(NEW));
    driver.choose("Recover");
    assert_eq!(driver.texts(), ["one"]);

    // Discarding the changes when quitting deletes the copy too.
    driver.key(Key::Q, Modifiers::CTRL);
    driver.frames();
    assert_eq!(folder.count(), 2);
    driver.choose("Discard");
    assert!(driver.commands.contains(&ViewportCommand::Close));
    assert_eq!(folder.count(), 0);
}

/// Like [`stop_while_typing`], but leaves a copy that is already there for later.
fn stop_while_typing_beside(folder: &Folder, text: &str) {
    let mut driver = Driver::start(folder, None);
    driver.choose("Ask later");
    driver.type_line(text);
    driver.wait();
}

#[test]
fn stage4_undoing_every_change_deletes_the_copy() {
    let folder = Folder::new("undo");
    let mut driver = Driver::start(&folder, None);
    driver.type_line("a");
    driver.wait();
    assert_eq!(folder.count(), 2);
    driver.key(Key::Z, Modifiers::CTRL);
    driver.wait();
    assert!(!driver.app.is_modified());
    assert_eq!(folder.count(), 0);
}

/// Running without a place for copies only says so.
#[test]
fn stage4_a_copy_that_cannot_be_written_is_reported() {
    let folder = Folder::new("blocked");
    fs::write(folder.0.join("state"), "a file, not a directory").unwrap();
    let mut driver = Driver::start(&folder, None);
    driver.type_line("typed");
    driver.wait();
    assert!(driver.shows("Cannot keep a copy of the changes"));
    assert!(driver.app.is_modified());
}
