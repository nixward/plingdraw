//! Stage 3 Verification Tests:
//! - Cut, Copy and Paste, compared with the same commands in `!Draw` 1.47
//!
//! The session in RPCEmu copied text and a group from `data/draw147_clipboard_source.aff`
//! into another drawing, twice, giving `_paste.aff` both times. It cut them again, giving
//! `_cut.aff`, pasted them into an empty drawing, giving `_paste_empty.aff`, and replaced
//! everything there with the system font text, giving `_paste_over_all.aff`.

use plingdraw::clipboard::{copy, cut, paste};
use plingdraw::drawfile::*;
use plingdraw::selection::Selection;

macro_rules! file {
    ($name:literal) => {
        load(include_bytes!(concat!(
            "data/draw147_clipboard_",
            $name,
            ".aff"
        )))
    };
}

/// Before this are the tables and options, which cannot be selected.
const FIRST: usize = 3;
/// Where the pointer was, in Draw units.
const POINTER: (i32, i32) = (77_312, 79_872);

fn load(bytes: &[u8]) -> Vec<DrawObject> {
    DrawDocument::parse(bytes).unwrap().objects
}

fn select(objects: impl IntoIterator<Item = usize>) -> Selection {
    let mut selection = Selection::default();
    objects.into_iter().for_each(|i| selection.add(i));
    selection
}

/// The Homerton text and the group.
fn copied() -> DrawDocument {
    copy(&file!("source"), &select([FIRST, 7])).unwrap()
}

/// Replaces font numbers with names, because `!Draw` numbers fonts across all drawings.
fn font_names(doc: &[DrawObject]) -> Vec<String> {
    fn visit(objects: &[DrawObject], fonts: &[FontEntry], names: &mut Vec<String>) {
        for object in objects {
            match object {
                DrawObject::Text(text) => names.push(
                    fonts
                        .iter()
                        .find(|f| f.id == text.font_id)
                        .map_or("system".into(), |f| f.name.clone()),
                ),
                DrawObject::Group(group) => visit(&group.children, fonts, names),
                _ => {}
            }
        }
    }
    let mut names = Vec::new();
    visit(doc, fonts(doc), &mut names);
    names
}

fn fonts(doc: &[DrawObject]) -> &[FontEntry] {
    match &doc[0] {
        DrawObject::FontTable(fonts) => fonts,
        _ => &[],
    }
}

/// Compares the objects exactly, with fonts by name.
fn assert_same(ours: &[DrawObject], draw: &[DrawObject]) {
    fn without_fonts(objects: &[DrawObject]) -> Vec<DrawObject> {
        let mut objects = objects.to_vec();
        for object in &mut objects {
            match object {
                DrawObject::Text(text) => text.font_id = 0,
                DrawObject::Group(group) => group.children = without_fonts(&group.children),
                _ => {}
            }
        }
        objects
    }
    let drawable = |doc: &[DrawObject]| {
        let table = |object: &&DrawObject| {
            !matches!(
                object,
                DrawObject::FontTable(_)
                    | DrawObject::Options(_)
                    | DrawObject::Raw {
                        object_type: 17,
                        ..
                    }
            )
        };
        without_fonts(&doc.iter().filter(table).cloned().collect::<Vec<_>>())
    };
    assert_eq!(drawable(ours), drawable(draw));
    assert_eq!(font_names(ours), font_names(draw));
}

#[test]
fn stage3_copy_holds_the_selection_and_the_fonts_it_uses() {
    let source = file!("source");
    let clipboard = copied();
    let font = FontEntry {
        id: 2,
        name: "Homerton.Bold".into(),
    };
    assert_eq!(clipboard.objects[0], DrawObject::FontTable(vec![font]));
    assert_eq!(clipboard.objects[1], source[FIRST]);
    assert_eq!(clipboard.objects[2], source[7]);
    assert_eq!(clipboard.objects.len(), 3);
    // The text is furthest left, and the triangle in the group is lowest.
    assert_eq!((clipboard.bbox.x0, clipboard.bbox.y0), (40_179, 60_000));
    // It can be given to other programs.
    assert_eq!(
        DrawDocument::parse(&clipboard.to_bytes()).unwrap(),
        clipboard
    );

    // The system font is not in the table.
    let system = copy(&source, &select([6])).unwrap();
    assert_eq!(system.objects, source[6..7]);
    assert_eq!(copy(&source, &Selection::default()), None);
}

#[test]
fn stage3_paste_at_the_pointer_matches_draw() {
    let (mut doc, mut selection) = (file!("cut"), Selection::default());
    paste(&mut doc, &mut selection, &copied(), POINTER);
    assert_same(&doc, &file!("paste"));
    assert_eq!(selection, select([5, 6]));
    // The new font does not take the number of the one already there.
    let ids: Vec<_> = fonts(&doc).iter().map(|f| f.id).collect();
    assert_eq!(ids, [3, 1]);
}

#[test]
fn stage3_paste_replaces_the_selection_like_draw() {
    let (mut doc, mut selection) = (file!("paste"), select([5, 6]));
    paste(&mut doc, &mut selection, &copied(), (0, 0));
    assert_eq!(doc, file!("paste"));
    assert_eq!(selection, select([5, 6]));
}

#[test]
fn stage3_cut_matches_draw() {
    let (mut doc, mut selection) = (file!("paste"), select([5, 6]));
    let copied = copy(&doc, &selection);
    assert_eq!(cut(&mut doc, &mut selection), copied);
    assert_same(&doc, &file!("cut"));
    assert!(selection.is_empty());

    assert_eq!(cut(&mut doc, &mut selection), None);
    assert_same(&doc, &file!("cut"));
}

#[test]
fn stage3_paste_into_an_empty_drawing_keeps_the_position() {
    let clipboard = copy(&file!("paste"), &select([5, 6])).unwrap();
    let mut doc = vec![DrawObject::Options(OptionsObject::default())];
    let mut selection = Selection::default();
    paste(&mut doc, &mut selection, &clipboard, (0, 0));
    assert_same(&doc, &file!("paste_empty"));
    // The font table went in first, so everything else moved up.
    assert!(matches!(doc[0], DrawObject::FontTable(_)));
    assert_eq!(selection, select([2, 3]));
}

/// A quirk, listed in `docs/quirks.md`.
#[test]
fn stage3_paste_over_everything_ignores_the_selection_like_draw() {
    let clipboard = copy(&file!("source"), &select([6])).unwrap();
    let (mut doc, mut selection) = (file!("paste_empty"), select([3, 4]));
    paste(&mut doc, &mut selection, &clipboard, POINTER);
    assert_same(&doc, &file!("paste_over_all"));
}

#[test]
fn stage3_paste_replaces_the_selection_when_it_adds_the_font_table() {
    let line = file!("cut").pop().unwrap();
    let mut doc = vec![line.clone(), line.clone()];
    let mut selection = select([1]);
    paste(&mut doc, &mut selection, &copied(), (0, 0));
    assert_eq!(doc.len(), 4);
    assert_eq!(doc[1], line);
    assert_eq!(selection, select([2, 3]));
    let bbox = copy(&doc, &selection).unwrap().bbox;
    assert_eq!((bbox.x0, bbox.y0), (30_000, 20_000));
}

#[test]
fn stage3_paste_finds_fonts_by_name_in_any_case() {
    let mut doc = file!("cut");
    doc[0] = DrawObject::FontTable(vec![FontEntry {
        id: 9,
        name: "homerton.bold".into(),
    }]);
    let mut selection = Selection::default();
    paste(&mut doc, &mut selection, &copied(), POINTER);
    assert_eq!(fonts(&doc).len(), 1);
    let DrawObject::Text(text) = &doc[5] else {
        panic!("not text");
    };
    assert_eq!(text.font_id, 9);
}

#[test]
fn stage3_pasting_nothing_changes_nothing() {
    let mut clipboard = copied();
    clipboard.objects.truncate(1);
    let (mut doc, mut selection) = (file!("paste"), select([5]));
    paste(&mut doc, &mut selection, &clipboard, POINTER);
    assert_eq!(doc, file!("paste"));
    assert_eq!(selection, select([5]));
}

/// The same font has number 1 in the drawing copied from, and 9 in the one pasted into.
#[test]
fn stage3_text_in_a_tagged_object_keeps_its_font_when_pasted() {
    let tagged = |font_id: u8| {
        let area = [0_i32, 0, 9000, 9000];
        let text = [-1, 0, font_id.into(), 6400, 6400, 0, 0];
        let mut words = area.to_vec();
        words.extend([0x1234, 1, 8 + 16 + 28 + 4]);
        words.extend(area);
        words.extend(text);
        let mut payload: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        payload.extend(b"abc\0data for the tag");
        DrawObject::Raw {
            object_type: 7,
            bbox: Some(DrawBBox {
                x0: 0,
                y0: 0,
                x1: 9000,
                y1: 9000,
            }),
            payload: payload.into(),
        }
    };
    let table = |id| {
        DrawObject::FontTable(vec![FontEntry {
            id,
            name: "Homerton.Bold".into(),
        }])
    };
    let clipboard = copy(&[table(1), tagged(1)], &select([1])).unwrap();
    assert_eq!(clipboard.objects, [table(1), tagged(1)]);
    let (mut doc, mut selection) = (vec![table(9)], Selection::default());
    paste(&mut doc, &mut selection, &clipboard, (0, 0));
    assert_eq!(doc, [table(9), tagged(9)]);
}

#[test]
fn stage3_pasting_something_very_far_away_does_not_overflow() {
    let mut clipboard = copied();
    for object in &mut clipboard.objects {
        if let DrawObject::Text(text) = object {
            text.bbox.x0 = i32::MIN;
        }
    }
    let (mut doc, mut selection) = (file!("source"), Selection::default());
    let count = doc.len();
    paste(&mut doc, &mut selection, &clipboard, POINTER);
    assert_eq!(doc.len(), count + 2);
}
