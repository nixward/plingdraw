//! The toolbox beside the drawing, with the pictures from `!Draw`, or sharper ones like them.

use crate::history::Tool;
use crate::path_entry::PathTool;
use crate::shape_entry::ShapeTool;
use crate::shortcuts::{Command, label};
use crate::sprite::{Sprite, parse_sprite_file};
use crate::toolbox_icons;
use egui::{
    Color32, ColorImage, Context, Image, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, WidgetInfo, WidgetType, emath::GuiRounding as _, vec2,
};

/// See `assets/draw/README.md`.
const SPRITES: &[u8] = include_bytes!("../assets/draw/Sprites,ff9");

/// Space around the buttons, in points.
pub const MARGIN: i8 = 4;
/// Width of the toolbox with its margins. The buttons are 32 wide.
pub const WIDTH: f32 = 32.0 + 2.0 * MARGIN as f32;

const fn path(curved: bool, closed: bool) -> Option<Tool> {
    Some(Tool::Path(PathTool { curved, closed }))
}

/// From the top, as in `!Draw`'s `pane` window. Each has a name for its sprites, and the tool
/// that it chooses. Move has none.
const BUTTONS: [(&str, &str, Option<Tool>); 9] = [
    ("line_o", "Lines", path(false, false)),
    ("line_c", "Closed lines", path(false, true)),
    ("curv_o", "Curves", path(true, false)),
    ("curv_c", "Closed curves", path(true, true)),
    ("move", "Move: start another part of the same path", None),
    ("elli", "Ellipse", Some(Tool::Shape(ShapeTool::Ellipse))),
    ("rect", "Rectangle", Some(Tool::Shape(ShapeTool::Rectangle))),
    ("text", "Text", Some(Tool::Text)),
    ("select", "Select", Some(Tool::Select)),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Tool(Tool),
    Move,
}

/// The pictures of each button, not pressed and pressed.
pub struct Icons {
    /// Pixels in a point of the screen that they were made for.
    scale: f32,
    pictures: Vec<[TextureHandle; 2]>,
}

impl Icons {
    /// The pictures for the scale of the screen now, which are made again if it has changed.
    pub fn for_scale<'a>(icons: &'a mut Option<Self>, ctx: &Context) -> &'a Self {
        let scale = ctx.pixels_per_point();
        if icons.as_ref().is_some_and(|icons| icons.scale != scale) {
            *icons = None;
        }
        icons.get_or_insert_with(|| Self::load(ctx, scale))
    }

    fn load(ctx: &Context, scale: f32) -> Self {
        let sprites = parse_sprite_file(SPRITES).unwrap_or_default();
        let texture = |name: &str, pressed: bool| {
            let sprite_name = format!("{}{name}", if pressed { "ptb_" } else { "tb_" });
            // The sprites are only sharp at 1x. See "Toolbox pictures" in `docs/fixes.md`.
            let image = if scale == 1.0 {
                let sprite = sprites.iter().find(|sprite| sprite.name == sprite_name);
                sprite.map(picture)
            } else {
                toolbox_icons::draw(name, pressed, scale).map(|pixmap| {
                    let size = [pixmap.width() as usize, pixmap.height() as usize];
                    ColorImage::from_rgba_premultiplied(size, pixmap.data())
                })
            };
            let image = image.unwrap_or_else(ColorImage::example);
            ctx.load_texture(sprite_name, image, TextureOptions::NEAREST)
        };
        let both = |name| [texture(name, false), texture(name, true)];
        let pictures = BUTTONS.iter().map(|&(name, ..)| both(name)).collect();
        Self { scale, pictures }
    }
}

fn picture(sprite: &Sprite) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([sprite.width, sprite.height], &sprite.to_rgba8())
}

/// Shows the buttons, with that of `tool` pressed, if there is one.
pub fn toolbox(ui: &mut Ui, icons: &Icons, tool: Option<Tool>, can_move: bool) -> Option<Choice> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for ((picture, name, chooses), [up, down]) in BUTTONS.iter().zip(&icons.pictures) {
        let in_use = tool.is_some() && *chooses == tool;
        let enabled = chooses.is_some() || can_move;
        let (width, height) = toolbox_icons::size(picture);
        let size = vec2(width as f32, height as f32);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let response = response.on_hover_text(match chooses {
            Some(Tool::Path(PathTool {
                curved,
                closed: false,
            })) => label(name, Command::Path { curved: *curved }),
            Some(tool) => label(name, Command::Tool(*tool)),
            None => (*name).to_owned(),
        });
        response
            .widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, enabled, in_use, *name));
        let pressed = in_use || (enabled && response.is_pointer_button_down_on());
        let tint = if enabled {
            Color32::WHITE
        } else {
            Color32::from_white_alpha(90)
        };
        // Each pixel of the picture is one of the screen, also if the scale is not a whole number.
        let place = Rect::from_min_size(
            rect.min.round_to_pixels(icons.scale),
            up.size_vec2() / icons.scale,
        );
        Image::new(if pressed { down } else { up })
            .tint(tint)
            .paint_at(ui, place);
        if in_use || (enabled && response.hovered()) {
            let visuals = ui.visuals();
            let colour = if in_use {
                visuals.selection.bg_fill
            } else {
                visuals.widgets.hovered.fg_stroke.color
            };
            let outline = Stroke::new(if in_use { 2.0 } else { 1.0 }, colour);
            ui.painter()
                .rect_stroke(rect, 0.0, outline, StrokeKind::Outside);
        }
        if enabled && response.clicked() {
            chosen = Some(chooses.map_or(Choice::Move, Choice::Tool));
        }
    }
    chosen
}
