//! Stage 4 Verification Tests:
//! - The scale of the window on desktops that winit does not understand
#![cfg(target_os = "linux")]

use plingdraw::desktop_scale::{scale_to_set, zoom_after_change};
use std::ffi::OsStr;

enum Value {
    Integer(i32),
    Text(&'static str),
    Colour,
}
use Value::{Colour, Integer, Text};

const DPI: &str = "Xft/DPI";
const WINDOWS: &str = "Gdk/WindowScalingFactor";
const UNSCALED: &str = "Gdk/UnscaledDPI";

/// The contents of `_XSETTINGS_SETTINGS`.
fn settings(big_endian: bool, settings: &[(&str, Value)]) -> Vec<u8> {
    let word = |value: u32| {
        if big_endian {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        }
    };
    let pad = |data: &mut Vec<u8>| data.resize(data.len().next_multiple_of(4), 0);
    let mut data = vec![u8::from(big_endian), 0, 0, 0];
    data.extend(word(7));
    data.extend(word(settings.len() as u32));
    for (name, value) in settings {
        let kind = match value {
            Integer(_) => 0,
            Text(_) => 1,
            Colour => 2,
        };
        let length = name.len() as u16;
        data.extend([kind, 0]);
        data.extend(if big_endian {
            length.to_be_bytes()
        } else {
            length.to_le_bytes()
        });
        data.extend(name.bytes());
        pad(&mut data);
        data.extend(word(3));
        match value {
            Integer(value) => data.extend(word(*value as u32)),
            Text(text) => {
                data.extend(word(text.len() as u32));
                data.extend(text.bytes());
                pad(&mut data);
            }
            Colour => data.extend([0; 8]),
        }
    }
    data
}

fn scale(list: &[(&str, Value)]) -> Option<f64> {
    let scale = scale_to_set(None, Some(&settings(false, list)));
    assert_eq!(scale, scale_to_set(None, Some(&settings(true, list))));
    scale
}

#[test]
fn stage4_xfce_window_scaling_is_used() {
    let xfce = |dpi, windows| {
        scale(&[
            ("Net/ThemeName", Text("Greybird")),
            ("Some/Colour", Colour),
            (DPI, Integer(dpi * 1024)),
            (WINDOWS, Integer(windows)),
        ])
    };
    assert_eq!(xfce(96, 2), Some(2.0));
    assert_eq!(xfce(96, 3), Some(3.0));
    // Larger fonts as well.
    assert_eq!(xfce(120, 2), Some(2.5));
    // No DPI chosen.
    assert_eq!(xfce(-1, 2), Some(2.0));
    assert_eq!(scale(&[(WINDOWS, Integer(2))]), Some(2.0));
}

#[test]
fn stage4_winit_finds_the_scale_where_it_can() {
    assert_eq!(
        scale(&[(DPI, Integer(96 * 1024)), (WINDOWS, Integer(1))]),
        None
    );
    assert_eq!(scale(&[(DPI, Integer(144 * 1024))]), None);
    // GNOME: the DPI already has the scale in it.
    let gnome = [
        (DPI, Integer(192 * 1024)),
        (WINDOWS, Integer(2)),
        (UNSCALED, Integer(96 * 1024)),
    ];
    assert_eq!(scale(&gnome), None);
}

#[test]
fn stage4_a_scale_chosen_by_the_user_is_kept() {
    let xfce = settings(false, &[(WINDOWS, Integer(2))]);
    let with = |present| scale_to_set(Some(OsStr::new(present)), Some(&xfce));
    assert_eq!(with("1"), None);
    assert_eq!(with("randr"), None);
    // winit takes this as not set.
    assert_eq!(with(""), Some(2.0));
}

#[test]
fn stage4_missing_or_damaged_settings_are_ignored() {
    assert_eq!(scale_to_set(None, None), None);
    let whole = settings(
        false,
        &[("Net/ThemeName", Text("Greybird")), (WINDOWS, Integer(2))],
    );
    assert_eq!(scale_to_set(None, Some(&whole)), Some(2.0));
    for length in 0..whole.len() {
        assert_eq!(scale_to_set(None, Some(&whole[..length])), None, "{length}");
    }
    let mut unknown_type = whole;
    unknown_type[12] = 9;
    assert_eq!(scale_to_set(None, Some(&unknown_type)), None);
}

#[test]
fn stage4_a_change_of_scale_is_followed_without_a_restart() {
    let xfce = |dpi: i32, windows| {
        settings(
            false,
            &[(DPI, Integer(dpi * 1024)), (WINDOWS, Integer(windows))],
        )
    };
    let start = |settings: &[u8]| scale_to_set(None, Some(settings));

    // winit was told 2, and stays there.
    let set = start(&xfce(96, 2));
    assert_eq!(set, Some(2.0));
    assert_eq!(zoom_after_change(set, &xfce(96, 2)), Some(1.0));
    assert_eq!(zoom_after_change(set, &xfce(96, 3)), Some(1.5));
    assert_eq!(zoom_after_change(set, &xfce(96, 1)), Some(0.5));
    assert_eq!(zoom_after_change(set, &xfce(120, 2)), Some(1.25));

    // winit was told nothing, so it follows the fonts by itself.
    let set = start(&xfce(96, 1));
    assert_eq!(set, None);
    assert_eq!(zoom_after_change(set, &xfce(96, 2)), Some(2.0));
    assert_eq!(zoom_after_change(set, &xfce(120, 2)), Some(2.0));
    assert_eq!(zoom_after_change(set, &xfce(120, 1)), Some(1.0));

    // winit does all of it on GNOME.
    let gnome = [
        (DPI, Integer(192 * 1024)),
        (WINDOWS, Integer(2)),
        (UNSCALED, Integer(96 * 1024)),
    ];
    assert_eq!(zoom_after_change(None, &settings(false, &gnome)), Some(1.0));
    assert_eq!(zoom_after_change(None, &[]), None);
}
