use fs_config::{ButtonId, Color, Config, Value};

#[test]
fn example_is_preserved_byte_for_byte_and_legacy_ids_are_stable() {
    let source = include_str!("fixtures/legacy.ini");
    let config = Config::from_ini(source).unwrap();
    assert_eq!(config.to_ini(), source);
    assert_eq!(
        config
            .editor()
            .buttons
            .iter()
            .map(|id| id.0)
            .collect::<Vec<_>>(),
        [
            0, 1, 2, 3, 4, 5, 6, 18, 15, 19, 7, 8, 9, 16, 10, 11, 12, 13, 14, 17
        ]
    );
    assert_eq!(ButtonId(18).name(), Some("TYPE_TEXT"));
    assert_eq!(ButtonId(7).name(), None);
    assert_eq!(config.validate().len(), 1);
    assert!(
        config.validate()[0]
            .to_string()
            .contains("unknown button ID 7")
    );
    assert_eq!(config.shortcut("TYPE_COPY"), Some("Ctrl+C"));
    assert_eq!(config.editor().ui_color, Color::rgb(116, 0, 150));
}

#[test]
fn original_commented_example_is_valid_and_untouched() {
    let source = include_str!("../../../../flameshot.example.ini");
    let config = Config::from_ini(source).unwrap();
    assert_eq!(config.to_ini(), source);
    assert!(config.validate().is_empty());
    assert_eq!(config.editor(), Config::default().editor());
}

#[test]
fn bad_fields_do_not_poison_good_fields_or_discard_unknown_values() {
    let source = "[General]\nuiColor=#bad\ncontrastOpacity=256\nundoLimit=-1\ndrawThickness=9\nshowHelp=false\nshowMagnifier=yes\nfutureSetting=@ByteArray(abc)\n[Future]\nthing=preserved\n";
    let config = Config::from_ini(source).unwrap();
    assert_eq!(config.validate().len(), 4);
    assert_eq!(config.editor().contrast_opacity, 190);
    assert_eq!(config.editor().undo_limit, 100);
    assert_eq!(config.editor().draw_thickness, 9);
    assert!(!config.editor().show_help);
    assert!(!config.editor().show_magnifier);
    let edited = config
        .with_value("General", "fontFamily", Value::String("Fira Sans".into()))
        .unwrap();
    assert_eq!(edited.editor().font_family, "Fira Sans");
    assert_eq!(
        edited
            .entry("General", "futureSetting")
            .unwrap()
            .raw_value(),
        "@ByteArray(abc)"
    );
    assert_eq!(
        edited.entry("Future", "thing").unwrap().value(),
        Some(&Value::String("preserved".into()))
    );
    assert_eq!(config.to_ini(), source);
    assert_eq!(edited.validate().len(), 4);
}

#[test]
fn quoted_strings_lists_comments_and_escapes() {
    let source = concat!(
        "\u{feff}; preamble\r\n[General]\r\n",
        "fontFamily=\"  Font, \\\"Nice\\\"  \" ; trailing comment\r\n",
        "savePath=\"C:\\\\Pictures\\\\shots\"\r\n",
        "list=first, \"two,three\", \"\", last\\nline\n",
        "drawColor=#12345678\n",
        "escaped=\\x03bb\\040ok\\tend\n",
        "literal=@@Variant(example)\n",
        "buttons=0, 18, 22, 23\n"
    );
    let config = Config::from_ini(source).unwrap();
    assert!(config.validate().is_empty(), "{:?}", config.validate());
    assert_eq!(config.to_ini(), source);
    assert_eq!(config.editor().font_family, "  Font, \"Nice\"  ");
    assert_eq!(
        config.editor().save_path.as_deref(),
        Some("C:\\Pictures\\shots")
    );
    assert_eq!(
        config.editor().draw_color,
        Color {
            red: 0x12,
            green: 0x34,
            blue: 0x56,
            alpha: 0x78
        }
    );
    assert_eq!(
        config.entry("General", "list").unwrap().value(),
        Some(&Value::StringList(vec![
            "first".into(),
            "two,three".into(),
            "".into(),
            "last\nline".into()
        ]))
    );
    assert_eq!(
        config.entry("General", "escaped").unwrap().value(),
        Some(&Value::String("λ ok\tend".into()))
    );
    assert_eq!(
        config.editor().buttons,
        [ButtonId(0), ButtonId(18), ButtonId(22), ButtonId(23)]
    );
}

#[test]
fn malformed_values_are_diagnosed_and_preserved_after_editing() {
    for raw in [r"broken\", r"bad\q", r"bad\x", r"bad\xd800", "\"unclosed"] {
        let source = format!("[General]\nfontFamily={raw}\ndrawFontSize=17\n");
        let config = Config::from_ini(&source).unwrap();
        assert_eq!(config.validate().len(), 1, "{raw}");
        assert_eq!(config.editor().font_family, "");
        assert_eq!(config.editor().draw_font_size, 17);
        assert_eq!(config.to_ini(), source);
        let edited = config
            .with_value("General", "showHelp", Value::String("false".into()))
            .unwrap();
        assert_eq!(
            edited.entry("General", "fontFamily").unwrap().raw_value(),
            raw
        );
        assert_eq!(edited.validate().len(), 1);
    }
}

#[test]
fn malformed_legacy_variants_are_bounded_and_rejected_per_field() {
    let original = include_str!("fixtures/legacy.ini");
    for source in [
        original.replace("QList<int>", "QList<foo>"),
        original.replace(r"\x14", r"\xff"),
        original.replace(r"\x11)", ")"),
        original.replace(r"\x11)", r"\x11\0)"),
        original.replace(r"\x11)", r"\x11"),
        original.replace(r"\x7f", r"\x80"),
    ] {
        let config = Config::from_ini(&source).unwrap();
        assert!(
            config
                .validate()
                .iter()
                .any(|d| d.key.as_deref() == Some("buttons"))
        );
        assert_eq!(config.editor().buttons, Config::default().editor().buttons);
        assert_eq!(config.to_ini(), source);
    }
}

#[test]
fn edits_roundtrip_special_characters_without_touching_source() {
    for text in [
        "",
        "a,b;c#d=e",
        " spaced ",
        "@Invalid()",
        "@Variant(text)",
        "\0a\u{7}f",
        "λ\n\\\"end",
    ] {
        let config = Config::default()
            .with_value("General", "fontFamily", Value::String(text.into()))
            .unwrap();
        let reparsed = Config::from_ini(&config.to_ini()).unwrap();
        assert!(reparsed.validate().is_empty());
        assert_eq!(reparsed.editor().font_family, text);
    }
    let config = Config::default()
        .with_value("Future section", "a=b%λ", Value::String("value".into()))
        .unwrap();
    assert_eq!(
        Config::from_ini(&config.to_ini())
            .unwrap()
            .entry("Future section", "a=b%λ")
            .unwrap()
            .value(),
        Some(&Value::String("value".into()))
    );
}

#[test]
fn duplicates_and_syntax_errors_are_local_diagnostics() {
    let source = "[General]\nshowHelp=false\nshowHelp=true\nnot an assignment\ndrawThickness=6\n[Shortcuts]\nFIRST=Ctrl+A\nSECOND=ctrl+a\n";
    let config = Config::from_ini(source).unwrap();
    assert_eq!(config.validate().len(), 3);
    assert!(config.editor().show_help);
    assert_eq!(config.editor().draw_thickness, 6);
    assert_eq!(config.to_ini(), source);
    assert!(Config::from_ini("\0").is_err());
}

#[test]
fn defaults_and_numeric_boundaries_match_editor_reference() {
    let default = Config::default();
    assert!(default.validate().is_empty());
    assert_eq!(default.editor().filename_pattern, "%F_%H-%M");
    assert_eq!(default.editor().draw_font_size, 8);
    assert_eq!(default.editor().draw_marker_size, 5);
    assert_eq!(default.editor().save_path, None);
    let config = Config::from_ini("[General]\nundoLimit=999\ncontrastOpacity=0\ndrawThickness=2147483647\nfilenamePattern=\nbuttons=\n").unwrap();
    assert!(config.validate().is_empty());
    assert_eq!(config.editor().undo_limit, 999);
    assert_eq!(config.editor().contrast_opacity, 0);
    assert_eq!(config.editor().draw_thickness, i32::MAX);
    assert!(config.editor().buttons.is_empty());
    assert_eq!(config.editor().filename_pattern, "%F_%H-%M");
}

#[test]
fn lists_survive_edits_and_shortcut_chords_need_quotes() {
    let values = vec!["a,b".into(), "@Invalid()".into(), "".into(), "c\\d".into()];
    let config = Config::default()
        .with_value("General", "futureList", Value::StringList(values.clone()))
        .unwrap();
    assert_eq!(
        Config::from_ini(&config.to_ini())
            .unwrap()
            .entry("General", "futureList")
            .unwrap()
            .value(),
        Some(&Value::StringList(values))
    );
    let config =
        Config::from_ini("[Shortcuts]\nCHORD=\"Ctrl+X, Ctrl+C\"\nBAD=Ctrl+X, Ctrl+C\n").unwrap();
    assert_eq!(config.shortcut("CHORD"), Some("Ctrl+X, Ctrl+C"));
    assert_eq!(config.shortcut("BAD"), None);
    assert_eq!(config.validate().len(), 1);
}
