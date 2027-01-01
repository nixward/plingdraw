//! Stage 4 Verification Tests:
//! - Saving the selection, or the sprites, text area or JPEG in it

use plingdraw::app::PlingDrawApp;
use plingdraw::drawfile::{DrawDocument, DrawObject};
use plingdraw::fonts::DrawingFonts;
use plingdraw::save_part::{PartError, SavedPart};
use plingdraw::selection::Selection;
use plingdraw::sprite::parse_sprite_file;
use std::fs;
use std::path::{Path, PathBuf};

fn file(name: &str) -> PathBuf {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    tests.join(name)
}

/// The objects in some files of a new drawing.
fn inserted(names: &[&str]) -> Vec<DrawObject> {
    let mut app = PlingDrawApp::default();
    for name in names {
        app.insert_files(&[file(&format!("insert/{name}"))], (0, 0), false);
    }
    app.objects().to_vec()
}

fn select(objects: impl IntoIterator<Item = usize>) -> Selection {
    let mut selection = Selection::default();
    for object in objects {
        selection.add(object);
    }
    selection
}

fn contents(
    part: SavedPart,
    objects: &[DrawObject],
    selection: &Selection,
) -> Result<Vec<u8>, PartError> {
    part.contents(objects, selection, &DrawingFonts::new(objects))
}

#[test]
fn stage4_selected_sprites_are_saved_in_one_file() {
    let original = fs::read(file("insert/spr,ff9")).unwrap();
    let sprite = &parse_sprite_file(&original).unwrap()[0];
    let objects = inserted(&["spr,ff9", "one,fff", "spr,ff9"]);
    let saved = contents(SavedPart::Sprites, &objects, &select(0..3)).unwrap();
    assert_eq!(saved[4..8], 16u32.to_le_bytes(), "where the first one is");
    let end = saved.len() as u32 + 4;
    assert_eq!(saved[8..12], end.to_le_bytes(), "where the free space is");
    assert_eq!(
        parse_sprite_file(&saved).unwrap(),
        [sprite.clone(), sprite.clone()]
    );

    let none = contents(SavedPart::Sprites, &objects, &select([1]));
    assert_eq!(none, Err(PartError::NoSprites));
}

#[test]
fn stage4_turned_sprites_are_saved_as_they_were() {
    let bytes = fs::read(file("data/port_saved.aff")).unwrap();
    let objects = DrawDocument::parse(&bytes).unwrap().objects;
    let turned = |object: &DrawObject| {
        matches!(
            object,
            DrawObject::Raw {
                object_type: 13,
                ..
            }
        )
    };
    let at = objects.iter().position(turned).unwrap();
    let saved = contents(SavedPart::Sprites, &objects, &select([at])).unwrap();
    assert_eq!(parse_sprite_file(&saved).unwrap().len(), 1);
}

#[test]
fn stage4_a_jpeg_is_saved_unchanged() {
    let objects = inserted(&["cm,c85", "d72,c85"]);
    let saved = contents(SavedPart::Jpeg, &objects, &select([1])).unwrap();
    assert!(saved == fs::read(file("insert/d72,c85")).unwrap());
    let both = contents(SavedPart::Jpeg, &objects, &select([0, 1]));
    assert_eq!(both, Err(PartError::ManyJpegs));
}

#[test]
fn stage4_the_source_of_a_text_area_is_saved() {
    let mut objects = inserted(&["many,fff", "one,fff"]);
    objects.insert(1, objects[0].clone());
    let part = SavedPart::TextArea;
    let saved = contents(part, &objects, &select([0])).unwrap();
    assert!(saved.starts_with(b"\\! 1") && !saved.contains(&0));
    // Loading it makes the same text area again.
    let folder = std::env::temp_dir().join(format!("plingdraw-area-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = part.file_name(&folder.join("drawing.aff"));
    fs::write(&path, saved).unwrap();
    let mut app = PlingDrawApp::default();
    app.insert_files(&[path], (0, 0), false);
    fs::remove_dir_all(&folder).unwrap();
    assert!(app.objects() == &objects[..1]);

    let many = contents(part, &objects, &select([0, 1]));
    assert_eq!(many, Err(PartError::ManyTextAreas));
    let none = contents(part, &objects, &select([2]));
    assert_eq!(none, Err(PartError::NoTextArea));
}

#[test]
fn stage4_the_selection_is_saved_with_its_fonts_but_no_settings() {
    let bytes = fs::read(file("data/draw147_arrange_back.aff")).unwrap();
    let document = DrawDocument::parse(&bytes).unwrap();
    let is_text =
        |object: &DrawObject| matches!(object, DrawObject::Text(text) if text.font_id > 0);
    let at = document.objects.iter().position(is_text).unwrap();
    let saved = contents(SavedPart::Selection, &document.objects, &select([at])).unwrap();
    let saved = DrawDocument::parse(&saved).unwrap();
    assert_eq!(saved.objects.len(), 2);
    assert!(matches!(&saved.objects[0], DrawObject::FontTable(fonts) if fonts.len() == 1));
    assert_eq!(saved.objects[1], document.objects[at]);

    let nothing = contents(SavedPart::Selection, &document.objects, &select([]));
    assert_eq!(nothing, Err(PartError::NoSelection));
}

#[test]
fn stage4_parts_are_only_offered_if_they_are_selected() {
    let objects = inserted(&["spr,ff9", "cm,c85", "one,fff"]);
    let offered = |selection| {
        let parts = SavedPart::ALL.into_iter();
        parts
            .filter(|part| part.is_in(&objects, &selection))
            .collect::<Vec<_>>()
    };
    assert_eq!(offered(select([])), []);
    assert_eq!(offered(select([2])), [SavedPart::Selection]);
    let pictures = [SavedPart::Selection, SavedPart::Sprites, SavedPart::Jpeg];
    assert_eq!(offered(select(0..3)), pictures);
}
