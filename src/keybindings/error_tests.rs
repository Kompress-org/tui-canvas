// src/keybindings/error_tests.rs
//! Pins what the keybinding errors print and which source they report.

use std::error::Error;

use super::{
    BuiltinCanvasKeybindingPreset, CanvasKeyAction, CanvasKeybindingPresetError,
    CanvasKeybindingPresetIssue, ParseKeyError,
};

fn assert_without_source(error: impl Error, message: &str) {
    assert_eq!(error.to_string(), message);
    assert!(error.source().is_none(), "{message} reports a source");
}

#[test]
fn parse_errors_keep_their_messages_and_no_source() {
    assert_without_source(
        "warp".parse::<CanvasKeyAction>().unwrap_err(),
        r#"unknown canvas key action "warp""#,
    );
    assert_without_source(
        "nano".parse::<BuiltinCanvasKeybindingPreset>().unwrap_err(),
        r#"unknown built-in canvas keybinding preset "nano""#,
    );
    assert_without_source(ParseKeyError::Empty, "empty key binding");
    assert_without_source(
        ParseKeyError::UnknownKey("shft".into()),
        r#"unrecognised key token: "shft""#,
    );
}

#[test]
fn preset_errors_keep_their_messages_and_sources() {
    let toml_error = || toml::from_str::<toml::Value>("= 1").unwrap_err();
    let parse = CanvasKeybindingPresetError::Toml(toml_error());
    assert_eq!(parse.to_string(), format!("invalid TOML: {}", toml_error()));
    assert!(parse.source().unwrap().is::<toml::de::Error>());

    assert_without_source(
        CanvasKeybindingPresetError::Issues(vec![
            CanvasKeybindingPresetIssue::RootNotTable,
            CanvasKeybindingPresetIssue::SectionNotTable {
                section: "nor".into(),
            },
        ]),
        "2 canvas keybinding preset issue(s); canvas keybinding preset must be a TOML table; \
         canvas keybinding section \"nor\" must be a table",
    );
    assert_without_source(
        CanvasKeybindingPresetError::UnknownSection {
            section: "nor".into(),
        },
        r#"unknown canvas keybinding section "nor""#,
    );
}
