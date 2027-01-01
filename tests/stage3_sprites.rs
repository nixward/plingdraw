//! Stage 3 Verification Tests:
//! - Acorn sprite (`,ff9`) parsing and RGBA decoding

use plingdraw::drawfile::{DrawDocument, DrawObject};
use plingdraw::sprite::{MaskFormat, Sprite, SpriteError, SpriteMode, parse_sprite_file};
use std::path::{Path, PathBuf};

const HOSTFS: &str = env!("PLINGDRAW_HOSTFS");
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

/// Decodes a one-row sprite into RGBA pixels.
fn pixels(spec: Spec) -> Vec<[u8; 4]> {
    let rgba = spec.parse().unwrap().to_rgba8();
    rgba.chunks_exact(4)
        .map(|p| p.try_into().unwrap())
        .collect()
}

fn row(mode: u32, last_bit: u32, image: &[u8]) -> Spec {
    Spec {
        mode,
        words: image.len() as u32 / 4,
        rows: 1,
        last_bit,
        image: image.to_vec(),
        ..Spec::default()
    }
}

const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];

#[test]
fn stage3_pixels_are_packed_from_the_low_bit() {
    assert_eq!(
        pixels(row(25, 3, &[0b0110, 0, 0, 0])),
        [WHITE, BLACK, BLACK, WHITE]
    );
    let grey = |v| [v, v, v, 255];
    assert_eq!(
        pixels(row(26, 7, &[0b11_10_01_00, 0, 0, 0])),
        [WHITE, grey(0xBB), grey(0x77), BLACK]
    );
    let dark_blue = [0, 0x44, 0x99, 255];
    assert_eq!(pixels(row(27, 7, &[0x78, 0, 0, 0])), [dark_blue, BLACK]);
    // Skipped bits on the left.
    let wasted = Spec {
        first_bit: 4,
        ..row(27, 11, &[0x78, 0x0B, 0, 0])
    };
    assert_eq!(pixels(wasted), [BLACK, [0xDD, 0, 0, 255]]);
}

#[test]
fn stage3_deep_colour_is_red_first() {
    let row16 = row(mode_word(5), 31, &[0x1F, 0x00, 0x00, 0x7C]);
    assert_eq!(pixels(row16), [[255, 0, 0, 255], [0, 0, 255, 255]]);
    let row32 = row(mode_word(6), 31, &[1, 2, 3, 0]);
    assert_eq!(pixels(row32), [[1, 2, 3, 255]]);
}

#[test]
fn stage3_masks_follow_the_mode_word() {
    let alphas = |spec| pixels(spec).iter().map(|p| p[3]).collect::<Vec<_>>();
    let with_mask = |mut spec: Spec, mask: &[u8]| {
        spec.mask = mask.to_vec();
        spec
    };
    let image = [0; 4];
    // Same depth as the image, where any non-zero value is opaque.
    let old = with_mask(row(28, 31, &image), &[0, 255, 41, 0]);
    assert_eq!(alphas(old), [0, 255, 255, 0]);
    let binary = with_mask(row(mode_word(4), 31, &image), &[0b0110, 0, 0, 0]);
    assert_eq!(alphas(binary), [0, 255, 255, 0]);
    let wide = with_mask(row(1 << 31 | mode_word(4), 31, &image), &[0, 64, 128, 255]);
    assert_eq!(alphas(wide), [0, 64, 128, 255]);
}

#[test]
fn stage3_short_256_colour_palettes_are_expanded() {
    let decode = |entries: usize| {
        let spec = Spec {
            palette: vec![0x3020_1000; entries],
            ..row(28, 31, &[0x00, 0x40, 0x80, 0xF0])
        };
        pixels(spec)
    };
    let expected = [
        [0x11, 0x22, 0x33, 255],
        [0x11, 0xAA, 0x33, 255],
        [0x11, 0x22, 0xBB, 255],
        [0x99, 0xEE, 0xBB, 255],
    ];
    assert_eq!(decode(16), expected);
    // With 64 entries green's second bit comes from the pixel too, so it still agrees.
    assert_eq!(decode(64), expected);
    // Any other length is ignored in favour of the default colours.
    assert_eq!(decode(5)[0], BLACK);
    assert_eq!(decode(256)[1], [0x10, 0x20, 0x30, 255]);
}

/// Some Acorn sprites carry the default 256 colours as an explicit palette.
#[test]
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
fn stage3_default_256_colours_match_acorns_palettes() {
    let all: Vec<u8> = (0..=255).collect();
    let decoded = pixels(row(28, 31, &all));
    let defaults: Vec<_> = decoded.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
    let files = all_sprite_files();
    let matching = files
        .iter()
        .flat_map(|path| parse_sprite_file(&std::fs::read(path).unwrap()).unwrap())
        .filter(|s| s.palette == defaults)
        .count();
    assert!(matching >= 1);
}

#[test]
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
fn stage3_select_icon_uses_desktop_colours() {
    let bytes = hostfs(DRAW_DIR, "Sprites,ff9").unwrap();
    let sprites = parse_sprite_file(&bytes).unwrap();
    let find = |name: &str| sprites.iter().find(|s| s.name == name).unwrap().to_rgba8();
    let select = find("tb_select");
    assert_eq!(select.len(), 32 * 30 * 4);
    for colour in [[0, 0x44, 0x99, 255], [0, 0xBB, 0xFF, 255]] {
        assert!(select.chunks_exact(4).any(|p| p == colour));
    }
    // The dash preview is masked: black dashes with transparent gaps.
    let dash = find("pat1");
    assert!(dash.chunks_exact(4).any(|p| p == BLACK));
    assert!(dash.chunks_exact(4).any(|p| p[3] == 0));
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
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
fn stage3_draw_sprite_files_have_the_documented_contents() {
    let bytes = hostfs(DRAW_DIR, "Sprites,ff9").unwrap();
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
#[cfg_attr(not(has_risc_os), ignore = "needs files from RISC OS")]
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
    let map = hostfs(DRAW_TUTOR_DIR, "Map,aff").unwrap();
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
fn stage3_every_sprite_file_on_the_disc_decodes() {
    for path in all_sprite_files() {
        let bytes = std::fs::read(&path).unwrap();
        let sprites =
            parse_sprite_file(&bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for sprite in sprites {
            assert_eq!(sprite.to_rgba8().len(), sprite.width * sprite.height * 4);
        }
    }
}
