//! Stage 3 Verification Tests:
//! - Acorn sprite (`,ff9`) parsing

use plingdraw::drawfile::{DrawDocument, DrawObject};
use plingdraw::sprite::{MaskFormat, Sprite, SpriteError, SpriteMode, parse_sprite_file};
use std::path::{Path, PathBuf};

const HOSTFS: &str = "/home/nick/RPCEmu/machines/New Machine/hostfs";
const DRAW_DIR: &str = "!Boot/RO350Hook/Apps/!Draw";
const DRAW_TUTOR_DIR: &str = "Documents/UserGuide/DrawTutor";

/// Reads a file from the RISC OS disc, or `None` on machines without it.
fn hostfs(dir: &str, file: &str) -> Option<Vec<u8>> {
    std::fs::read(Path::new(HOSTFS).join(dir).join(file)).ok()
}

/// Header fields and data for building test sprites.
#[derive(Clone, Default)]
struct Spec {
    mode: u32,
    words: u32,
    rows: u32,
    first_bit: u32,
    last_bit: u32,
    palette: Vec<u32>,
    image: Vec<u8>,
    mask: Vec<u8>,
}

impl Spec {
    fn build(&self) -> Vec<u8> {
        let image_offset = 44 + self.palette.len() as u32 * 8;
        let mask_offset = if self.mask.is_empty() {
            image_offset
        } else {
            image_offset + self.image.len() as u32
        };
        let size = image_offset + (self.image.len() + self.mask.len()) as u32;

        let mut out = size.to_le_bytes().to_vec();
        out.extend_from_slice(b"test\0\0\0\0\0\0\0\0");
        for field in [
            self.words - 1,
            self.rows - 1,
            self.first_bit,
            self.last_bit,
            image_offset,
            mask_offset,
            self.mode,
        ] {
            out.extend(field.to_le_bytes());
        }
        for colour in &self.palette {
            out.extend(colour.to_le_bytes());
            out.extend(colour.to_le_bytes());
        }
        out.extend_from_slice(&self.image);
        out.extend_from_slice(&self.mask);
        out
    }

    fn parse(&self) -> Result<Sprite, SpriteError> {
        Sprite::parse(&self.build())
    }
}

/// A RISC OS 3.5 mode word at 90 dpi.
fn mode_word(kind: u32) -> u32 {
    kind << 27 | 90 << 14 | 90 << 1 | 1
}

#[test]
fn stage3_mode_words_describe_the_pixel_format() {
    let mode = |word| SpriteMode::from_word(word).unwrap();
    let expect = |bits_per_pixel, dpi, mask| SpriteMode {
        bits_per_pixel,
        dpi,
        mask,
    };
    assert_eq!(mode(12), expect(4, (90, 45), MaskFormat::LikeImage));
    // Odd mode numbers must not be mistaken for mode words.
    assert_eq!(mode(27), expect(4, (90, 90), MaskFormat::LikeImage));
    assert_eq!(mode(0x301680b5), expect(32, (90, 90), MaskFormat::Binary));
    assert_eq!(mode(0x881680b5), expect(1, (90, 90), MaskFormat::Alpha));
    // Teletext, a pointer, JPEG, and a RISC OS 5 mode word.
    for word in [7, 0x1680b4, mode_word(9), 0x78600051] {
        assert_eq!(
            SpriteMode::from_word(word),
            Err(SpriteError::UnsupportedMode(word))
        );
    }
}

#[test]
fn stage3_malformed_sprites_are_rejected() {
    let good = Spec {
        mode: 27,
        words: 1,
        rows: 2,
        last_bit: 31,
        image: vec![0; 8],
        ..Spec::default()
    };
    let bytes = good.build();
    assert_eq!(good.parse().map(|s| (s.width, s.height)), Ok((8, 2)));

    for len in 0..bytes.len() {
        assert!(Sprite::parse(&bytes[..len]).is_err(), "length {len}");
    }
    // Every header word except the name, set to extreme values, must fail cleanly.
    for field in [0, 16, 20, 24, 28, 32, 36, 40] {
        for value in [u32::MAX, 0x7FFF_FFFF] {
            let mut bad = bytes.clone();
            bad[field..field + 4].copy_from_slice(&value.to_le_bytes());
            assert!(Sprite::parse(&bad).is_err(), "field {field} = {value:#x}");
        }
    }
    let split_pixel = Spec {
        last_bit: 29,
        ..good
    };
    assert!(matches!(
        split_pixel.parse(),
        Err(SpriteError::InvalidRowBounds { .. })
    ));
}

#[test]
fn stage3_sprite_file_uses_the_stored_first_offset() {
    let sprite = Spec {
        mode: 27,
        words: 1,
        rows: 1,
        last_bit: 31,
        image: vec![0; 4],
        ..Spec::default()
    }
    .build();
    // Two sprites after an 8-byte extension area.
    let mut file = Vec::new();
    for word in [2, 24, 24 + 2 * sprite.len() as u32, 0, 0] {
        file.extend(u32::to_le_bytes(word));
    }
    file.extend([sprite.clone(), sprite].concat());
    assert_eq!(parse_sprite_file(&file).unwrap().len(), 2);

    file[4..8].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(parse_sprite_file(&file), Err(SpriteError::InvalidOffset(0)));
}

#[test]
fn stage3_draw_sprite_files_have_the_documented_contents() {
    let Some(bytes) = hostfs(DRAW_DIR, "Sprites,ff9") else {
        return;
    };
    let sprites = parse_sprite_file(&bytes).unwrap();
    assert_eq!(sprites.len(), 24);
    let summary = |name: &str| {
        let s = sprites.iter().find(|s| s.name == name).unwrap();
        (s.width, s.height, s.palette.len(), s.has_mask())
    };
    assert_eq!(summary("crosshairs"), (17, 17, 0, false));
    assert_eq!(summary("pat1"), (100, 10, 0, true));
    for tool in [
        "line_o", "line_c", "curv_o", "curv_c", "move", "elli", "text",
    ] {
        for prefix in ["tb", "ptb"] {
            assert_eq!(summary(&format!("{prefix}_{tool}")), (32, 26, 16, false));
        }
    }
    assert_eq!(summary("tb_rect"), (32, 26, 0, false));
    assert_eq!(summary("tb_select"), (32, 30, 0, false));

    let icons = parse_sprite_file(&hostfs(DRAW_DIR, "!Sprites,ff9").unwrap()).unwrap();
    let names: Vec<_> = icons.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["!draw", "file_aff", "sm!draw", "small_aff"]);
}

#[test]
fn stage3_sprites_in_drawfiles_match_the_standalone_files() {
    fn collect(objects: &[DrawObject], found: &mut Vec<Sprite>) {
        for object in objects {
            match object {
                DrawObject::Group(group) => collect(&group.children, found),
                DrawObject::Raw {
                    object_type: 5,
                    payload,
                    ..
                } => found.push(Sprite::parse(&payload[16..]).unwrap()),
                _ => {}
            }
        }
    }
    let Some(map) = hostfs(DRAW_TUTOR_DIR, "Map,aff") else {
        return;
    };
    let mut embedded = Vec::new();
    collect(&DrawDocument::parse(&map).unwrap().objects, &mut embedded);

    let standalone: Vec<_> = ["Horse,ff9", "LakeView,ff9"]
        .iter()
        .flat_map(|file| parse_sprite_file(&hostfs(DRAW_TUTOR_DIR, file).unwrap()).unwrap())
        .collect();
    assert_eq!(embedded, standalone);
    let sizes: Vec<_> = embedded.iter().map(|s| (s.width, s.height)).collect();
    assert_eq!(sizes, [(400, 560), (542, 398)]);
}

/// Every sprite file on the RISC OS disc.
fn all_sprite_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&path, found);
            } else if path.to_string_lossy().ends_with(",ff9") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(Path::new(HOSTFS), &mut found);
    found
}

#[test]
fn stage3_every_sprite_file_on_the_disc_parses() {
    for path in all_sprite_files() {
        let bytes = std::fs::read(&path).unwrap();
        if let Err(error) = parse_sprite_file(&bytes) {
            panic!("{}: {error}", path.display());
        }
    }
}
