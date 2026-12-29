#![forbid(unsafe_code)]

mod ini;
mod settings;

pub use settings::{ButtonId, Color, EditorConfig};

use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: Option<usize>,
    pub section: String,
    pub key: Option<String>,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.section)?;
        if let Some(key) = &self.key {
            write!(f, " {key}")?;
        }
        if let Some(line) = self.line {
            write!(f, " (line {line})")?;
        }
        write!(f, ": {}", self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    String(String),
    StringList(Vec<String>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            Self::StringList(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    raw: String,
    value: Option<Value>,
    line: usize,
}

impl Entry {
    pub fn raw_value(&self) -> &str {
        &self.raw
    }

    pub fn value(&self) -> Option<&Value> {
        self.value.as_ref()
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    original: Option<String>,
    sections: BTreeMap<String, BTreeMap<String, Entry>>,
    unparsed: BTreeMap<String, Vec<String>>,
    diagnostics: Vec<Diagnostic>,
    editor: EditorConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            original: None,
            sections: BTreeMap::from([("General".into(), BTreeMap::new())]),
            unparsed: BTreeMap::new(),
            diagnostics: Vec::new(),
            editor: EditorConfig::default(),
        }
    }
}

impl Config {
    pub fn from_ini(input: &str) -> Result<Self, ConfigError> {
        if input.contains('\0') {
            return Err(ConfigError(
                "literal NUL in INI input; use \\0 instead".into(),
            ));
        }
        let mut config = Self::default();
        ini::parse(input, &mut config);
        config.editor = settings::load(&config.sections, &mut config.diagnostics);
        config.original = Some(input.into());
        Ok(config)
    }

    pub fn editor(&self) -> &EditorConfig {
        &self.editor
    }

    pub fn sections(&self) -> &BTreeMap<String, BTreeMap<String, Entry>> {
        &self.sections
    }

    pub fn entry(&self, section: &str, key: &str) -> Option<&Entry> {
        self.sections.get(section)?.get(key)
    }

    pub fn shortcut(&self, action: &str) -> Option<&str> {
        self.entry("Shortcuts", action)?.value()?.as_str()
    }

    pub fn validate(&self) -> Vec<Diagnostic> {
        self.diagnostics.clone()
    }

    pub fn to_ini(&self) -> String {
        self.original.clone().unwrap_or_else(|| self.canonical())
    }

    pub fn with_value(&self, section: &str, key: &str, value: Value) -> Result<Self, ConfigError> {
        if section.is_empty() || key.is_empty() || section.contains('\0') || key.contains('\0') {
            return Err(ConfigError(
                "section and key must be nonempty and contain no NUL".into(),
            ));
        }
        let mut edited = self.clone();
        edited.sections.entry(section.into()).or_default().insert(
            key.into(),
            Entry {
                raw: ini::encode_value(&value),
                value: Some(value),
                line: 0,
            },
        );
        let mut result = Self::from_ini(&edited.canonical())?;
        result.original = None;
        Ok(result)
    }

    fn canonical(&self) -> String {
        let mut output = String::new();
        for (section, entries) in &self.sections {
            if !output.is_empty() {
                output.push('\n');
            }
            output.push('[');
            output.push_str(&ini::encode_name(section));
            output.push_str("]\n");
            for (key, entry) in entries {
                output.push_str(&ini::encode_name(key));
                output.push('=');
                output.push_str(&entry.raw);
                output.push('\n');
            }
            if let Some(lines) = self.unparsed.get(section) {
                for line in lines {
                    output.push_str(line);
                    output.push('\n');
                }
            }
        }
        output
    }
}
