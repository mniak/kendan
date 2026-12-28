use crate::{Diagnostic, Entry, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl Color {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha: 255,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        if let Some(hex) = value.strip_prefix('#') {
            if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            return Some(Self {
                red: u8::from_str_radix(&hex[0..2], 16).ok()?,
                green: u8::from_str_radix(&hex[2..4], 16).ok()?,
                blue: u8::from_str_radix(&hex[4..6], 16).ok()?,
                alpha: if hex.len() == 8 {
                    u8::from_str_radix(&hex[6..8], 16).ok()?
                } else {
                    255
                },
            });
        }
        let (red, green, blue) = match value.to_ascii_lowercase().as_str() {
            "black" => (0, 0, 0),
            "white" => (255, 255, 255),
            "red" => (255, 0, 0),
            "green" => (0, 128, 0),
            "blue" => (0, 0, 255),
            "lime" => (0, 255, 0),
            "yellow" => (255, 255, 0),
            "cyan" | "aqua" => (0, 255, 255),
            "magenta" | "fuchsia" => (255, 0, 255),
            "gray" | "grey" => (128, 128, 128),
            "silver" => (192, 192, 192),
            "maroon" => (128, 0, 0),
            "purple" => (128, 0, 128),
            "navy" => (0, 0, 128),
            "teal" => (0, 128, 128),
            "olive" => (128, 128, 0),
            "orange" => (255, 165, 0),
            "transparent" => {
                return Some(Self {
                    red: 0,
                    green: 0,
                    blue: 0,
                    alpha: 0,
                });
            }
            _ => return None,
        };
        Some(Self::rgb(red, green, blue))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ButtonId(pub i32);

impl ButtonId {
    pub fn name(self) -> Option<&'static str> {
        Some(match self.0 {
            0 => "TYPE_PENCIL",
            1 => "TYPE_DRAWER",
            2 => "TYPE_ARROW",
            3 => "TYPE_SELECTION",
            4 => "TYPE_RECTANGLE",
            5 => "TYPE_CIRCLE",
            6 => "TYPE_MARKER",
            8 => "TYPE_MOVESELECTION",
            9 => "TYPE_UNDO",
            10 => "TYPE_COPY",
            11 => "TYPE_SAVE",
            12 => "TYPE_EXIT",
            13 => "TYPE_IMAGEUPLOADER",
            14 => "TYPE_OPEN_APP",
            15 => "TYPE_PIXELATE",
            16 => "TYPE_REDO",
            17 => "TYPE_PIN",
            18 => "TYPE_TEXT",
            19 => "TYPE_CIRCLECOUNT",
            20 => "TYPE_SIZEINCREASE",
            21 => "TYPE_SIZEDECREASE",
            22 => "TYPE_INVERT",
            23 => "TYPE_ACCEPT",
            24 => "TYPE_CANCEL",
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorConfig {
    pub ui_color: Color,
    pub contrast_ui_color: Color,
    pub draw_color: Color,
    pub contrast_opacity: u8,
    pub draw_thickness: i32,
    pub font_family: String,
    pub draw_font_size: i32,
    pub undo_limit: u16,
    pub show_help: bool,
    pub show_magnifier: bool,
    pub square_magnifier: bool,
    pub show_side_panel_button: bool,
    pub save_path: Option<String>,
    pub save_path_fixed: bool,
    pub filename_pattern: String,
    pub buttons: Vec<ButtonId>,
    pub draw_circle_counter_size: i32,
    pub draw_circle_counter_outline: bool,
    pub draw_pixelate_size: i32,
    pub draw_rectangle_size: i32,
    pub draw_marker_size: i32,
    pub reverse_arrow: bool,
    pub arrow_style: u8,
    pub insecure_pixelate: bool,
    pub copy_on_double_click: bool,
    pub save_after_copy: bool,
    pub copy_path_after_save: bool,
    pub jpeg_quality: u8,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            ui_color: Color::rgb(116, 0, 150),
            contrast_ui_color: Color::rgb(39, 0, 50),
            draw_color: Color::rgb(255, 0, 0),
            contrast_opacity: 190,
            draw_thickness: 3,
            font_family: String::new(),
            draw_font_size: 8,
            undo_limit: 100,
            show_help: true,
            show_magnifier: false,
            square_magnifier: false,
            show_side_panel_button: true,
            save_path: None,
            save_path_fixed: false,
            filename_pattern: "%F_%H-%M".into(),
            buttons: [
                0, 1, 2, 3, 4, 5, 6, 18, 15, 22, 19, 8, 9, 16, 10, 11, 23, 12, 17,
            ]
            .into_iter()
            .map(ButtonId)
            .collect(),
            draw_circle_counter_size: 1,
            draw_circle_counter_outline: true,
            draw_pixelate_size: 2,
            draw_rectangle_size: 1,
            draw_marker_size: 5,
            reverse_arrow: false,
            arrow_style: 0,
            insecure_pixelate: false,
            copy_on_double_click: false,
            save_after_copy: false,
            copy_path_after_save: false,
            jpeg_quality: 75,
        }
    }
}

pub(crate) fn load(
    sections: &BTreeMap<String, BTreeMap<String, Entry>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> EditorConfig {
    let mut editor = EditorConfig::default();
    if let Some(general) = sections.get("General") {
        for (key, entry) in general {
            let Some(value) = &entry.value else {
                continue;
            };
            if let Err(message) = apply(&mut editor, key, value, diagnostics, entry.line) {
                diagnostics.push(Diagnostic {
                    line: Some(entry.line),
                    section: "General".into(),
                    key: Some(key.clone()),
                    message,
                });
            }
        }
    }
    if let Some(shortcuts) = sections.get("Shortcuts") {
        let mut assigned = BTreeMap::new();
        for (key, entry) in shortcuts {
            if matches!(entry.value, Some(Value::StringList(_))) {
                diagnostics.push(Diagnostic {
                    line: Some(entry.line),
                    section: "Shortcuts".into(),
                    key: Some(key.clone()),
                    message: "expected scalar shortcut; quote comma-separated key sequences".into(),
                });
            }
            if let Some(Value::String(value)) = &entry.value
                && !value.is_empty()
                && let Some(other) = assigned.insert(value.to_ascii_lowercase(), key)
            {
                diagnostics.push(Diagnostic {
                    line: Some(entry.line),
                    section: "Shortcuts".into(),
                    key: Some(key.clone()),
                    message: format!("shortcut conflicts with {other}"),
                });
            }
        }
    }
    editor
}

fn apply(
    editor: &mut EditorConfig,
    key: &str,
    value: &Value,
    diagnostics: &mut Vec<Diagnostic>,
    line: usize,
) -> Result<(), String> {
    if key == "buttons" {
        let buttons = parse_buttons(value)?;
        for id in &buttons {
            if id.name().is_none() {
                diagnostics.push(Diagnostic {
                    line: Some(line),
                    section: "General".into(),
                    key: Some(key.into()),
                    message: format!("unknown button ID {}; preserved for compatibility", id.0),
                });
            }
        }
        editor.buttons = buttons;
        return Ok(());
    }
    macro_rules! scalar {
        () => {
            value
                .as_str()
                .ok_or_else(|| "expected a scalar value".to_string())?
        };
    }
    macro_rules! boolean {
        ($field:ident) => {
            editor.$field = match scalar!() {
                "true" => true,
                "false" => false,
                _ => return Err("expected true or false".into()),
            }
        };
    }
    macro_rules! integer {
        ($field:ident, $min:expr, $max:expr) => {{
            let number = scalar!()
                .trim()
                .parse::<i32>()
                .ok()
                .filter(|n| ($min..=$max).contains(n))
                .ok_or_else(|| format!("expected integer between {} and {}", $min, $max))?;
            editor.$field = number as _;
        }};
    }
    match key {
        "uiColor" | "contrastUiColor" | "drawColor" => {
            let color = Color::parse(scalar!())
                .ok_or("expected #RRGGBB, #RRGGBBAA, or a supported basic color name")?;
            match key {
                "uiColor" => editor.ui_color = color,
                "contrastUiColor" => editor.contrast_ui_color = color,
                _ => editor.draw_color = color,
            }
        }
        "contrastOpacity" => integer!(contrast_opacity, 0, 255),
        "drawThickness" => integer!(draw_thickness, 1, i32::MAX),
        "drawFontSize" => integer!(draw_font_size, 1, i32::MAX),
        "undoLimit" => integer!(undo_limit, 0, 999),
        "drawCircleCounterSize" => integer!(draw_circle_counter_size, 1, i32::MAX),
        "drawPixelateSize" => integer!(draw_pixelate_size, 1, i32::MAX),
        "drawRectangleSize" => integer!(draw_rectangle_size, 1, i32::MAX),
        "drawMarkerSize" => integer!(draw_marker_size, 1, i32::MAX),
        "arrowStyle" => integer!(arrow_style, 0, 1),
        "jpegQuality" => integer!(jpeg_quality, 0, 100),
        "showHelp" => boolean!(show_help),
        "showMagnifier" => boolean!(show_magnifier),
        "squareMagnifier" => boolean!(square_magnifier),
        "showSidePanelButton" => boolean!(show_side_panel_button),
        "savePathFixed" => boolean!(save_path_fixed),
        "drawCircleCounterOutline" => boolean!(draw_circle_counter_outline),
        "reverseArrow" => boolean!(reverse_arrow),
        "insecurePixelate" => boolean!(insecure_pixelate),
        "copyOnDoubleClick" => boolean!(copy_on_double_click),
        "saveAfterCopy" => boolean!(save_after_copy),
        "copyPathAfterSave" => boolean!(copy_path_after_save),
        "fontFamily" => editor.font_family = scalar!().into(),
        "filenamePattern" => {
            if !scalar!().is_empty() {
                editor.filename_pattern = scalar!().into();
            }
        }
        "savePath" => {
            let path = scalar!();
            if path.is_empty() || path.contains('\0') {
                return Err("expected nonempty path without NUL".into());
            }
            editor.save_path = Some(path.into());
        }
        _ => {}
    }
    Ok(())
}

fn parse_buttons(value: &Value) -> Result<Vec<ButtonId>, String> {
    match value {
        Value::String(text) if text.starts_with("@Variant(") => legacy_buttons(text),
        Value::String(text) if text.is_empty() => Ok(Vec::new()),
        Value::String(text) => Ok(vec![ButtonId(
            text.trim()
                .parse()
                .map_err(|_| "expected integer button ID")?,
        )]),
        Value::StringList(values) => values
            .iter()
            .map(|text| {
                text.trim()
                    .parse()
                    .map(ButtonId)
                    .map_err(|_| "expected integer button IDs".into())
            })
            .collect(),
    }
}

fn legacy_buttons(text: &str) -> Result<Vec<ButtonId>, String> {
    let body = text
        .strip_prefix("@Variant(")
        .and_then(|v| v.strip_suffix(')'))
        .ok_or("unterminated legacy variant")?;
    let bytes: Vec<u8> = body
        .chars()
        .map(|c| u8::try_from(c as u32).map_err(|_| "legacy variant contains non-byte character"))
        .collect::<Result<_, _>>()?;
    let header = b"\0\0\0\x7f\0\0\0\x0bQList<int>\0";
    let payload = bytes
        .strip_prefix(header.as_slice())
        .ok_or("unsupported legacy variant; expected example QList<int> header")?;
    let count_bytes: [u8; 4] = payload
        .get(..4)
        .ok_or("truncated legacy list count")?
        .try_into()
        .map_err(|_| "invalid count")?;
    let count = u32::from_be_bytes(count_bytes) as usize;
    let data = &payload[4..];
    if data.len() % 4 != 0 || count != data.len() / 4 {
        return Err("legacy list count does not match payload length".into());
    }
    Ok(data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| ButtonId(i32::from_be_bytes(*bytes)))
        .collect())
}
