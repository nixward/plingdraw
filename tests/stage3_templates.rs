//! Stage 3 Verification Tests:
//! - Window template (`,fec`) parsing

use plingdraw::template::{IconFlags, OsBox, TemplateError, TemplateFile, TemplateFont};
use std::fs;
use std::path::{Path, PathBuf};

const HOSTFS: &str = env!("PLINGDRAW_HOSTFS");
const DRAW_TEMPLATES: &str = "!Boot/RO350Hook/Apps/!Draw/Templates,fec";

/// Offset of the window in [`sample`], after the header, one entry and the end marker.
const RECORD: usize = 16 + 24 + 4;

/// A file with a font and one window: an indirected title, a sprite and a text icon.
fn sample() -> Vec<u8> {
    let words = |out: &mut Vec<u8>, words: &[i32]| {
        out.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    };
    let strings = b"Title\rHi\0Pptr_write;a0-9;r5\r";
    let strings_at = 88 + 2 * 32;
    let size = strings_at + strings.len() as i32;

    let mut out = Vec::new();
    words(&mut out, &[RECORD as i32 + size, 0, 0, 0]);
    words(&mut out, &[RECORD as i32, size, 1]);
    out.extend(b"main\rjunk!!!");
    words(&mut out, &[0]);
    words(&mut out, &[10, 20, 110, 220, 3, -4, -1, 0x12]);
    out.extend([7, 2, 7, 1, 3, 1, 12, 0]);
    words(&mut out, &[0, -200, 100, 0, 0x13d, 0x3000, 1]);
    out.extend([5, 0, 6, 0]);
    words(&mut out, &[strings_at, -1, 6, 2]);
    words(&mut out, &[0, -50, 60, 0, 0x1700_301a]);
    out.extend(b"twelve_chars");
    let text = strings_at + 6;
    words(&mut out, &[0, -90, 60, -50, 0x0107_f165, text, text + 3, 3]);
    out.extend(strings);
    // The font: 12 point by 14 point.
    words(&mut out, &[192, 224]);
    let mut name = b"Trinity.Medium\r".to_vec();
    name.resize(40, 0);
    out.extend(name);
    out
}

#[test]
fn stage3_templates_parse_every_field() {
    let file = TemplateFile::parse(&sample()).unwrap();
    assert_eq!(
        file.fonts,
        [TemplateFont {
            size: (192, 224),
            name: "Trinity.Medium".into()
        }]
    );
    assert!(file.window("missing").is_none());

    let window = file.window("main").unwrap();
    assert_eq!(
        (window.visible.width(), window.visible.height()),
        (100, 200)
    );
    assert_eq!((window.scroll, window.flags), ((3, -4), 0x12));
    assert_eq!(window.colours.title_foreground, 7);
    assert_eq!(window.colours.work_background, 1);
    assert_eq!(window.colours.title_focus, 12);
    assert_eq!(window.work_area.y0, -200);
    assert_eq!((window.work_flags, window.min_size), (0x3000, (5, 6)));
    assert_eq!(window.title.text, "Title");
    assert_eq!(
        (&window.title.validation, window.title.buffer_len),
        (&None, 6)
    );

    let [sprite, text] = &window.icons[..] else {
        panic!("expected two icons");
    };
    assert_eq!(sprite.data.text, "twelve_chars");
    assert!(sprite.flags.has_sprite() && !sprite.flags.has_text());
    assert!(!sprite.flags.is_indirected());
    assert_eq!((sprite.flags.button_type(), sprite.flags.font()), (3, None));
    assert_eq!(
        (sprite.flags.foreground(), sprite.flags.background()),
        (7, 1)
    );

    let bbox = OsBox {
        x0: 0,
        y0: -90,
        x1: 60,
        y1: -50,
    };
    assert_eq!(text.bbox, bbox);
    assert_eq!((text.data.text.as_str(), text.data.buffer_len), ("Hi", 3));
    assert_eq!((text.flags.button_type(), text.flags.group()), (15, 7));
    assert_eq!(text.flags.font(), Some(1));
    assert_eq!(text.data.validation_command('P'), Some("ptr_write"));
    assert_eq!(text.data.validation_command('A'), Some("0-9"));
    assert_eq!(text.data.validation_command('R'), Some("5"));
    assert_eq!(text.data.validation_command('S'), None);
}

#[test]
fn stage3_icon_flags_decode_each_bit() {
    type Check = (u32, fn(IconFlags) -> bool);
    let checks: [Check; 13] = [
        (0, IconFlags::has_text),
        (1, IconFlags::has_sprite),
        (2, IconFlags::has_border),
        (3, IconFlags::centred_x),
        (4, IconFlags::centred_y),
        (5, IconFlags::is_filled),
        (6, IconFlags::has_outline_font),
        (8, IconFlags::is_indirected),
        (9, IconFlags::right_aligned),
        (21, IconFlags::is_selected),
        (22, IconFlags::is_shaded),
        (23, IconFlags::is_deleted),
        (31, |flags| flags.background() == 8),
    ];
    for (bit, check) in checks {
        assert!(check(IconFlags(1 << bit)), "bit {bit}");
        assert!(!check(IconFlags(!(1 << bit))), "not bit {bit}");
    }
}

#[test]
fn stage3_templates_reject_damaged_files() {
    let good = sample();
    // The font list is the only part that can be cut short unnoticed.
    let fonts = good.len() - 48;
    for len in 0..fonts {
        assert!(TemplateFile::parse(&good[..len]).is_err(), "length {len}");
    }

    let patched = |at: usize, word: u32| {
        let mut bytes = good.clone();
        bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        TemplateFile::parse(&bytes)
    };
    assert_eq!(patched(24, 2), Err(TemplateError::UnknownType(2)));
    for at in [0, 16, 20, RECORD + 72, RECORD + 84, RECORD + 88 + 32 + 20] {
        assert!(
            matches!(
                patched(at, 0x7fff_ffff),
                Err(TemplateError::Truncated { .. })
            ),
            "word at {at}"
        );
    }
}

#[test]
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
fn stage3_templates_decode_the_shipped_file() {
    let bytes = fs::read(Path::new(HOSTFS).join(DRAW_TEMPLATES)).unwrap();
    let file = TemplateFile::parse(&bytes).unwrap();
    let summary: Vec<_> = file
        .windows
        .iter()
        .map(|w| (w.name.as_str(), w.title.text.as_str(), w.icons.len()))
        .collect();
    assert_eq!(
        summary,
        [
            ("choices", "Draw choices", 28),
            ("close", "Draw", 4),
            ("dboxfile_db", "File", 3),
            ("fileInfo", "About this file", 8),
            ("magnifier", "Magnifier", 7),
            ("NumPoint", "New coordinates", 9),
            ("pane", "<Untitled>", 9),
            ("paper", "<Untitled>", 7),
            ("printerInfo", "Print", 5),
            ("progInfo", "About this program", 10),
            ("quit", "Draw", 3),
            ("text", "Text", 2),
            ("xfer_send", "Save as", 7),
        ]
    );
    assert!(file.fonts.is_empty());

    // The text dialog: a default action button and a writable field.
    let text = file.window("text").unwrap();
    assert_eq!((text.visible.width(), text.visible.height()), (478, 84));
    assert_eq!(text.icons[0].data.text, "OK");
    assert_eq!(text.icons[0].data.validation_command('R'), Some("6,3"));
    assert_eq!(text.icons[1].flags.button_type(), 15);
    assert_eq!(text.icons[1].data.buffer_len, 255);

    // The toolbox, from top to bottom.
    let mut tools = file.window("pane").unwrap().icons.clone();
    tools.sort_by_key(|icon| -icon.bbox.y1);
    let sprites: Vec<_> = tools
        .iter()
        .map(|icon| icon.data.validation_command('S').unwrap())
        .collect();
    assert_eq!(
        sprites,
        [
            "tb_line_o,ptb_line_o",
            "tb_line_c,ptb_line_c",
            "tb_curv_o,ptb_curv_o",
            "tb_curv_c,ptb_curv_c",
            "tb_move,ptb_move",
            "tb_elli,ptb_elli",
            "tb_rect,ptb_rect",
            "tb_text,ptb_text",
            "tb_select,ptb_select",
        ]
    );

    // Overlay colours are kept as the backgrounds of unused icons.
    let paper = file.window("paper").unwrap();
    let colours: Vec<_> = paper
        .icons
        .iter()
        .map(|icon| (icon.data.text.as_str(), icon.flags.background()))
        .collect();
    assert_eq!(
        colours,
        [
            ("skeletoncol", 2),
            ("endpointcol", 15),
            ("beziercol", 14),
            ("highlightco", 11),
            ("gridcol", 8),
            ("bboxcol", 11),
            ("papermargin", 1),
        ]
    );
}

fn template_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => template_files(&entry.path(), found),
            Ok(_) if entry.path().to_string_lossy().ends_with(",fec") => found.push(entry.path()),
            _ => {}
        }
    }
}

#[test]
fn stage3_every_template_file_on_the_disc_parses() {
    let mut files = Vec::new();
    template_files(Path::new(HOSTFS), &mut files);
    for path in files {
        let file = TemplateFile::parse(&fs::read(&path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(!file.windows.is_empty(), "{}", path.display());
        for icon in file.windows.iter().flat_map(|window| &window.icons) {
            if let Some(font) = icon.flags.font() {
                let known = 1..=file.fonts.len();
                assert!(known.contains(&font.into()), "{}", path.display());
            }
        }
    }
}
