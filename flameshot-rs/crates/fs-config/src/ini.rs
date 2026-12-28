use crate::{Config, Diagnostic, Entry, Value};

pub(crate) fn parse(input: &str, config: &mut Config) {
    let mut section = "General".to_string();
    for (index, original) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = index + 1;
        let text = original.trim();
        if text.is_empty() || text.starts_with(';') || text.starts_with('#') {
            continue;
        }
        let result: Result<(), String> = if let Some(header) = text.strip_prefix('[') {
            match header.split_once(']') {
                Some((name, tail)) if tail.trim().is_empty() || tail.trim().starts_with(';') => {
                    match decode_name(name) {
                        Ok(name) if !name.is_empty() => {
                            section = name;
                            config.sections.entry(section.clone()).or_default();
                            continue;
                        }
                        _ => Err("invalid section name".to_string()),
                    }
                }
                _ => Err("malformed section header".to_string()),
            }
        } else if let Some((key, raw)) = text.split_once('=') {
            match decode_name(key.trim()) {
                Ok(key) if !key.is_empty() => {
                    let raw = raw.trim().to_string();
                    let value = match decode_value(&raw) {
                        Ok(value) => Some(value),
                        Err(message) => {
                            config.diagnostics.push(Diagnostic {
                                line: Some(line),
                                section: section.clone(),
                                key: Some(key.clone()),
                                message,
                            });
                            None
                        }
                    };
                    if config
                        .sections
                        .entry(section.clone())
                        .or_default()
                        .insert(key.clone(), Entry { raw, value, line })
                        .is_some()
                    {
                        config.diagnostics.push(Diagnostic {
                            line: Some(line),
                            section: section.clone(),
                            key: Some(key),
                            message: "duplicate key; last value takes precedence".into(),
                        });
                    }
                    continue;
                }
                _ => Err("invalid key name".to_string()),
            }
        } else {
            Err("expected key=value".to_string())
        };
        if let Err(message) = result {
            config.diagnostics.push(Diagnostic {
                line: Some(line),
                section: section.clone(),
                key: None,
                message,
            });
            config
                .unparsed
                .entry(section.clone())
                .or_default()
                .push(original.into());
        }
    }
}

pub(crate) fn decode_value(raw: &str) -> Result<Value, String> {
    let mut quoted = false;
    let mut escaped = false;
    let mut start = 0;
    let mut parts = Vec::new();
    let mut end = raw.len();
    for (index, c) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(decode_string(raw[start..index].trim())?);
                start = index + 1;
            }
            ';' if !quoted => {
                end = index;
                break;
            }
            _ => {}
        }
    }
    if quoted {
        return Err("unterminated quoted string".into());
    }
    parts.push(decode_string(raw[start..end].trim())?);
    if parts.len() == 1 {
        let value = parts.pop().unwrap_or_default();
        if value == "@Invalid()" && !raw.trim_start_matches('"').starts_with("@@") {
            Ok(Value::StringList(Vec::new()))
        } else {
            Ok(Value::String(value))
        }
    } else {
        Ok(Value::StringList(parts))
    }
}

fn decode_string(raw: &str) -> Result<String, String> {
    let mut output = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            continue;
        }
        if c != '\\' {
            output.push(c);
            continue;
        }
        let escaped = chars.next().ok_or("trailing backslash in value")?;
        let decoded = match escaped {
            'a' => '\u{7}',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\u{b}',
            '\\' => '\\',
            '"' => '"',
            ',' => ',',
            ';' => ';',
            'x' | '0'..='7' => {
                let radix = if escaped == 'x' { 16 } else { 8 };
                let mut digits = String::new();
                if escaped != 'x' {
                    digits.push(escaped);
                }
                let max = if radix == 16 { 4 } else { 3 };
                while digits.len() < max && chars.peek().is_some_and(|c| c.is_digit(radix)) {
                    digits.push(chars.next().unwrap());
                }
                if digits.is_empty() {
                    return Err("hex escape needs at least one digit".into());
                }
                let code =
                    u32::from_str_radix(&digits, radix).map_err(|_| "invalid numeric escape")?;
                char::from_u32(code).ok_or("escape is not a Unicode scalar value")?
            }
            _ => return Err(format!("unsupported escape \\{escaped}")),
        };
        output.push(decoded);
    }
    if output.starts_with("@@") {
        output.remove(0);
    }
    Ok(output)
}

pub(crate) fn encode_value(value: &Value) -> String {
    match value {
        Value::String(value) => encode_string(value),
        Value::StringList(values) if values.is_empty() => "@Invalid()".into(),
        Value::StringList(values) => values
            .iter()
            .map(|s| encode_string(s))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn encode_string(value: &str) -> String {
    let mut output = String::from("\"");
    if value.starts_with('@') {
        output.push('@');
    }
    for c in value.chars() {
        match c {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c.is_control() => output.push_str(&format!("\\x{:04x}", c as u32)),
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

pub(crate) fn encode_name(name: &str) -> String {
    let mut output = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"_-./".contains(&byte) {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn decode_name(name: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut input = name.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let a = input
                .next()
                .and_then(|c| (c as char).to_digit(16))
                .ok_or("bad name escape")?;
            let b = input
                .next()
                .and_then(|c| (c as char).to_digit(16))
                .ok_or("bad name escape")?;
            bytes.push((a * 16 + b) as u8);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).map_err(|_| "name is not UTF-8".into())
}
