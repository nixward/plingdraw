//! The toolbox beside the drawing, with the pictures from `!Draw`.

use crate::history::Tool;
use crate::path_entry::PathTool;
use crate::shape_entry::ShapeTool;
use crate::shortcuts::{Command, label};
use crate::sprite::{Sprite, parse_sprite_file};
use egui::{
    Color32, ColorImage, Context, Image, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Ui, WidgetInfo, WidgetType,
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
pub struct Icons(Vec<[TextureHandle; 2]>);

impl Icons {
    pub fn load(ctx: &Context) -> Self {
        let sprites = parse_sprite_file(SPRITES).unwrap_or_default();
        let texture = |name: String| {
            let sprite = sprites.iter().find(|sprite| sprite.name == name);
            let image = sprite.map_or_else(ColorImage::example, picture);
            ctx.load_texture(name, image, TextureOptions::NEAREST)
        };
        let both = |name| {
            [
                texture(format!("tb_{name}")),
                texture(format!("ptb_{name}")),
            ]
        };
        Self(BUTTONS.iter().map(|&(name, ..)| both(name)).collect())
    }
}

fn picture(sprite: &Sprite) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([sprite.width, sprite.height], &sprite.to_rgba8())
}

/// Shows the buttons, with that of `tool` pressed, if there is one.
pub fn toolbox(ui: &mut Ui, icons: &Icons, tool: Option<Tool>, can_move: bool) -> Option<Choice> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for ((_, name, chooses), [up, down]) in BUTTONS.iter().zip(&icons.0) {
        let in_use = tool.is_some() && *chooses == tool;
        let enabled = chooses.is_some() || can_move;
        let (rect, response) = ui.allocate_exact_size(up.size_vec2(), Sense::click());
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
        Image::new(if pressed { down } else { up })
            .tint(tint)
            .paint_at(ui, rect);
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
