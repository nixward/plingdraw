//! Stage 4: the pictures of the toolbox, which are drawn again for screens with a high
//! resolution. See "Toolbox pictures" in `docs/fixes.md`.

use plingdraw::app::PlingDrawApp;
use plingdraw::sprite::parse_sprite_file;
use plingdraw::toolbox_icons::{draw, size};
use tiny_skia::Pixmap;

const SPRITES: &[u8] = include_bytes!("../assets/draw/Sprites,ff9");
const NAMES: [&str; 9] = [
    "line_o", "line_c", "curv_o", "curv_c", "move", "elli", "rect", "text", "select",
];

fn rgb(pixmap: &Pixmap, x: u32, y: u32) -> [i32; 3] {
    let pixel = pixmap.pixel(x, y).unwrap();
    [pixel.red(), pixel.green(), pixel.blue()].map(i32::from)
}

#[test]
fn stage4_drawn_icons_look_like_the_sprites_at_their_size() {
    let sprites = parse_sprite_file(SPRITES).unwrap();
    for name in NAMES {
        for pressed in [false, true] {
            let sprite_name = format!("{}{name}", if pressed { "ptb_" } else { "tb_" });
            let sprite = sprites.iter().find(|s| s.name == sprite_name).unwrap();
            let icon = draw(name, pressed, 1.0).unwrap();
            let (width, height) = size(name);
            assert_eq!(
                (sprite.width, sprite.height),
                (width as usize, height as usize)
            );
            assert_eq!((icon.width(), icon.height()), (width, height));

            // Without the edges, which are not the same width in all of the sprites.
            let rgba = sprite.to_rgba8();
            let (mut total, mut ink, mut sprite_ink) = (0, 0, 0);
            let face = rgb(&icon, 3, 3);
            for y in 2..height - 2 {
                for x in 2..width - 2 {
                    let at = ((y * width + x) * 4) as usize;
                    let ours = rgb(&icon, x, y);
                    for channel in 0..3 {
                        let theirs = i32::from(rgba[at + channel]);
                        total += (ours[channel] - theirs).abs();
                        ink += (ours[channel] - face[channel]).abs();
                        sprite_ink += (theirs - face[channel]).abs();
                    }
                }
            }
            // A blank button, or a picture in the wrong place, differs by as much as its ink.
            let (difference, weight) = (
                f64::from(total) / f64::from(sprite_ink),
                f64::from(ink) / f64::from(sprite_ink),
            );
            println!("{sprite_name}: {difference:.2} {weight:.2}");
            assert!(difference < 0.35, "{sprite_name} differs by {difference}");
            assert!((0.8..1.25).contains(&weight), "{sprite_name}: {weight}");
        }
    }
}

#[test]
fn stage4_icons_have_more_detail_at_a_larger_scale() {
    for name in NAMES {
        let icon = draw(name, false, 2.0).unwrap();
        let (width, height) = size(name);
        assert_eq!((icon.width(), icon.height()), (2 * width, 2 * height));
        if name == "rect" {
            continue; // It has only whole pixels at 1x.
        }
        // An enlarged sprite is made of squares of 2 x 2 pixels that are the same.
        let mixed = (2..height - 2).flat_map(|y| (2..width - 2).map(move |x| (2 * x, 2 * y)));
        let mixed = mixed.filter(|&(x, y)| {
            let first = rgb(&icon, x, y);
            [(1, 0), (0, 1), (1, 1)]
                .iter()
                .any(|&(dx, dy)| rgb(&icon, x + dx, y + dy) != first)
        });
        assert!(mixed.count() > 20, "{name}");
    }
}

#[test]
fn stage4_icons_can_be_drawn_at_scales_between_whole_numbers() {
    for scale in [0.75, 1.25, 1.5, 1.75, 2.5, 3.0] {
        for name in NAMES {
            let icon = draw(name, true, scale).unwrap();
            let (width, height) = size(name);
            assert_eq!(icon.width(), (width as f32 * scale).round() as u32);
            assert_eq!(icon.height(), (height as f32 * scale).round() as u32);
            // The lower edges are whole, with nothing that can be seen through.
            assert!(icon.pixels().iter().all(|pixel| pixel.alpha() == 0xff));
            let corner = rgb(&icon, icon.width() - 1, icon.height() - 1);
            assert_eq!(corner, [0xff; 3], "{name} at {scale}");
        }
    }
    assert!(draw("line_o", false, 0.0).is_none());
    assert!(draw("none", false, 2.0).is_none());
}

/// The sizes in pixels of the pictures of the toolbox that are sent to the screen in a frame.
fn sent(app: &mut PlingDrawApp, ctx: &egui::Context, scale: f32) -> Vec<[usize; 2]> {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1100.0, 600.0),
        )),
        ..Default::default()
    };
    let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    viewport.native_pixels_per_point = Some(scale);
    let output = ctx.run_ui(input, |ui| app.show(ui));
    let manager = ctx.tex_manager();
    let manager = manager.read();
    let set = output.textures_delta.set.iter();
    set.filter(|(id, _)| {
        manager
            .meta(*id)
            .is_some_and(|meta| meta.name.contains("tb_"))
    })
    .map(|(_, delta)| delta.image.size())
    .collect()
}

#[test]
fn stage4_the_toolbox_has_pictures_for_the_scale_of_the_screen() {
    let (mut app, ctx) = (PlingDrawApp::default(), egui::Context::default());
    for (scale, line, select) in [
        (1.0, [32, 26], [32, 30]),
        (2.0, [64, 52], [64, 60]),
        (1.5, [48, 39], [48, 45]),
    ] {
        let pictures = sent(&mut app, &ctx, scale);
        assert_eq!(pictures.len(), 18, "at {scale}");
        assert_eq!((pictures[0], pictures[17]), (line, select));
        // They are kept until the scale changes.
        assert!(sent(&mut app, &ctx, scale).is_empty());
    }
}
