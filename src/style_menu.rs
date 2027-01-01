//! The Style menu and the style panel in the app. What its entries do is in [`crate::style`].

use crate::drawdefs::{CAP_SIZES, DASH_PATTERNS, FONT_SIZES, LINE_WIDTHS};
use crate::drawfile::{
    CapStyle, DRAW_UNITS_PER_POINT, DashPattern, DrawColor, JoinStyle, WindingRule,
};
use crate::fonts::{DrawingFonts, available_fonts};
use crate::sprite::DESKTOP_COLOURS;
use crate::style::{CAP_UNITS, PathLook, ShownStyle, StyleChange};
use egui::PopupCloseBehavior;
use egui::color_picker::{Alpha, color_picker_color32};
use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{
    Button, Color32, Grid, Key, Response, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2,
    WidgetInfo, WidgetType, vec2,
};

/// Width of a box for a number, in points.
const NUMBER_WIDTH: f32 = 50.0;
/// Width of the buttons in the panel, in points.
const VALUE_WIDTH: f32 = 92.0;
/// Width of the names beside them.
const NAME_WIDTH: f32 = 76.0;
/// Can be seen around any colour, in the light theme and the dark one.
const SWATCH_EDGE: Color32 = Color32::from_gray(128);
/// The smallest size for something to click on in WCAG 2.2, in points.
const SWATCH_SIZE: f32 = 24.0;

/// Something chosen from the menu, which is one step for undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleChoice {
    Changes(Vec<StyleChange>),
    /// A font by its RISC OS name, as it may not have a number yet. `None` is the system font.
    Font(Option<String>),
}

/// The colour being mixed, and the title of the entry it is for.
pub type MixedColour = Option<(&'static str, Color32)>;

/// Shows the menu (`0x1a454`). Entries for parts that `shown` does not have are greyed out.
///
/// `mixed` is kept between frames.
pub fn style_menu(
    ui: &mut Ui,
    shown: &ShownStyle,
    fonts: &DrawingFonts,
    mixed: &mut MixedColour,
) -> Option<StyleChoice> {
    let mut menu = Menu::new(Layout::Menu, mixed);
    menu.path_entries(ui, shown.path.as_ref());
    ui.separator();
    menu.text_entries(ui, shown, fonts);
    let chosen = menu.chosen;
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// Shows the same entries in a panel, each with what is in use now. Parts that `shown` does
/// not have are left out. `!Draw` has nothing like it.
///
/// `mixed` is kept between frames, and must not be the one for the menu.
pub fn style_panel(
    ui: &mut Ui,
    shown: &ShownStyle,
    fonts: &DrawingFonts,
    mixed: &mut MixedColour,
) -> Option<StyleChoice> {
    let mut menu = Menu::new(Layout::Panel, mixed);
    if let Some(path) = &shown.path {
        ui.strong("Lines and shapes");
        columns("path style").show(ui, |ui| {
            menu.path_entries(ui, Some(path));
        });
        ui.add_space(8.0);
    }
    if shown.font.is_some() || shown.text_colours.is_some() {
        ui.strong("Text");
        columns("text style").show(ui, |ui| {
            menu.text_entries(ui, shown, fonts);
        });
    }
    menu.chosen
}

fn columns(name: &str) -> Grid {
    Grid::new(name).num_columns(2).min_col_width(NAME_WIDTH)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Menu,
    Panel,
}

/// What the panel shows beside the name of an entry.
enum Value {
    Text(String),
    Colour(DrawColor),
}

const JOINS: [(&str, JoinStyle); 3] = [
    ("Mitred", JoinStyle::Mitred),
    ("Round", JoinStyle::Round),
    ("Bevelled", JoinStyle::Bevelled),
];
const CAPS: [(&str, CapStyle); 4] = [
    ("Butt", CapStyle::Butt),
    ("Round", CapStyle::Round),
    ("Square", CapStyle::Square),
    ("Triangle", CapStyle::Triangle),
];
const WINDING_RULES: [(&str, WindingRule); 2] = [
    ("Non-zero", WindingRule::NonZero),
    ("Even-odd", WindingRule::EvenOdd),
];

fn name_of<T: PartialEq>(names: &[(&str, T)], now: &T) -> Value {
    let found = names.iter().find(|(_, value)| value == now);
    Value::Text(found.map_or("", |(name, _)| name).to_owned())
}

/// Menus stay open while something is typed or mixed in them. Those who add entries close them.
pub(crate) fn menu_config() -> MenuConfig {
    MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside)
}

struct Menu<'a> {
    layout: Layout,
    chosen: Option<StyleChoice>,
    before: MixedColour,
    mixed: &'a mut MixedColour,
}

impl<'a> Menu<'a> {
    fn new(layout: Layout, mixed: &'a mut MixedColour) -> Self {
        Self {
            layout,
            chosen: None,
            // Forgotten when its submenu closes, because nothing puts it back.
            before: mixed.take(),
            mixed,
        }
    }

    /// The submenu for one part of the style, if there is one.
    fn submenu<T>(
        &mut self,
        ui: &mut Ui,
        title: &str,
        part: Option<&T>,
        value: impl FnOnce(&T) -> Value,
        show: impl FnOnce(&mut Self, &mut Ui, &T),
    ) {
        match (self.layout, part) {
            (Layout::Menu, Some(part)) => {
                ui.menu_button(title, |ui| show(self, ui, part));
            }
            (Layout::Menu, None) => {
                ui.add_enabled(false, Button::new(title));
            }
            (Layout::Panel, Some(part)) => {
                ui.label(title);
                let button = match value(part) {
                    Value::Text(text) => Button::new(text),
                    Value::Colour(colour) => match colour.to_rgba8() {
                        Some([r, g, b, _]) => Button::new("")
                            .fill(Color32::from_rgb(r, g, b))
                            .stroke((1.0, SWATCH_EDGE)),
                        None => Button::new("None"),
                    },
                };
                let button = button.min_size(vec2(VALUE_WIDTH, 0.0)).truncate();
                // Each has its own menu, or moving over another would open that instead.
                ui.push_id(title, |ui| {
                    let menu = MenuButton::from_button(button).config(menu_config());
                    menu.ui(ui, |ui| {
                        show(self, ui, part);
                        if self.chosen.is_some() {
                            ui.close();
                        }
                    });
                });
                ui.end_row();
            }
            (Layout::Panel, None) => {}
        }
    }

    fn path_entries(&mut self, ui: &mut Ui, path: Option<&PathLook>) {
        let width = |look: &PathLook| Value::Text(width_name(look.outline_width));
        self.submenu(ui, "Line width", path, width, |menu, ui, look| {
            for width in LINE_WIDTHS {
                let change = StyleChange::LineWidth(width);
                menu.entry(
                    ui,
                    look.outline_width == width,
                    &width_name(width),
                    [change],
                );
            }
            if let Some(typed) = number_box(ui, points(look.outline_width)) {
                menu.choose([StyleChange::typed_line_width(typed)]);
            }
        });
        let outline = path.map(|look| look.outline);
        self.colour(ui, "Line colour", outline, StyleChange::LineColour);
        let fill = path.map(|look| look.fill);
        self.colour(ui, "Fill colour", fill, StyleChange::FillColour);
        let pattern = |look: &PathLook| {
            let preset = preset(look.style.dash.as_ref());
            Value::Text(preset.map_or("None", |index| DASH_NAMES[index]).to_owned())
        };
        self.submenu(ui, "Line pattern", path, pattern, |menu, ui, look| {
            menu.patterns(ui, look.style.dash.as_ref());
        });
        let join = |look: &PathLook| name_of(&JOINS, &look.style.join);
        self.submenu(ui, "Join", path, join, |menu, ui, look| {
            for (text, join) in JOINS {
                let ticked = look.style.join == join;
                menu.entry(ui, ticked, text, [StyleChange::Join(join)]);
            }
        });
        let start = |look: &PathLook| name_of(&CAPS, &look.style.start_cap);
        self.submenu(ui, "Start cap", path, start, |menu, ui, look| {
            menu.caps(ui, look, look.style.start_cap, StyleChange::StartCap);
        });
        let end = |look: &PathLook| name_of(&CAPS, &look.style.end_cap);
        self.submenu(ui, "End cap", path, end, |menu, ui, look| {
            menu.caps(ui, look, look.style.end_cap, StyleChange::EndCap);
        });
        let winding = |look: &PathLook| name_of(&WINDING_RULES, &look.style.winding);
        self.submenu(ui, "Winding rule", path, winding, |menu, ui, look| {
            for (text, rule) in WINDING_RULES {
                let ticked = look.style.winding == rule;
                menu.entry(ui, ticked, text, [StyleChange::Winding(rule)]);
            }
        });
    }

    fn text_entries(&mut self, ui: &mut Ui, shown: &ShownStyle, fonts: &DrawingFonts) {
        type Font = (u8, (i32, i32));
        let font = shown.font.as_ref();
        let name = |&(id, _): &Font| {
            let name = fonts.name(id).filter(|_| id != 0);
            Value::Text(name.unwrap_or("System Font").to_owned())
        };
        self.submenu(ui, "Font name", font, name, |menu, ui, &(id, _)| {
            menu.fonts(ui, id, fonts);
        });
        let size = |units: i32| Value::Text(points(units).to_string());
        let width = |&(_, (width, _)): &Font| size(width);
        self.submenu(
            ui,
            "Font size",
            font,
            width,
            |menu, ui, &(_, (width, _))| {
                let typed = StyleChange::typed_font_size;
                menu.font_sizes(ui, width, StyleChange::FontSize, typed);
            },
        );
        let height = |&(_, (_, height)): &Font| size(height);
        self.submenu(
            ui,
            "Font height",
            font,
            height,
            |menu, ui, &(_, (_, height))| {
                let typed = StyleChange::typed_font_height;
                menu.font_sizes(ui, height, StyleChange::FontHeight, typed);
            },
        );
        let text = shown.text_colours.map(|(text, _)| text);
        self.colour(ui, "Text colour", text, StyleChange::TextColour);
        let background = shown.text_colours.map(|(_, background)| background);
        self.colour(ui, "Background", background, StyleChange::Background);
    }

    fn choose(&mut self, changes: impl IntoIterator<Item = StyleChange>) {
        self.chosen = Some(StyleChoice::Changes(changes.into_iter().collect()));
    }

    fn entry(
        &mut self,
        ui: &mut Ui,
        ticked: bool,
        text: &str,
        changes: impl IntoIterator<Item = StyleChange>,
    ) {
        if ui.selectable_label(ticked, text).clicked() {
            self.choose(changes);
        }
    }

    /// As in `!Draw`, a pattern that is not in the menu is ticked as None (`0x18040`).
    fn patterns(&mut self, ui: &mut Ui, dash: Option<&DashPattern>) {
        let now = preset(dash);
        self.entry(ui, now.is_none(), "None", [StyleChange::LinePattern(None)]);
        for (index, preset) in DASH_PATTERNS.iter().enumerate() {
            let pattern = DashPattern {
                offset: 0,
                elements: preset.to_vec(),
            };
            let change = StyleChange::LinePattern(Some(pattern));
            self.entry(ui, now == Some(index), DASH_NAMES[index], [change]);
        }
    }

    /// The menu for one end. Choosing a size also chooses the triangle cap (`0x1bfac`).
    fn caps(
        &mut self,
        ui: &mut Ui,
        look: &PathLook,
        now: CapStyle,
        change: fn(CapStyle) -> StyleChange,
    ) {
        for (text, cap) in CAPS {
            self.entry(ui, now == cap, text, [change(cap)]);
        }
        let triangle = change(CapStyle::Triangle);
        type Size = (&'static str, u8, fn(u8) -> StyleChange, Typed);
        let sizes: [Size; 2] = [
            (
                "Triangle width",
                look.style.cap_width,
                StyleChange::CapWidth,
                StyleChange::typed_cap_width,
            ),
            (
                "Triangle height",
                look.style.cap_length,
                StyleChange::CapHeight,
                StyleChange::typed_cap_height,
            ),
        ];
        for (text, now, change, typed) in sizes {
            ui.menu_button(text, |ui| {
                for size in CAP_SIZES {
                    let text = format!("×{}", f64::from(size) / CAP_UNITS);
                    let changes = [triangle.clone(), change(size)];
                    self.entry(ui, now == size, &text, changes);
                }
                if let Some(number) = number_box(ui, f64::from(now) / CAP_UNITS) {
                    self.choose([triangle.clone(), typed(number)]);
                }
            });
        }
    }

    /// The fonts that can be drawn here, by family as in the Font Manager's menu.
    fn fonts(&mut self, ui: &mut Ui, now: u8, fonts: &DrawingFonts) {
        if ui.selectable_label(now == 0, "System Font").clicked() {
            self.chosen = Some(StyleChoice::Font(None));
        }
        let now = fonts.name(now).unwrap_or_default();
        for family in available_fonts().chunk_by(|a, b| family(a) == family(b)) {
            let mut entry = |ui: &mut Ui, name: &str, text: &str| {
                let ticked = name.eq_ignore_ascii_case(now);
                if ui.selectable_label(ticked, text).clicked() {
                    self.chosen = Some(StyleChoice::Font(Some(name.to_owned())));
                }
            };
            if let [only] = family {
                entry(ui, only, only);
                continue;
            }
            ui.menu_button(self::family(family[0]), |ui| {
                for name in family {
                    entry(
                        ui,
                        name,
                        name.split_once('.').map_or(*name, |(_, style)| style),
                    );
                }
            });
        }
    }

    fn font_sizes(&mut self, ui: &mut Ui, now: i32, change: fn(i32) -> StyleChange, typed: Typed) {
        for size in FONT_SIZES {
            self.entry(ui, now == size, &points(size).to_string(), [change(size)]);
        }
        if let Some(number) = number_box(ui, points(now)) {
            self.choose([typed(number)]);
        }
    }

    /// The submenu for a colour, which is greyed out without one.
    ///
    /// A mixed colour is used only when OK is chosen, so that it is one step.
    fn colour(
        &mut self,
        ui: &mut Ui,
        title: &'static str,
        now: Option<DrawColor>,
        change: fn(DrawColor) -> StyleChange,
    ) {
        let value = |now: &DrawColor| Value::Colour(*now);
        self.submenu(ui, title, now.as_ref(), value, |menu, ui, now| {
            menu.entry(
                ui,
                now.is_transparent(),
                "None",
                [change(DrawColor::TRANSPARENT)],
            );
            let in_use = |[r, g, b]: [u8; 3]| DrawColor::from_rgb(r, g, b) == *now;
            if let Some(index) = palette(ui, in_use) {
                let [r, g, b] = DESKTOP_COLOURS[index];
                menu.choose([change(DrawColor::from_rgb(r, g, b))]);
            }
            ui.separator();
            let mut colour = match menu.before {
                Some((mixed, colour)) if mixed == title => colour,
                _ => {
                    let [r, g, b, _] = now.to_rgba8().unwrap_or([0, 0, 0, 255]);
                    Color32::from_rgb(r, g, b)
                }
            };
            color_picker_color32(ui, &mut colour, Alpha::Opaque);
            *menu.mixed = Some((title, colour));
            if ui.button("OK").clicked() {
                let colour = DrawColor::from_rgb(colour.r(), colour.g(), colour.b());
                menu.choose([change(colour)]);
            }
        });
    }
}

/// Buttons for the desktop colours, with a tick on the one in use. Returns the place in
/// [`DESKTOP_COLOURS`] of one that is clicked.
pub(crate) fn palette(ui: &mut Ui, in_use: impl Fn([u8; 3]) -> bool) -> Option<usize> {
    let mut chosen = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for (row, colours) in DESKTOP_COLOURS.chunks(8).enumerate() {
            ui.horizontal(|ui| {
                for (column, &rgb) in colours.iter().enumerate() {
                    if swatch(ui, rgb, in_use(rgb)).clicked() {
                        chosen = Some(row * 8 + column);
                    }
                }
            });
        }
    });
    chosen
}

fn swatch(ui: &mut Ui, [r, g, b]: [u8; 3], in_use: bool) -> Response {
    let name = format!("#{r:02X}{g:02X}{b:02X}");
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIZE), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, in_use, &name));
    let fill = Color32::from_rgb(r, g, b);
    let edge = if response.hovered() || response.has_focus() {
        Stroke::new(2.0, ui.visuals().strong_text_color())
    } else {
        Stroke::new(1.0, SWATCH_EDGE)
    };
    ui.painter().rect(rect, 2.0, fill, edge, StrokeKind::Inside);
    if in_use {
        let at = |x: f32, y: f32| rect.min + rect.size() * vec2(x, y);
        let tick = vec![at(0.25, 0.5), at(0.42, 0.7), at(0.75, 0.3)];
        let colour = mark_on([r, g, b]);
        ui.painter().add(Shape::line(tick, (2.5, colour)));
    }
    response.on_hover_text(name)
}

/// Black or white, whichever is easier to see on this colour.
fn mark_on(rgb: [u8; 3]) -> Color32 {
    // The luminance at which both have the same contrast, as WCAG defines it.
    if luminance(rgb) > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// The relative luminance that WCAG defines, from 0 to 1.
fn luminance(rgb: [u8; 3]) -> f32 {
    let [r, g, b] = rgb.map(egui::ecolor::linear_f32_from_gamma_u8);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Turns a typed number into a change.
type Typed = fn(f64) -> StyleChange;

const DASH_NAMES: [&str; DASH_PATTERNS.len()] = [
    "Short dashes",
    "Medium dashes",
    "Long dashes",
    "Dash and dot",
];

/// The place in [`DASH_PATTERNS`] of a pattern, if it is one of them.
fn preset(dash: Option<&DashPattern>) -> Option<usize> {
    let dash = dash.filter(|dash| dash.offset == 0)?;
    DASH_PATTERNS.iter().position(|p| dash.elements == *p)
}

fn width_name(units: i32) -> String {
    match units {
        0 => "Thin".to_owned(),
        _ => points(units).to_string(),
    }
}

fn family(font: &str) -> &str {
    font.split('.').next().unwrap_or(font)
}

fn points(units: i32) -> f64 {
    f64::from(units) / DRAW_UNITS_PER_POINT
}

/// A box that shows `now` until it is typed in. Returns the number when Return is pressed.
///
/// Anything that is not a number is ignored. In `!Draw` it is 0: see `docs/fixes.md`.
fn number_box(ui: &mut Ui, now: f64) -> Option<f64> {
    let id = ui.id().with("number");
    let typing = ui.data(|data| data.get_temp::<String>(id));
    let mut text = typing.unwrap_or_else(|| format!("{}", (now * 1000.0).round() / 1000.0));
    let response = ui.add(
        TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(NUMBER_WIDTH),
    );
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
        return None;
    }
    ui.data_mut(|data| data.remove::<String>(id));
    let entered = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    let number = text.trim().parse().ok().filter(|n: &f64| !n.is_nan());
    number.filter(|_| entered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tick_can_be_seen_on_every_desktop_colour() {
        for rgb in DESKTOP_COLOURS {
            let mark = luminance(mark_on(rgb).to_array()[..3].try_into().unwrap());
            let (a, b) = (mark + 0.05, luminance(rgb) + 0.05);
            assert!(a.max(b) / a.min(b) >= 4.5, "{rgb:?}");
        }
    }
}
