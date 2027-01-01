//! The Style menu in the app. What its entries do is in [`crate::style`].

use crate::drawdefs::{CAP_SIZES, DASH_PATTERNS, FONT_SIZES, LINE_WIDTHS};
use crate::drawfile::{
    CapStyle, DRAW_UNITS_PER_POINT, DashPattern, DrawColor, JoinStyle, WindingRule,
};
use crate::fonts::{DrawingFonts, available_fonts};
use crate::sprite::DESKTOP_COLOURS;
use crate::style::{CAP_UNITS, PathLook, ShownStyle, StyleChange};
use egui::color_picker::{Alpha, color_picker_color32};
use egui::{Button, Color32, Key, TextEdit, Ui};

/// Width of a box for a number, in points.
const NUMBER_WIDTH: f32 = 50.0;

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
    let mut menu = Menu {
        chosen: None,
        // Forgotten when its submenu closes, because nothing puts it back.
        before: mixed.take(),
        mixed,
    };
    menu.path_entries(ui, shown.path.as_ref());
    ui.separator();
    menu.text_entries(ui, shown, fonts);
    let chosen = menu.chosen;
    if chosen.is_some() {
        ui.close_menu();
    }
    chosen
}

struct Menu<'a> {
    chosen: Option<StyleChoice>,
    before: MixedColour,
    mixed: &'a mut MixedColour,
}

impl Menu<'_> {
    fn path_entries(&mut self, ui: &mut Ui, path: Option<&PathLook>) {
        submenu(ui, "Line width", path, |ui, look| {
            for width in LINE_WIDTHS {
                let text = match width {
                    0 => "Thin".to_owned(),
                    _ => points(width).to_string(),
                };
                let change = StyleChange::LineWidth(width);
                self.entry(ui, look.outline_width == width, &text, [change]);
            }
            if let Some(typed) = number_box(ui, points(look.outline_width)) {
                self.choose(StyleChange::typed_line_width(typed));
            }
        });
        let outline = path.map(|look| look.outline);
        self.colour(ui, "Line colour", outline, StyleChange::LineColour);
        let fill = path.map(|look| look.fill);
        self.colour(ui, "Fill colour", fill, StyleChange::FillColour);
        submenu(ui, "Line pattern", path, |ui, look| {
            self.patterns(ui, look.style.dash.as_ref());
        });
        submenu(ui, "Join", path, |ui, look| {
            for (text, join) in [
                ("Mitred", JoinStyle::Mitred),
                ("Round", JoinStyle::Round),
                ("Bevelled", JoinStyle::Bevelled),
            ] {
                let ticked = look.style.join == join;
                self.entry(ui, ticked, text, [StyleChange::Join(join)]);
            }
        });
        submenu(ui, "Start cap", path, |ui, look| {
            self.caps(ui, look, look.style.start_cap, StyleChange::StartCap);
        });
        submenu(ui, "End cap", path, |ui, look| {
            self.caps(ui, look, look.style.end_cap, StyleChange::EndCap);
        });
        submenu(ui, "Winding rule", path, |ui, look| {
            for (text, rule) in [
                ("Non-zero", WindingRule::NonZero),
                ("Even-odd", WindingRule::EvenOdd),
            ] {
                let ticked = look.style.winding == rule;
                self.entry(ui, ticked, text, [StyleChange::Winding(rule)]);
            }
        });
    }

    fn text_entries(&mut self, ui: &mut Ui, shown: &ShownStyle, fonts: &DrawingFonts) {
        let font = shown.font.as_ref();
        submenu(ui, "Font name", font, |ui, &(id, _)| {
            self.fonts(ui, id, fonts);
        });
        submenu(ui, "Font size", font, |ui, &(_, (width, _))| {
            let typed = StyleChange::typed_font_size;
            self.font_sizes(ui, width, StyleChange::FontSize, typed);
        });
        submenu(ui, "Font height", font, |ui, &(_, (_, height))| {
            let typed = StyleChange::typed_font_height;
            self.font_sizes(ui, height, StyleChange::FontHeight, typed);
        });
        let text = shown.text_colours.map(|(text, _)| text);
        self.colour(ui, "Text colour", text, StyleChange::TextColour);
        let background = shown.text_colours.map(|(_, background)| background);
        self.colour(ui, "Background", background, StyleChange::Background);
    }

    fn choose(&mut self, changes: impl IntoIterator<Item = StyleChange>) {
        let changes: Vec<_> = changes.into_iter().collect();
        // A typed number that is out of range is ignored.
        if !changes.is_empty() {
            self.chosen = Some(StyleChoice::Changes(changes));
        }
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
        let now = dash.and_then(|dash| {
            DASH_PATTERNS
                .iter()
                .position(|preset| dash.offset == 0 && dash.elements == *preset)
        });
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
        for (text, cap) in [
            ("Butt", CapStyle::Butt),
            ("Round", CapStyle::Round),
            ("Square", CapStyle::Square),
            ("Triangle", CapStyle::Triangle),
        ] {
            self.entry(ui, now == cap, text, [change(cap)]);
        }
        let triangle = change(CapStyle::Triangle);
        type Size = (&'static str, u16, fn(u8) -> StyleChange, Typed);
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
                    self.entry(ui, now == u16::from(size), &text, changes);
                }
                if let Some(number) = number_box(ui, f64::from(now) / CAP_UNITS) {
                    self.choose([triangle.clone()].into_iter().chain(typed(number)));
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
            self.choose(typed(number));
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
        submenu(ui, title, now.as_ref(), |ui, now| {
            self.entry(
                ui,
                now.is_transparent(),
                "None",
                [change(DrawColor::TRANSPARENT)],
            );
            for row in DESKTOP_COLOURS.chunks(8) {
                ui.horizontal(|ui| {
                    for &[r, g, b] in row {
                        let colour = DrawColor::from_rgb(r, g, b);
                        let tick = if colour == *now { "•" } else { " " };
                        let button = Button::new(tick).fill(Color32::from_rgb(r, g, b));
                        if ui.add(button).clicked() {
                            self.choose([change(colour)]);
                        }
                    }
                });
            }
            ui.separator();
            let mut colour = match self.before {
                Some((mixed, colour)) if mixed == title => colour,
                _ => {
                    let [r, g, b, _] = now.to_rgba8().unwrap_or([0, 0, 0, 255]);
                    Color32::from_rgb(r, g, b)
                }
            };
            color_picker_color32(ui, &mut colour, Alpha::Opaque);
            *self.mixed = Some((title, colour));
            if ui.button("OK").clicked() {
                let colour = DrawColor::from_rgb(colour.r(), colour.g(), colour.b());
                self.choose([change(colour)]);
            }
        });
    }
}

/// Turns a typed number into a change, unless it is out of range.
type Typed = fn(f64) -> Option<StyleChange>;

const DASH_NAMES: [&str; DASH_PATTERNS.len()] = [
    "Short dashes",
    "Medium dashes",
    "Long dashes",
    "Dash and dot",
];

/// A submenu about `part` of the style, which is greyed out if there is none.
fn submenu<T>(ui: &mut Ui, title: &str, part: Option<&T>, show: impl FnOnce(&mut Ui, &T)) {
    match part {
        Some(part) => {
            ui.menu_button(title, |ui| show(ui, part));
        }
        None => {
            ui.add_enabled(false, Button::new(title));
        }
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
/// Like `!Draw`, anything that is not a number is 0.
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
    entered.then(|| text.trim().parse().unwrap_or(0.0))
}
