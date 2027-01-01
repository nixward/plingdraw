//! Stage 5: files with numbers changed at random never stop the app, or keep it busy for ever.
//!
//! The same files are made each time. To try others for longer:
//!
//! ```text
//! PLINGDRAW_FUZZ_SECONDS=60 PLINGDRAW_FUZZ_SEED=$RANDOM cargo test --release --test stage5_damaged_files
//! ```
//!
//! Numbers that are too large to add up only stop it in a debug build, or with
//! `RUSTFLAGS="-C overflow-checks"`.

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::DrawDocument;
use plingdraw::export::Format;
use plingdraw::fonts::DrawingFonts;
use plingdraw::style::StyleChange;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Files that are always tried, on each thread. A third of this missed the dashes of 0 that once stopped the app.
const FILES: usize = 75;
const THREADS: u64 = 8;
/// One file should take far less than this, even on a slow computer.
const TOO_LONG: Duration = Duration::from_secs(30);
/// Memory in use that means something has gone wrong, in bytes.
const TOO_MUCH: usize = 4 << 30;

/// A xorshift generator, so that no library is needed.
struct Random(u64);

impl Random {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) % end.max(1)
    }

    /// Changes up to four words or bytes after the header of a file.
    fn damage(&mut self, file: &mut [u8]) {
        for _ in 0..=self.below(4) {
            let word = match self.below(7) {
                0 => 0,
                1 => u32::MAX,
                2 => i32::MAX as u32,
                3 => i32::MIN as u32,
                4 => self.below(300) as u32,
                5 => 1 << self.below(32),
                _ => self.below(1 << 32) as u32,
            };
            let at = 40 + self.below((file.len() as u64 - 40) / 4) as usize * 4;
            if self.below(4) == 0 {
                file[at + self.below(4) as usize] = word as u8;
            } else {
                file[at..at + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
    }
}

/// Opens a file, changes everything in it, moves it, undoes that, and saves.
fn use_app(file: &Path) {
    let ctx = Context::default();
    let mut app = PlingDrawApp::new(Some(file));
    let mut time = 0.0;
    let mut frame = |app: &mut PlingDrawApp, events: Vec<Event>| {
        time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(860.0, 500.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| app.show(ui));
    };
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![key(Key::A)]);
    app.change_style(&[StyleChange::LineWidth(1280)]);
    let (from, to) = (Pos2::new(430.0, 250.0), Pos2::new(470.0, 280.0));
    frame(
        &mut app,
        vec![Event::PointerMoved(from), button(from, true)],
    );
    frame(&mut app, vec![Event::PointerMoved(to)]);
    frame(&mut app, vec![button(to, false)]);
    frame(&mut app, vec![key(Key::Z)]);
    assert!(app.save_file(&file.with_extension("saved")));
}

fn number(variable: &str) -> Option<u64> {
    std::env::var(variable).ok()?.parse().ok()
}

fn memory() -> usize {
    let pages = fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let resident = pages
        .split(' ')
        .nth(1)
        .and_then(|n| n.parse::<usize>().ok());
    resident.unwrap_or(0) * 4096
}

#[test]
fn stage5_damaged_files_do_not_stop_the_app() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut paths: Vec<PathBuf> = fs::read_dir(data)
        .unwrap()
        .map(|file| file.unwrap().path())
        .collect();
    paths.sort();
    let files: Vec<Vec<u8>> = paths.iter().map(|path| fs::read(path).unwrap()).collect();
    // Large ones are slow, and have the same kinds of object.
    let files: Vec<_> = files.iter().filter(|file| file.len() < 40_000).collect();
    assert!(files.len() > 40);

    let seed = number("PLINGDRAW_FUZZ_SEED").unwrap_or(1);
    let time = number("PLINGDRAW_FUZZ_SECONDS").map(Duration::from_secs);
    let start = Instant::now();
    // What each thread is doing, and since when.
    let busy: Vec<Mutex<Option<(PathBuf, Instant)>>> =
        (0..THREADS).map(|_| Mutex::new(None)).collect();
    let try_files = |thread: u64| {
        let mut random = Random((seed * THREADS + thread + 1) * 0x9E37_79B9);
        let name = format!("damaged-{seed}-{thread}.aff");
        // If this fails, the file stays there.
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let mut opened = 0;
        while time.map_or(opened < FILES, |time| start.elapsed() < time) {
            let mut file = files[random.below(files.len() as u64) as usize].clone();
            random.damage(&mut file);
            let Ok(drawing) = DrawDocument::parse(&file) else {
                continue;
            };
            opened += 1;
            fs::write(&path, &file).unwrap();
            *busy[thread as usize].lock().unwrap() = Some((path.clone(), Instant::now()));
            let tried = catch_unwind(AssertUnwindSafe(|| {
                use_app(&path);
                let fonts = DrawingFonts::new(&drawing.objects);
                for format in [Format::Svg, Format::Pdf, Format::Eps] {
                    let _ = format.export(&drawing.objects, &fonts);
                }
            }));
            *busy[thread as usize].lock().unwrap() = None;
            if let Err(error) = tried {
                eprintln!("The file is {}", path.display());
                resume_unwind(error);
            }
        }
        let _ = fs::remove_file(path.with_extension("saved"));
        let _ = fs::remove_file(path);
        opened
    };

    let opened: usize = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|thread| scope.spawn(move || try_files(thread)))
            .collect();
        // A thread cannot be stopped, so the whole test is.
        while !threads
            .iter()
            .all(std::thread::ScopedJoinHandle::is_finished)
        {
            std::thread::sleep(Duration::from_millis(50));
            let too_much = memory() > TOO_MUCH;
            for file in &busy {
                let file = file.lock().unwrap().clone();
                if let Some((path, since)) = file
                    && (too_much || since.elapsed() > TOO_LONG)
                {
                    let (path, taken) = (path.display(), since.elapsed());
                    eprintln!("{path} took {taken:?}. Too much memory in use: {too_much}");
                }
            }
            let is_stuck = |(_, since): &(PathBuf, Instant)| since.elapsed() > TOO_LONG;
            if too_much
                || busy
                    .iter()
                    .any(|f| f.lock().unwrap().as_ref().is_some_and(is_stuck))
            {
                std::process::exit(1);
            }
        }
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap_or_else(|error| resume_unwind(error)))
            .sum()
    });
    assert!(
        opened
            >= if time.is_some() {
                1
            } else {
                FILES * THREADS as usize
            }
    );
}
