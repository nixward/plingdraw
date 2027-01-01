//! Stage 4 Verification Tests:
//! - DrawFiles, sprites, JPEGs and text inserted into a drawing are the same as in `!Draw` 1.47
//! - Opening each kind of file, and dropping files on the window

use egui::{DroppedFile, Event, Key, Modifiers, Pos2};
use plingdraw::app::PlingDrawApp;
use plingdraw::area_check::check;
use plingdraw::drawfile::{DrawBBox, DrawDocument, DrawObject};
use plingdraw::import::{Contents, read_file};
use plingdraw::path_entry::Coord;
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const NONE: Modifiers = Modifiers::NONE;
/// Where a file was dropped in the live program.
const DROPPED_AT: Coord = (189952, 129536);

/// A new folder, which is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("plingdraw-{test}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn input(name: &str) -> PathBuf {
    tests().join("insert").join(name)
}

fn insert(app: &mut PlingDrawApp, name: &str, at: Coord) {
    app.insert_files(&[input(name)], Some(at));
}

fn drawn(objects: &[DrawObject]) -> Vec<DrawObject> {
    let objects = objects.iter().filter(|object| {
        !matches!(
            object,
            DrawObject::FontTable(_)
                | DrawObject::Options(_)
                | DrawObject::Raw {
                    object_type: 17,
                    ..
                }
        )
    });
    objects.cloned().collect()
}

fn font_names(document: &DrawDocument) -> BTreeSet<String> {
    let tables = document.objects.iter().filter_map(|object| match object {
        DrawObject::FontTable(fonts) => Some(fonts),
        _ => None,
    });
    tables.flatten().map(|font| font.name.clone()).collect()
}

fn reference(number: u32) -> DrawDocument {
    let name = format!("data/draw147_insert_{number}.aff");
    DrawDocument::parse(&fs::read(tests().join(name)).unwrap()).unwrap()
}

/// Saves the drawing, and compares it with one that `!Draw` saved.
fn assert_matches(app: &mut PlingDrawApp, folder: &Folder, number: u32) -> PathBuf {
    let path = folder.0.join(format!("{number}.aff"));
    assert!(app.save_file(&path));
    let saved = DrawDocument::parse(&fs::read(&path).unwrap()).unwrap();
    let expected = reference(number);
    let (mut ours, mut theirs) = (drawn(&saved.objects), drawn(&expected.objects));
    for object in &mut theirs {
        // `!Draw` leaves old memory in the bytes after a JPEG.
        if let DrawObject::Raw {
            object_type: 16,
            payload,
            ..
        } = object
        {
            let length = u32::from_le_bytes(payload[56..60].try_into().unwrap());
            payload[60 + length as usize..].fill(0);
        }
    }
    assert_eq!(ours.len(), theirs.len(), "{number}");
    for (index, (ours, theirs)) in ours.iter_mut().zip(&theirs).enumerate() {
        if let (DrawObject::Text(ours), DrawObject::Text(theirs)) = (&mut *ours, theirs) {
            // `!Draw` measures text in a DrawFile again, and its fonts were not quite the same
            // as where this one was made. The port keeps the box, like Open and Paste.
            let edges = |bbox: DrawBBox| [bbox.x0, bbox.y0, bbox.x1, bbox.y1];
            let (near, exact) = (edges(ours.bbox), edges(theirs.bbox));
            let difference = near.iter().zip(exact).map(|(a, b)| a.abs_diff(b)).max();
            assert!(difference <= Some(64), "{ours:?} {theirs:?}");
            ours.bbox = theirs.bbox;
        }
        assert_eq!(ours, theirs, "object {index} of {number}");
    }
    assert_eq!(saved.bbox, expected.bbox, "{number}");
    assert_eq!(font_names(&saved), font_names(&expected), "{number}");
    path
}

#[test]
fn stage4_inserted_files_match_draw() {
    let folder = Folder::new("insert-match");
    let mut app = PlingDrawApp::default();
    for name in [
        "spr,ff9", "one,fff", "sign,aff", "d72,c85", "d300,c85", "cm,c85", "none,c85", "many,fff",
    ] {
        insert(&mut app, name, (0, 0));
    }
    assert_matches(&mut app, &folder, 1);
    let count = app.objects().len();
    assert_eq!(app.select_tool().selection().objects(), [count - 1]);

    // Text replaces that of the area below it, which keeps its column and gets two more.
    insert(&mut app, "cols,fff", (0, 0));
    let second = assert_matches(&mut app, &folder, 2);

    app.load_file(&second);
    insert(&mut app, "cols,fff", DROPPED_AT);
    assert_matches(&mut app, &folder, 4);
    // `!Draw` puts this in place of the one before, which was selected: see `docs/fixes.md`.
    app.undo();
    insert(&mut app, "sign,aff", DROPPED_AT);
    assert_matches(&mut app, &folder, 3);
}

#[test]
fn stage4_an_insertion_is_one_step() {
    let mut app = PlingDrawApp::default();
    insert(&mut app, "many,fff", (0, 0));
    let first = (
        app.objects().to_vec(),
        app.select_tool().selection().clone(),
    );

    insert(&mut app, "sign,aff", (0, 0));
    let second = (
        app.objects().to_vec(),
        app.select_tool().selection().clone(),
    );
    assert_eq!(second.0.len(), 4);
    // The text area is replaced in place.
    app.undo();
    insert(&mut app, "cols,fff", (100, 100));
    let third = (
        app.objects().to_vec(),
        app.select_tool().selection().clone(),
    );
    assert_eq!(third.0.len(), 1);

    let state = |app: &PlingDrawApp| {
        (
            app.objects().to_vec(),
            app.select_tool().selection().clone(),
        )
    };
    for _ in 0..2 {
        app.undo();
        assert_eq!(state(&app), first);
        app.redo();
        assert_eq!(state(&app), third);
    }
    app.undo();
    insert(&mut app, "sign,aff", (0, 0));
    for _ in 0..2 {
        assert_eq!(state(&app), second);
        app.undo();
        assert_eq!(state(&app), first);
        app.undo();
        assert!(app.objects().is_empty() && !app.can_undo());
        app.redo();
        assert_eq!(state(&app), first);
        app.redo();
    }
}

#[test]
fn stage4_inserting_keeps_the_selected_objects() {
    let mut app = PlingDrawApp::default();
    let files = ["one,fff", "spr,ff9", "d72,c85", "cm,c85"].map(input);
    app.insert_files(&files, Some((0, 0)));
    app.undo();
    assert!(app.objects().is_empty(), "several files are one step");
    app.redo();
    let before = app.objects().to_vec();
    assert_eq!(before.len(), 4);
    insert(&mut app, "sign,aff", (0, 0));
    assert_eq!(app.objects()[..4], before);
    assert_eq!(app.select_tool().selection().objects(), [4, 5, 6]);
    app.undo();
    assert_eq!(app.objects(), before);
    assert_eq!(app.select_tool().selection().objects(), [0, 1, 2, 3]);
}

/// `!Draw` replaces the text in all of these.
#[test]
fn stage4_text_only_replaces_that_of_a_text_area_it_is_dropped_on() {
    let mut app = PlingDrawApp::default();
    insert(&mut app, "many,fff", (0, 0));
    insert(&mut app, "cols,fff", (0, 0));
    assert_eq!(app.objects().len(), 1);

    // Behind another object.
    insert(&mut app, "spr,ff9", (0, 0));
    let before = app.objects().to_vec();
    insert(&mut app, "many,fff", (0, 0));
    assert_eq!(app.objects().len(), 3);
    assert_eq!(app.objects()[..2], before);

    // With `⇧F2`, where the user has not pointed at anything.
    let mut app = PlingDrawApp::default();
    for count in 1..=2 {
        app.insert_files(&[input("many,fff")], None);
        assert_eq!(app.objects().len(), count);
    }
}

#[test]
fn stage4_files_that_cannot_be_inserted_change_nothing() {
    let folder = Folder::new("insert-bad");
    let empty = DrawDocument {
        objects: vec![],
        ..reference(1)
    };
    let bad = [
        folder.file("empty.txt", b""),
        folder.file("binary", &[0, 1, 2, 3]),
        folder.file("sprites,ff9", &[0; 12]),
        folder.file("short,ff9", &[1]),
        folder.file("broken.jpg", &[0xff, 0xd8, 0xff]),
        folder.file("drawing.aff", b"not a drawing"),
        folder.file("empty.aff", &empty.to_bytes()),
        folder.file("area.txt", b"\\! 1\nno font\n"),
        folder.0.join("missing.txt"),
        folder.0.clone(),
    ];
    let mut app = PlingDrawApp::default();
    insert(&mut app, "one,fff", (0, 0));
    let before = app.objects().to_vec();
    for file in &bad {
        app.insert_files(std::slice::from_ref(file), Some((0, 0)));
        assert_eq!(app.objects(), before, "{}", file.display());
        assert_eq!(app.select_tool().selection().objects(), [0]);
    }
    app.undo();
    assert!(!app.can_undo(), "no extra steps");

    // The rest are still inserted if one of them is bad.
    app.insert_files(&[bad[0].clone(), input("spr,ff9")], Some((0, 0)));
    assert_eq!(app.objects().len(), 1);
}

#[test]
fn stage4_a_drawfile_inserted_into_an_empty_drawing_stays_where_it_was_made() {
    let mut app = PlingDrawApp::default();
    let path = tests().join("data/draw147_insert_4.aff");
    app.insert_files(&[path], Some((640, 640)));
    assert_eq!(app.objects(), drawn(&reference(4).objects), "not moved");
    assert!(app.is_modified(), "not saved as this drawing");
    assert!(!app.select_tool().selection().is_empty());
    app.undo();
    assert!(app.objects().is_empty() && !app.is_modified());

    let mut app = PlingDrawApp::default();
    insert(&mut app, "sign,aff", (640, 640));
    insert(&mut app, "spr,ff9", (640, 640));
    assert!(app.is_modified());
}

#[test]
fn stage4_other_files_open_as_new_drawings() {
    for name in ["spr,ff9", "one,fff", "many,fff", "cols,fff", "d72,c85"] {
        let mut app = PlingDrawApp::new(Some(&input(name)));
        assert_eq!(app.objects().len(), 1, "{name}");
        assert!(app.is_modified(), "{name} has not been saved as a drawing");
        assert!(app.select_tool().selection().is_empty() && !app.can_undo());
        // It replaces what was there.
        app.load_file(&input("sign,aff"));
        assert!(!app.is_modified());
        app.load_file(&input(name));
        assert_eq!(app.objects().len(), 1, "{name}");
    }
}

#[test]
fn stage4_files_are_recognised_by_their_contents_without_a_suffix() {
    let folder = Folder::new("insert-contents");
    for name in ["spr,ff9", "one,fff", "many,fff", "sign,aff", "d72,c85"] {
        let copy = folder.file("copy", &fs::read(input(name)).unwrap());
        assert_eq!(
            read_file(&copy).unwrap(),
            read_file(&input(name)).unwrap(),
            "{name}"
        );
    }
}

fn text_of(contents: Contents) -> String {
    match contents {
        Contents::Line(text) => text,
        Contents::Area(text, _) => text.into_iter().map(char::from).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn stage4_text_from_linux_is_converted() {
    let folder = Folder::new("insert-text");
    let read = |bytes: &[u8]| text_of(read_file(&folder.file("a.txt", bytes)).unwrap());
    assert_eq!(read("\u{feff}café €5 ☃".as_bytes()), "café \u{80}5 ?");
    assert_eq!(read(b"caf\xe9"), "café");
    let area = read(b"a\r\nb\\c\r\rd");
    assert!(area.starts_with("\\! 1\n\\F 0 Trinity.Medium 12\n"));
    assert!(area.ends_with("\\L12\na\nb\\\\c\n\nd\n"), "{area:?}");
}

#[test]
fn stage4_text_area_commands_are_checked() {
    let columns = |text: &str| check(text.as_bytes()).map_err(|error| error.to_string());
    let font = "\\F 0 Trinity.Medium 12\n\\0";
    assert_eq!(columns(&format!("\\! 1\n{font}x\n")), Ok(1));
    assert_eq!(columns(&format!("\\! 1\n\\D2/{font}x\n")), Ok(2));
    assert_eq!(
        columns(&format!(
            "\\!1/\\; \\bad\n\\F12 A.B 12.5 9/\\12/\\AL\\AD/\\B255 0 0/\\C -1 -1 -1\n\\L12\n\\P 6/\
             \\M 1 2/\\U-2 3/\\U./\\V-4/a\\-b\\\\\\\n{font}\n"
        )),
        Ok(1)
    );
    for (text, error) in [
        ("x\n", r#"Incorrect text area (must start with "\!")"#),
        ("\\! 2\n", "Text area version number is wrong or missing"),
        ("\\! 1\nx", "Text area must end with a newline character"),
        ("\\! 1\n\\D0\n", "Text area must have at least one column"),
        (
            "\\! 1\nx\n",
            "Text area: No font selected at start of text area at line 2",
        ),
        (
            "\\! 1\n\n\\Q\n",
            "Text area: Bad escape sequence (\\Q) at line 3",
        ),
        (
            "\\! 1\n\\AX\n",
            "Text area: Bad \\A code X (must be L, R, C or D) at line 2",
        ),
        (
            "\\! 1\n\\D1/\\D1\n",
            "Text area: More than one \\D command at line 2",
        ),
        (
            "\\! 1\n\\L\n",
            "Text area: Bad number or missing terminator in \\L at line 2",
        ),
        (
            "\\! 1\n\\F 0 A\n",
            "Text area: Unexpected character in \\F command at line 2",
        ),
    ] {
        assert_eq!(columns(text), Err(error.to_owned()), "{text:?}");
    }
    // Anything that ends early is an error and not a crash.
    let long = fs::read(input("cols,fff")).unwrap();
    for end in 0..long.len() {
        let _ = check(&[&long[..end], b"\n"].concat());
    }
}

#[test]
fn stage4_jpegs_are_drawn() {
    let Contents::Picture(mut picture) = read_file(&input("d72,c85")).unwrap() else {
        panic!("not a picture");
    };
    let document = |object| DrawDocument {
        bbox: DrawBBox {
            x0: 0,
            y0: 0,
            x1: 25600,
            y1: 12800,
        },
        objects: vec![object],
        ..reference(1)
    };
    let draw = |object: &DrawObject| {
        let document = document(object.clone());
        let view = ViewTransform::fit_bounds(document.bbox.to_kurbo_rect(), 80, 40, 0.0);
        render_document_to_pixmap(&document, 80, 40, [255; 4], view).unwrap()
    };
    let expected = image::open_rgb(&input("d72,c85"));
    let drawing = draw(&picture);
    for (x, y) in [(2, 2), (37, 3), (20, 10), (3, 17), (36, 16)] {
        let pixel = drawing.pixel(2 * x + 1, 2 * y + 1).unwrap();
        let wanted = expected[(y * 40 + x) as usize];
        let ours: [u8; 3] = [pixel.red(), pixel.green(), pixel.blue()];
        for (ours, wanted) in ours.into_iter().zip(wanted) {
            assert!(ours.abs_diff(wanted) < 24, "{x},{y}: {pixel:?} {wanted:?}");
        }
    }

    // One that is damaged is drawn as an error, and a data length that is too long is safe.
    let DrawObject::Raw { payload, .. } = &mut picture else {
        panic!("not a JPEG");
    };
    payload[56..60].copy_from_slice(&u32::MAX.to_le_bytes());
    draw(&picture);
    let DrawObject::Raw { payload, .. } = &mut picture else {
        panic!("not a JPEG");
    };
    payload[60..].fill(0);
    assert_ne!(draw(&picture).data(), drawing.data());
}

/// The pixels of a JPEG, decoded apart from the port.
mod image {
    use std::path::Path;

    pub fn open_rgb(path: &Path) -> Vec<[u8; 3]> {
        let bytes = std::fs::read(path).unwrap();
        let picture = ::image::load_from_memory_with_format(&bytes, ::image::ImageFormat::Jpeg);
        picture.unwrap().into_rgb8().pixels().map(|p| p.0).collect()
    }
}

/// Runs the app without a window.
struct Driver {
    app: PlingDrawApp,
    ctx: egui::Context,
    time: f64,
}

impl Driver {
    fn new() -> Self {
        let mut driver = Self {
            app: PlingDrawApp::default(),
            ctx: egui::Context::default(),
            time: 0.0,
        };
        driver.frame(NONE, vec![], &[]);
        driver.frame(NONE, vec![], &[]);
        driver
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>, dropped: &[&str]) {
        self.time += 0.05;
        let files = dropped.iter().map(|name| DroppedFile {
            path: Some(input(name)),
            ..Default::default()
        });
        let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(860.0, 500.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(self.time),
            modifiers,
            events,
            dropped_files: files.collect(),
            ..Default::default()
        };
        let _ = self.ctx.run_ui(input, |ui| self.app.show(ui));
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(modifiers, vec![event], &[]);
    }

    fn wait_for(&mut self, done: impl Fn(&PlingDrawApp) -> bool) {
        let start = Instant::now();
        while !done(&self.app) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "nothing happened"
            );
            std::thread::sleep(Duration::from_millis(1));
            self.frame(NONE, vec![], &[]);
        }
    }

    fn corner(&self) -> Coord {
        let DrawObject::Raw { bbox, .. } = self.app.objects().last().unwrap() else {
            panic!("not a picture");
        };
        let bbox = bbox.unwrap();
        (bbox.x0, bbox.y0)
    }
}

#[test]
fn stage4_shift_f2_inserts_and_f2_opens() {
    let mut driver = Driver::new();
    driver
        .app
        .set_ask_what_to_insert(|_| Ok(Some(input("spr,ff9"))));
    driver
        .app
        .set_ask_what_to_open(|_| Ok(Some(input("sign,aff"))));
    driver.key(Key::F2, NONE);
    driver.wait_for(|app| app.objects().len() > 1);
    assert!(!driver.app.can_undo() && !driver.app.is_modified());
    let before = driver.app.objects().len();
    driver.key(Key::Num0, Modifiers::CTRL);
    driver.key(Key::F2, Modifiers::SHIFT);
    driver.wait_for(|app| app.objects().len() > before);
    assert_eq!(driver.app.objects().len(), before + 1);
    // The bottom of the sheet is out of sight, where `!Draw` would put it.
    let view = driver.app.view();
    let corner = view.to_drawing(0.0, f64::from(view.window().height));
    assert!(corner.1 > 0);
    assert_eq!(driver.corner(), corner);
    assert!(driver.app.can_undo() && driver.app.is_modified());
}

/// In `!Draw` the drawing takes the name of the file.
#[test]
fn stage4_saving_does_not_replace_a_file_that_was_inserted() {
    let folder = Folder::new("insert-save");
    let original = fs::read(input("sign,aff")).unwrap();
    let inserted = folder.file("inserted.aff", &original);
    let saved = folder.0.join("saved.aff");
    let mut driver = Driver::new();
    let answer = saved.clone();
    driver
        .app
        .set_ask_where_to_save(move |_| Ok(Some(answer.clone())));
    driver
        .app
        .insert_files(std::slice::from_ref(&inserted), None);
    driver.key(Key::S, Modifiers::CTRL);
    driver.wait_for(|app| !app.is_modified());
    assert!(saved.exists());
    assert_eq!(fs::read(&inserted).unwrap(), original);
}

#[test]
fn stage4_an_answer_for_another_drawing_is_not_inserted() {
    let mut driver = Driver::new();
    driver
        .app
        .set_ask_what_to_insert(|_| Ok(Some(input("spr,ff9"))));
    driver.key(Key::F2, Modifiers::SHIFT);
    // The answer may already have arrived, which this removes again.
    driver.app.new_drawing();
    std::thread::sleep(Duration::from_millis(50));
    driver.frame(NONE, vec![], &[]);
    assert!(driver.app.objects().is_empty());
}

#[test]
fn stage4_dropped_files_go_to_the_pointer() {
    let mut driver = Driver::new();
    let position = Pos2::new(200.0, 300.0);
    driver.frame(NONE, vec![], &["spr,ff9"]);
    assert!(
        driver.app.objects().is_empty(),
        "the place is not known yet"
    );
    driver.frame(NONE, vec![Event::PointerMoved(position)], &[]);
    assert_eq!(driver.app.objects().len(), 1);
    let first = driver.corner();
    assert_ne!(first, (0, 0));

    // This one goes to the pointer too, although the first is selected.
    let elsewhere = Event::PointerMoved(Pos2::new(400.0, 200.0));
    driver.frame(NONE, vec![elsewhere.clone()], &["d72,c85"]);
    assert_eq!(driver.app.objects().len(), 2);
    assert_ne!(driver.corner(), first);

    driver.app.new_drawing();
    driver.frame(NONE, vec![elsewhere], &["spr,ff9", "d72,c85"]);
    assert_eq!(driver.app.objects().len(), 2);
    assert!(driver.corner().0 > first.0 && driver.corner().1 > first.1);

    // The pointer may not move at all.
    let mut driver = Driver::new();
    driver.frame(NONE, vec![], &["spr,ff9"]);
    for _ in 0..12 {
        driver.frame(NONE, vec![], &[]);
    }
    assert_eq!(driver.app.objects().len(), 1);
}

#[test]
fn stage4_inserting_completes_the_line_being_typed() {
    let mut driver = Driver::new();
    driver.key(Key::F7, Modifiers::CTRL);
    let at = Pos2::new(200.0, 300.0);
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: NONE,
        };
        driver.frame(NONE, vec![Event::PointerMoved(at), event], &[]);
    }
    driver.frame(NONE, vec![Event::Text("typed".into())], &[]);
    assert!(!driver.app.text_entry().is_empty());
    let tool = driver.app.tool();
    insert(&mut driver.app, "spr,ff9", (0, 0));
    assert!(driver.app.text_entry().is_empty());
    assert_eq!((driver.app.objects().len(), driver.app.tool()), (2, tool));
    let typed = |app: &PlingDrawApp| matches!(app.objects(), [DrawObject::Text(t), ..] if t.text == "typed");
    assert!(typed(&driver.app));
    // They are two steps.
    driver.app.undo();
    assert!(typed(&driver.app) && driver.app.objects().len() == 1);
    driver.app.undo();
    assert!(driver.app.objects().is_empty());

    // A line that was typed first means that the drawing is not empty.
    let mut driver = Driver::new();
    driver.key(Key::F7, Modifiers::CTRL);
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: NONE,
        };
        driver.frame(NONE, vec![Event::PointerMoved(at), event], &[]);
    }
    driver.frame(NONE, vec![Event::Text("typed".into())], &[]);
    insert(&mut driver.app, "sign,aff", (0, 0));
    assert!(typed(&driver.app) && driver.app.is_modified());
}
