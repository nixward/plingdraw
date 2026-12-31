//! Stage 3 Verification Tests:
//! - `Messages` lookup, menu descriptions and help text

use plingdraw::messages::{MenuItem, Messages, error_text, expand_help, parse_menu};

const DRAW_MESSAGES: &str =
    "/home/nick/RPCEmu/machines/New Machine/hostfs/!Boot/RO350Hook/Apps/!Draw/Messages";

/// `!Draw`'s own file, or `None` on machines without it.
fn draw_messages() -> Option<Messages> {
    Some(Messages::parse(&std::fs::read(DRAW_MESSAGES).ok()?))
}

#[test]
fn stage3_messages_lookup_follows_draw() {
    let messages = Messages::parse(
        b"# Comment:no\n\n Spaced:no\nNoColon\nOne:first\nOne:second\r\nTwo/Three:shared\n\
          D7?/X?z:wild\nD73:late\nEmpty:\nTime:12:30\nCap:\x8bF1 \xd7",
    );
    assert_eq!(messages.len(), 8);
    let found = [
        ("One", Some("first")),
        ("Two", Some("shared")),
        ("Three", Some("shared")),
        ("D73", Some("wild")),
        ("Xyz", Some("wild")),
        ("Empty", Some("")),
        ("Time", Some("12:30")),
        ("Cap", Some("\u{8b}F1 ×")),
        ("one", None),
        ("D7", None),
        ("D733", None),
        ("Two/Three", None),
        ("# Comment", None),
        (" Spaced", None),
        ("NoColon", None),
    ];
    for (token, value) in found {
        assert_eq!(messages.get(token), value, "{token}");
    }

    assert_eq!(messages.lookup("One"), "first");
    assert_eq!(messages.lookup("One:default"), "first");
    assert_eq!(messages.lookup("Missing:a:b"), "a:b");
    assert_eq!(messages.lookup("Missing"), "Missing");
    assert!(Messages::parse(b"\n\n# Nothing\n").is_empty());
}

#[test]
fn stage3_menu_descriptions_split_into_items() {
    let item = |text: &str| MenuItem {
        text: text.into(),
        ..MenuItem::default()
    };
    assert_eq!(
        parse_menu(" >Info, !On|~Off  F1,!~>All"),
        [
            MenuItem {
                opens_dialog: true,
                ..item("Info")
            },
            MenuItem {
                ticked: true,
                separator_after: true,
                ..item("On")
            },
            MenuItem {
                shaded: true,
                ..item("Off  F1")
            },
            MenuItem {
                ticked: true,
                shaded: true,
                opens_dialog: true,
                ..item("All")
            },
        ]
    );
    for (text, split) in [
        ("Undo        F8", ("Undo", Some("F8"))),
        (
            "PostScript ^\u{8b}PRINT",
            ("PostScript", Some("^\u{8b}PRINT")),
        ),
        ("Select    F6", ("Select", Some("F6"))),
        ("cm   (y only)", ("cm   (y only)", None)),
        ("New view", ("New view", None)),
        ("Thin", ("Thin", None)),
    ] {
        assert_eq!(item(text).name_and_shortcut(), split);
    }
}

#[test]
fn stage3_help_and_error_text_expand() {
    assert_eq!(
        expand_help(r"\Senter a text line.|mClick \s or \a.|M\dmove \q| |!|KF1"),
        "Click SELECT to enter a text line.\nClick SELECT or ADJUST.\n\
         Drag ADJUST to move \\q| \u{8b}F1"
    );
    assert_eq!(expand_help("× |"), "× |");
    assert_eq!(error_text("####Nothing to print"), "Nothing to print");
    assert_eq!(error_text("Cannot open file"), "Cannot open file");
}

#[test]
fn stage3_messages_decode_the_shipped_file() {
    let Some(messages) = draw_messages() else {
        return;
    };
    assert_eq!(messages.get("_Version"), Some("1.47 (30-Oct-26)"));
    assert_eq!(messages.get("BarIcon"), Some("!draw"));
    // Several tokens on a line, and wildcards.
    assert_eq!(messages.get("D4b0"), messages.get("TEXT"));
    assert_eq!(messages.get("D73f"), Some(r"\Schoose the grid colour."));
    assert_eq!(messages.get("D73fg"), None);

    let menu = |token| parse_menu(messages.get(token).unwrap());
    let main = menu("MenuD1");
    let names: Vec<_> = main.iter().map(|i| i.name_and_shortcut().0).collect();
    assert_eq!(
        names,
        [
            "Misc",
            "Save",
            "Style",
            "Enter",
            "Select",
            "Transform",
            "Zoom",
            "Grid",
            "Toolbox"
        ]
    );
    assert!(main[6].opens_dialog && !main[5].opens_dialog);

    let enter = menu("MenuEn1");
    assert_eq!(enter[4].name_and_shortcut(), ("Text", Some("^F7")));
    assert!(enter[4].separator_after);
    let widths: Vec<_> = menu("MenuLC4").into_iter().map(|i| i.text).collect();
    assert_eq!(widths, ["×1", "×2", "×3", "×4", "(num)"]);

    // No escape is left in any help text.
    for token in ["HelpM1", "HelpM2", "HelpT2", "D6", "D8", "D03", "CHOY0"] {
        let help = expand_help(messages.get(token).unwrap());
        assert!(!help.contains(['\\', '|']), "{token}: {help}");
    }
}
