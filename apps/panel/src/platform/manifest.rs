//! The declarative extension manifest (`extension.json`).
//!
//! An extension declares pages, sections and widgets, and may name a
//! JavaScript script provider for dynamic pages and action handlers. The
//! script runs in the separate `denial-panel-js` QuickJS helper process; the
//! panel never embeds an interpreter or loads native code. Actions name a
//! program or handler, never a shell command line. Everything is bounded and
//! validated here before an extension can be shown or installed.

use std::collections::BTreeMap;
use std::path::PathBuf;

use denial_look::words::Language;
use serde_json::Value;

pub const SCHEMA_VERSION: u32 = 1;
pub const MANIFEST_FILE: &str = "extension.json";
pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
pub const MAX_PAGES: usize = 64;
pub const MAX_SECTIONS: usize = 32;
pub const MAX_ITEMS_PER_SECTION: usize = 64;
pub const MAX_ITEMS: usize = 512;
pub const MAX_CHOICE_OPTIONS: usize = 6;
pub const MAX_CURVE_POINTS: usize = 32;
pub const MAX_LIST_ROWS: usize = 32;
pub const MAX_TEXT_LENGTH: usize = 256;
pub const MAX_PLACEHOLDER_BYTES: usize = 200;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_BYTES: usize = 4096;
const MAX_ID_BYTES: usize = 128;
const MAX_TITLE_BYTES: usize = 200;
const MAX_TEXT_BYTES: usize = 1000;
const MAX_VERSION_BYTES: usize = 64;
const MAX_ICON_BYTES: usize = 64;
const MAX_UNIT_BYTES: usize = 24;
pub const MAX_LOCALES_PER_TEXT: usize = 16;
const MAX_LOCALE_BYTES: usize = 35;

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: Localized,
    pub description: Option<Localized>,
    pub version: Option<String>,
    pub icon: Option<String>,
    /// Optional script provider that supplies dynamic pages and handles
    /// actions with a `handler` instead of a `command`.
    pub script: Option<ScriptProvider>,
    /// Whether the script supplies pages (and is re-run when values change).
    /// A manifest without `pages` is dynamic automatically.
    pub dynamic: bool,
    pub pages: Vec<Page>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: String,
    pub title: Localized,
    pub description: Option<Localized>,
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: Option<Localized>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: Localized,
    pub description: Option<Localized>,
    pub widget: Widget,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    Toggle {
        default: bool,
    },
    Choice {
        options: Vec<ChoiceOption>,
        default: String,
    },
    Slider {
        min: f64,
        max: f64,
        step: f64,
        default: f64,
        unit: Option<Localized>,
    },
    Action {
        command: Option<Command>,
        handler: Option<String>,
    },
    Info {
        value: Localized,
    },
    /// A gain curve over fixed frequency positions. When `show_rows` is set,
    /// one slider per point is shown under the chart; the widget value is one
    /// number per point shared by both views.
    Curve {
        min: f64,
        max: f64,
        step: f64,
        unit: Option<Localized>,
        points: Vec<CurvePoint>,
        rows: Vec<CurveRow>,
        show_rows: bool,
        default: Vec<f64>,
    },
    /// A list of independent sliders shown in one card; the value is an
    /// object mapping row id to number.
    SliderList {
        rows: Vec<SliderRow>,
    },
    /// A single-line text input; the value is a string, at most `max_length`
    /// characters.
    Text {
        placeholder: Option<Localized>,
        default: String,
        max_length: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CurvePoint {
    pub id: String,
    pub label: Localized,
    pub x: f64,
}

/// A slider row derived from one curve point when `showRows` is set.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveRow {
    pub id: String,
    pub title: Localized,
    pub x: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: Option<Localized>,
    pub default: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SliderRow {
    pub id: String,
    pub title: Localized,
    pub description: Option<Localized>,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: Option<Localized>,
    pub default: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceOption {
    pub value: String,
    pub label: Localized,
}

/// A string in one or more languages. A plain manifest string is used for
/// every language; an object maps BCP-47-like tags (`en`, `zh-Hans`,
/// `zh-CN`, …) to text. Resolution picks the current language, its base
/// language, English, or the first entry, in that order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Localized {
    /// Lowercased language tag -> text. A plain string is stored as `en`.
    entries: BTreeMap<String, String>,
}

impl Localized {
    pub fn plain(text: impl Into<String>) -> Self {
        let mut entries = BTreeMap::new();
        entries.insert("en".to_owned(), text.into());
        Self { entries }
    }

    /// The text for `language`.
    pub fn resolve(&self, language: Language) -> &str {
        let tag = match language {
            Language::English => "en",
            Language::Chinese => "zh-hans",
        };
        let base = tag.split('-').next().unwrap_or(tag);
        if let Some(text) = self.entries.get(tag) {
            return text;
        }
        if let Some(text) = self.entries.get(base) {
            return text;
        }
        if let Some((_, text)) = self
            .entries
            .iter()
            .find(|(key, _)| key.split('-').next() == Some(base))
        {
            return text;
        }
        if let Some(text) = self.entries.get("en") {
            return text;
        }
        if let Some((_, text)) = self
            .entries
            .iter()
            .find(|(key, _)| key.split('-').next() == Some("en"))
        {
            return text;
        }
        self.entries
            .values()
            .next()
            .map(String::as_str)
            .unwrap_or("")
    }

    /// Every language's text, for tests and diagnostics.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.entries.values().map(String::as_str)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// How an extension runs its script provider: a JavaScript entry file run in
/// the separate `denial-panel-js` QuickJS helper process.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptProvider {
    pub entry: String,
}

impl Manifest {
    /// Finds an item by its extension-wide unique id.
    pub fn find_item(&self, id: &str) -> Option<&Item> {
        self.pages
            .iter()
            .flat_map(|page| page.sections.iter())
            .flat_map(|section| section.items.iter())
            .find(|item| item.id == id)
    }

    /// Finds a page by id.
    pub fn find_page(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    /// All items in page order.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.pages
            .iter()
            .flat_map(|page| page.sections.iter())
            .flat_map(|section| section.items.iter())
    }
}

impl Item {
    /// The value a toggle, choice, slider, curve, slider-list or text has
    /// before the user changes it. Info and action items have no stored value.
    pub fn default_value(&self) -> Option<Value> {
        match &self.widget {
            Widget::Toggle { default } => Some(Value::Bool(*default)),
            Widget::Choice { default, .. } => Some(Value::String(default.clone())),
            Widget::Slider { default, .. } => Some(Value::from(*default)),
            Widget::Curve { default, .. } => Some(Value::Array(
                default.iter().map(|value| Value::from(*value)).collect(),
            )),
            Widget::SliderList { rows } => Some(Value::Object(
                rows.iter()
                    .map(|row| (row.id.clone(), Value::from(row.default)))
                    .collect(),
            )),
            Widget::Text { default, .. } => Some(Value::String(default.clone())),
            Widget::Action { .. } | Widget::Info { .. } => None,
        }
    }

    /// Returns `value` coerced to the item's type and bounds, or `None` when
    /// it is not a valid value for this widget.
    pub fn coerce_value(&self, value: &Value) -> Option<Value> {
        match &self.widget {
            Widget::Toggle { .. } => value.as_bool().map(Value::Bool),
            Widget::Choice { options, .. } => value
                .as_str()
                .filter(|text| options.iter().any(|option| option.value == *text))
                .map(|text| Value::String(text.to_owned())),
            Widget::Slider { min, max, .. } => value
                .as_f64()
                .filter(|number| number.is_finite() && (*min..=*max).contains(number))
                .map(Value::from),
            Widget::Curve {
                min,
                max,
                step,
                points,
                rows,
                ..
            } => {
                let array = value.as_array()?;
                let expected = curve_len(points, rows);
                if array.len() != expected {
                    return None;
                }
                let mut coerced = Vec::with_capacity(expected);
                for (index, item) in array.iter().enumerate() {
                    let number = item.as_f64().filter(|number| number.is_finite())?;
                    let (low, high, step) = match rows.get(index) {
                        Some(row) => (row.min, row.max, row.step),
                        None => (*min, *max, *step),
                    };
                    if number < low || number > high {
                        return None;
                    }
                    let snapped = snap(number, low, high, step);
                    coerced.push(Value::from(snapped));
                }
                Some(Value::Array(coerced))
            }
            Widget::SliderList { rows } => {
                let object = value.as_object()?;
                if object
                    .keys()
                    .any(|key| !rows.iter().any(|row| row.id == *key))
                {
                    return None;
                }
                let mut coerced = serde_json::Map::with_capacity(rows.len());
                for row in rows {
                    let number = match object.get(&row.id) {
                        Some(item) => {
                            let number = item.as_f64().filter(|number| number.is_finite())?;
                            if number < row.min || number > row.max {
                                return None;
                            }
                            number
                        }
                        None => row.default,
                    };
                    coerced.insert(
                        row.id.clone(),
                        Value::from(snap(number, row.min, row.max, row.step)),
                    );
                }
                Some(Value::Object(coerced))
            }
            Widget::Text { max_length, .. } => value.as_str().map(|text| {
                Value::String(
                    text.chars()
                        .filter(|character| !character.is_control())
                        .take(*max_length)
                        .collect(),
                )
            }),
            Widget::Action { .. } | Widget::Info { .. } => None,
        }
    }

    /// The text an info row shows, or the formatted value of a control.
    pub fn value_text(&self, value: &Value, language: Language) -> Option<String> {
        match &self.widget {
            Widget::Info { value } => Some(value.resolve(language).to_owned()),
            Widget::Toggle { .. } => value.as_bool().map(|on| on.to_string()),
            Widget::Choice { .. } => value.as_str().map(str::to_owned),
            Widget::Slider { unit, .. } => value
                .as_f64()
                .map(|number| format_value(number, unit.as_ref(), language)),
            Widget::Curve { .. } | Widget::SliderList { .. } => {
                Some(serde_json::to_string(value).unwrap_or_default())
            }
            Widget::Text { .. } => value.as_str().map(str::to_owned),
            Widget::Action { .. } => None,
        }
    }
}

/// How many numbers a curve value holds: one per row when rows are named,
/// otherwise one per point.
pub(crate) fn curve_len(points: &[CurvePoint], rows: &[CurveRow]) -> usize {
    if rows.is_empty() {
        points.len()
    } else {
        rows.len()
    }
}

/// Clamps `number` into `min..=max` and snaps it to a multiple of `step`
/// counted from `min`, the same rule the slider uses.
pub(crate) fn snap(number: f64, min: f64, max: f64, step: f64) -> f64 {
    if !number.is_finite() {
        return min;
    }
    let clamped = number.clamp(min, max);
    if !step.is_finite() || step <= 0.0 {
        return clamped;
    }
    let snapped = min + ((clamped - min) / step).round() * step;
    if !snapped.is_finite() {
        return clamped;
    }
    snapped.clamp(min, max)
}

/// Formats a slider or row number for display: the number, then its unit.
pub(crate) fn format_value(number: f64, unit: Option<&Localized>, language: Language) -> String {
    let shown = format_number(number);
    match unit.map(|unit| unit.resolve(language)) {
        Some("%") => format!("{shown}%"),
        Some(unit) if !unit.is_empty() => format!("{shown} {unit}"),
        _ => shown,
    }
}

pub(crate) fn format_number(number: f64) -> String {
    if number.is_finite() && number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else {
        let text = format!("{number:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// Validates and parses `extension.json` bytes.
pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "extension.json is {} bytes, above the {MAX_MANIFEST_BYTES} byte limit",
            bytes.len()
        ));
    }
    let root: Value =
        serde_json::from_slice(bytes).map_err(|error| format!("not valid JSON: {error}"))?;
    parse_value(&root)
}

fn parse_value(root: &Value) -> Result<Manifest, String> {
    let object = as_object(root, "extension")?;
    let version = object
        .get("schema_version")
        .ok_or_else(|| "schema_version is required".to_owned())?;
    let version = version
        .as_u64()
        .ok_or_else(|| "schema_version must be an integer".to_owned())?;
    if version != SCHEMA_VERSION as u64 {
        return Err(format!(
            "schema_version {version} is not one this panel reads (expected {SCHEMA_VERSION})"
        ));
    }
    let id = required_string(object, "id", MAX_ID_BYTES)?;
    validate_extension_id(&id)?;
    let name = required_localized(object, "name", MAX_TITLE_BYTES)?;
    let description = optional_localized(object, "description", MAX_TEXT_BYTES)?;
    let version = optional_string(object, "version", MAX_VERSION_BYTES)?;
    let icon = optional_string(object, "icon", MAX_ICON_BYTES)?;
    if let Some(icon) = &icon
        && !icon
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err("icon must use only letters, digits, '-' and '_'".to_owned());
    }
    let script = match object.get("script") {
        None => None,
        Some(value) => Some(parse_script(value, "script")?),
    };
    let dynamic = match object.get("dynamic") {
        None => script.is_some() && !object.contains_key("pages"),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| "dynamic must be a boolean".to_owned())?,
    };
    if dynamic && script.is_none() {
        return Err("dynamic requires a script".to_owned());
    }
    let pages = match object.get("pages") {
        Some(pages_value) => parse_pages(pages_value)?,
        None if dynamic => Vec::new(),
        None => {
            return Err("pages is required unless the extension has a dynamic script".to_owned());
        }
    };
    if script.is_none() {
        for page in &pages {
            for section in &page.sections {
                for item in &section.items {
                    if matches!(
                        item.widget,
                        Widget::Action {
                            handler: Some(_),
                            ..
                        }
                    ) {
                        return Err(format!(
                            "item {:?} uses a script handler but the extension has no script",
                            item.id
                        ));
                    }
                }
            }
        }
    }
    Ok(Manifest {
        id,
        name,
        description,
        version,
        icon,
        script,
        dynamic,
        pages,
    })
}

/// Validates and parses a `pages` array from a manifest or a script's
/// `describe` response.
pub fn parse_pages(pages_value: &Value) -> Result<Vec<Page>, String> {
    let pages_array = pages_value
        .as_array()
        .ok_or_else(|| "pages must be an array".to_owned())?;
    if pages_array.is_empty() || pages_array.len() > MAX_PAGES {
        return Err(format!("pages must hold 1 to {MAX_PAGES} entries"));
    }
    let mut pages = Vec::with_capacity(pages_array.len());
    let mut page_ids = std::collections::HashSet::new();
    let mut item_ids = std::collections::HashSet::new();
    let mut total_items = 0usize;
    for (page_ix, page_value) in pages_array.iter().enumerate() {
        let page = parse_page(page_value, page_ix)?;
        if !page_ids.insert(page.id.clone()) {
            return Err(format!("duplicate page id {:?}", page.id));
        }
        for section in &page.sections {
            total_items += section.items.len();
            if total_items > MAX_ITEMS {
                return Err(format!("extension has more than {MAX_ITEMS} items"));
            }
            for item in &section.items {
                if !item_ids.insert(item.id.clone()) {
                    return Err(format!("duplicate item id {:?}", item.id));
                }
            }
        }
        pages.push(page);
    }
    Ok(pages)
}

fn parse_page(value: &Value, index: usize) -> Result<Page, String> {
    let context = format!("pages[{index}]");
    let object = as_object(value, &context)?;
    let id = required_string(object, "id", MAX_ID_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    validate_item_id(&id).map_err(|error| format!("{context}: {error}"))?;
    let title = required_localized(object, "title", MAX_TITLE_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let description = optional_localized(object, "description", MAX_TEXT_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let sections_value = object
        .get("sections")
        .ok_or_else(|| format!("{context}: sections is required"))?;
    let sections_array = sections_value
        .as_array()
        .ok_or_else(|| format!("{context}: sections must be an array"))?;
    if sections_array.is_empty() || sections_array.len() > MAX_SECTIONS {
        return Err(format!(
            "{context}: sections must hold 1 to {MAX_SECTIONS} entries"
        ));
    }
    let mut sections = Vec::with_capacity(sections_array.len());
    for (section_ix, section_value) in sections_array.iter().enumerate() {
        sections.push(parse_section(
            section_value,
            &format!("{context}.sections[{section_ix}]"),
        )?);
    }
    Ok(Page {
        id,
        title,
        description,
        sections,
    })
}

fn parse_section(value: &Value, context: &str) -> Result<Section, String> {
    let object = as_object(value, context)?;
    let title = optional_localized(object, "title", MAX_TITLE_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let items_value = object
        .get("items")
        .ok_or_else(|| format!("{context}: items is required"))?;
    let items_array = items_value
        .as_array()
        .ok_or_else(|| format!("{context}: items must be an array"))?;
    if items_array.is_empty() || items_array.len() > MAX_ITEMS_PER_SECTION {
        return Err(format!(
            "{context}: items must hold 1 to {MAX_ITEMS_PER_SECTION} entries"
        ));
    }
    let mut items = Vec::with_capacity(items_array.len());
    for (item_ix, item_value) in items_array.iter().enumerate() {
        items.push(parse_item(
            item_value,
            &format!("{context}.items[{item_ix}]"),
        )?);
    }
    Ok(Section { title, items })
}

fn parse_item(value: &Value, context: &str) -> Result<Item, String> {
    let object = as_object(value, context)?;
    let id = required_string(object, "id", MAX_ID_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    validate_item_id(&id).map_err(|error| format!("{context}: {error}"))?;
    let title = required_localized(object, "title", MAX_TITLE_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let description = optional_localized(object, "description", MAX_TEXT_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let kind =
        required_string(object, "type", 32).map_err(|error| format!("{context}: {error}"))?;
    let widget = match kind.as_str() {
        "toggle" => {
            let default = match object.get("default") {
                None => false,
                Some(value) => value
                    .as_bool()
                    .ok_or_else(|| format!("{context}: toggle default must be a boolean"))?,
            };
            Widget::Toggle { default }
        }
        "choice" => {
            let options_value = object
                .get("options")
                .ok_or_else(|| format!("{context}: choice options are required"))?;
            let options_array = options_value
                .as_array()
                .ok_or_else(|| format!("{context}: choice options must be an array"))?;
            if !(2..=MAX_CHOICE_OPTIONS).contains(&options_array.len()) {
                return Err(format!(
                    "{context}: choice options must hold 2 to {MAX_CHOICE_OPTIONS} entries"
                ));
            }
            let mut options = Vec::with_capacity(options_array.len());
            for (option_ix, option_value) in options_array.iter().enumerate() {
                let option_context = format!("{context}.options[{option_ix}]");
                let option_map = as_object(option_value, &option_context)?;
                let value = required_string(option_map, "value", 128)
                    .map_err(|error| format!("{option_context}: {error}"))?;
                let label = required_localized(option_map, "label", MAX_TITLE_BYTES)
                    .map_err(|error| format!("{option_context}: {error}"))?;
                if options
                    .iter()
                    .any(|existing: &ChoiceOption| existing.value == value)
                {
                    return Err(format!("{context}: duplicate choice value {value:?}"));
                }
                options.push(ChoiceOption { value, label });
            }
            let default = required_string(object, "default", 128)
                .map_err(|error| format!("{context}: {error}"))?;
            if !options.iter().any(|option| option.value == default) {
                return Err(format!(
                    "{context}: choice default {default:?} is not one of the options"
                ));
            }
            Widget::Choice { options, default }
        }
        "slider" => {
            let min = required_f64(object, "min", context)?;
            let max = required_f64(object, "max", context)?;
            let step = match object.get("step") {
                None => 1.0,
                Some(value) => value
                    .as_f64()
                    .filter(|value| value.is_finite() && *value > 0.0)
                    .ok_or_else(|| format!("{context}: slider step must be a positive number"))?,
            };
            let default = required_f64(object, "default", context)?;
            if !min.is_finite() || !max.is_finite() || min >= max {
                return Err(format!("{context}: slider min must be below max"));
            }
            if !(min..=max).contains(&default) {
                return Err(format!("{context}: slider default is outside min..=max"));
            }
            if (max - min) / step > 100_000.0 {
                return Err(format!("{context}: slider has too many steps"));
            }
            let unit = optional_localized(object, "unit", MAX_UNIT_BYTES)
                .map_err(|error| format!("{context}: {error}"))?;
            Widget::Slider {
                min,
                max,
                step,
                default,
                unit,
            }
        }
        "action" => {
            let command = match object.get("command") {
                None => None,
                Some(value) => Some(parse_command(value, &format!("{context}.command"))?),
            };
            let handler = optional_string(object, "handler", 128)
                .map_err(|error| format!("{context}: {error}"))?;
            if let Some(handler) = &handler {
                validate_item_id(handler).map_err(|error| format!("{context}: handler {error}"))?;
            }
            match (&command, &handler) {
                (Some(_), Some(_)) => {
                    return Err(format!(
                        "{context}: action must have either command or handler, not both"
                    ));
                }
                (None, None) => {
                    return Err(format!("{context}: action needs command or handler"));
                }
                _ => {}
            }
            Widget::Action { command, handler }
        }
        "info" => {
            let value = required_localized(object, "value", MAX_TEXT_BYTES)
                .map_err(|error| format!("{context}: {error}"))?;
            Widget::Info { value }
        }
        "curve" => parse_curve(object, context)?,
        "slider-list" => parse_slider_list(object, context)?,
        "text" => parse_text(object, context)?,
        other => {
            return Err(format!(
                "{context}: unknown item type {other:?} (expected toggle, choice, slider, action, info, curve, slider-list or text)"
            ));
        }
    };
    Ok(Item {
        id,
        title,
        description,
        widget,
    })
}

fn parse_curve(object: &serde_json::Map<String, Value>, context: &str) -> Result<Widget, String> {
    let min = required_f64(object, "min", context)?;
    let max = required_f64(object, "max", context)?;
    if !min.is_finite() || !max.is_finite() || min >= max {
        return Err(format!("{context}: curve min must be below max"));
    }
    let step = optional_positive_step(object, context, "curve")?;
    let unit = optional_localized(object, "unit", MAX_UNIT_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let points_value = object
        .get("points")
        .ok_or_else(|| format!("{context}: curve points are required"))?;
    let points_array = points_value
        .as_array()
        .ok_or_else(|| format!("{context}: curve points must be an array"))?;
    if points_array.is_empty() || points_array.len() > MAX_CURVE_POINTS {
        return Err(format!(
            "{context}: curve points must hold 1 to {MAX_CURVE_POINTS} entries"
        ));
    }
    let mut points = Vec::with_capacity(points_array.len());
    let mut point_ids = std::collections::HashSet::new();
    for (index, point_value) in points_array.iter().enumerate() {
        let point_context = format!("{context}.points[{index}]");
        let point_map = as_object(point_value, &point_context)?;
        let id = required_string(point_map, "id", MAX_ID_BYTES)
            .map_err(|error| format!("{point_context}: {error}"))?;
        validate_row_id(&id).map_err(|error| format!("{point_context}: {error}"))?;
        if !point_ids.insert(id.clone()) {
            return Err(format!("{context}: duplicate curve point id {id:?}"));
        }
        let label = match point_map.get("label") {
            Some(_) => required_localized(point_map, "label", MAX_TITLE_BYTES)
                .map_err(|error| format!("{point_context}: {error}"))?,
            None => Localized::plain(id.clone()),
        };
        let x = required_f64(point_map, "x", &point_context)?;
        if !x.is_finite() || x <= 0.0 {
            return Err(format!(
                "{point_context}: x must be a positive frequency in Hz"
            ));
        }
        points.push(CurvePoint { id, label, x });
    }
    let show_rows = match object.get("showRows") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("{context}: curve showRows must be a boolean"))?,
    };
    let default_array = object
        .get("default")
        .ok_or_else(|| format!("{context}: curve default is required"))?
        .as_array()
        .ok_or_else(|| format!("{context}: curve default must be an array of numbers"))?;
    if default_array.len() != points.len() {
        return Err(format!(
            "{context}: curve default must hold {} numbers",
            points.len()
        ));
    }
    let mut defaults = Vec::with_capacity(points.len());
    for (index, item) in default_array.iter().enumerate() {
        let number = item
            .as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| format!("{context}: curve default[{index}] must be a number"))?;
        if !(min..=max).contains(&number) {
            return Err(format!(
                "{context}: curve default[{index}] is outside min..=max"
            ));
        }
        defaults.push(snap(number, min, max, step));
    }
    // Keep points ordered by frequency so the curve reads left to right; each
    // default value moves with its point.
    let mut paired: Vec<(CurvePoint, f64)> = points.into_iter().zip(defaults).collect();
    paired.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let (points, defaults): (Vec<CurvePoint>, Vec<f64>) = paired.into_iter().unzip();
    let rows = if show_rows {
        points
            .iter()
            .enumerate()
            .map(|(index, point)| CurveRow {
                id: point.id.clone(),
                title: point.label.clone(),
                x: point.x,
                min,
                max,
                step,
                unit: unit.clone(),
                default: defaults[index],
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(Widget::Curve {
        min,
        max,
        step,
        unit,
        points,
        rows,
        show_rows,
        default: defaults,
    })
}

fn parse_slider_list(
    object: &serde_json::Map<String, Value>,
    context: &str,
) -> Result<Widget, String> {
    let rows_value = object
        .get("rows")
        .ok_or_else(|| format!("{context}: slider-list rows are required"))?;
    let rows_array = rows_value
        .as_array()
        .ok_or_else(|| format!("{context}: slider-list rows must be an array"))?;
    if rows_array.is_empty() || rows_array.len() > MAX_LIST_ROWS {
        return Err(format!(
            "{context}: slider-list rows must hold 1 to {MAX_LIST_ROWS} entries"
        ));
    }
    let mut rows = Vec::with_capacity(rows_array.len());
    let mut seen = std::collections::HashSet::new();
    for (index, row_value) in rows_array.iter().enumerate() {
        let row = parse_slider_row(row_value, &format!("{context}.rows[{index}]"))?;
        if !seen.insert(row.id.clone()) {
            return Err(format!(
                "{context}: duplicate slider-list row id {:?}",
                row.id
            ));
        }
        rows.push(SliderRow {
            id: row.id,
            title: row.title,
            description: row.description,
            min: row.min,
            max: row.max,
            step: row.step,
            unit: row.unit,
            default: row.default,
        });
    }
    Ok(Widget::SliderList { rows })
}

/// One slider row shared by `slider-list` rows and optional `curve` rows.
struct ParsedRow {
    id: String,
    title: Localized,
    description: Option<Localized>,
    min: f64,
    max: f64,
    step: f64,
    unit: Option<Localized>,
    default: f64,
}

fn parse_slider_row(value: &Value, context: &str) -> Result<ParsedRow, String> {
    let map = as_object(value, context)?;
    let id =
        required_string(map, "id", MAX_ID_BYTES).map_err(|error| format!("{context}: {error}"))?;
    validate_row_id(&id).map_err(|error| format!("{context}: {error}"))?;
    let title = required_localized(map, "title", MAX_TITLE_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let description = optional_localized(map, "description", MAX_TEXT_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    let min = required_f64(map, "min", context)?;
    let max = required_f64(map, "max", context)?;
    if !min.is_finite() || !max.is_finite() || min >= max {
        return Err(format!("{context}: row min must be below max"));
    }
    let step = optional_positive_step(map, context, "row")?;
    if (max - min) / step > 100_000.0 {
        return Err(format!("{context}: row has too many steps"));
    }
    let default = required_f64(map, "default", context)?;
    if !(min..=max).contains(&default) {
        return Err(format!("{context}: row default is outside min..=max"));
    }
    let unit = optional_localized(map, "unit", MAX_UNIT_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    Ok(ParsedRow {
        id,
        title,
        description,
        min,
        max,
        step,
        unit,
        default: snap(default, min, max, step),
    })
}

fn parse_text(object: &serde_json::Map<String, Value>, context: &str) -> Result<Widget, String> {
    let default = match object.get("default") {
        None | Some(Value::Null) => String::new(),
        Some(value) => value
            .as_str()
            .ok_or_else(|| format!("{context}: text default must be a string"))?
            .to_owned(),
    };
    let max_length = match object.get("maxLength") {
        None => MAX_TEXT_LENGTH,
        Some(value) => {
            let number = value
                .as_u64()
                .filter(|number| (1..=MAX_TEXT_LENGTH as u64).contains(number))
                .ok_or_else(|| {
                    format!(
                        "{context}: text maxLength must be an integer between 1 and {MAX_TEXT_LENGTH}"
                    )
                })?;
            number as usize
        }
    };
    if default.chars().count() > max_length {
        return Err(format!(
            "{context}: text default is longer than maxLength {max_length}"
        ));
    }
    if default.chars().any(char::is_control) {
        return Err(format!(
            "{context}: text default must not contain control characters"
        ));
    }
    let placeholder = optional_localized(object, "placeholder", MAX_PLACEHOLDER_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    Ok(Widget::Text {
        placeholder,
        default,
        max_length,
    })
}

fn optional_positive_step(
    object: &serde_json::Map<String, Value>,
    context: &str,
    what: &str,
) -> Result<f64, String> {
    match object.get("step") {
        None => Ok(1.0),
        Some(value) => value
            .as_f64()
            .filter(|value| value.is_finite() && *value > 0.0)
            .ok_or_else(|| format!("{context}: {what} step must be a positive number")),
    }
}

/// Row and point ids use the item id syntax but cannot name object keys that
/// are not plain row ids.
fn validate_row_id(id: &str) -> Result<(), String> {
    validate_item_id(id)
}

fn parse_script(value: &Value, context: &str) -> Result<ScriptProvider, String> {
    let object = as_object(value, context)?;
    for key in object.keys() {
        if key != "engine" && key != "entry" {
            return Err(format!(
                "{context}: unknown script field {key:?} (expected engine and entry)"
            ));
        }
    }
    let engine =
        required_string(object, "engine", 32).map_err(|error| format!("{context}: {error}"))?;
    if engine != "quickjs" {
        return Err(format!(
            "{context}: unknown script engine {engine:?} (expected quickjs)"
        ));
    }
    let entry = required_string(object, "entry", MAX_ARG_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    validate_script_entry(&entry).map_err(|error| format!("{context}: {error}"))?;
    Ok(ScriptProvider { entry })
}

fn validate_script_entry(entry: &str) -> Result<(), String> {
    if entry.contains('\0') {
        return Err("entry contains a NUL byte".to_owned());
    }
    let path = std::path::Path::new(entry);
    if path.is_absolute() {
        return Err(format!(
            "entry {entry:?} must be relative to the extension directory"
        ));
    }
    if entry.ends_with('/') {
        return Err(format!("entry {entry:?} must name a file"));
    }
    let segments: Vec<&str> = entry.split('/').collect();
    if segments.is_empty() {
        return Err("entry must not be empty".to_owned());
    }
    for segment in segments {
        if segment.is_empty() {
            return Err(format!("entry {entry:?} must not contain empty components"));
        }
        if segment == "." || segment == ".." {
            return Err(format!(
                "entry {entry:?} must not contain '.' or '..' components"
            ));
        }
    }
    Ok(())
}

fn parse_command(value: &Value, context: &str) -> Result<Command, String> {
    let object = as_object(value, context)?;
    let program = required_string(object, "program", MAX_ARG_BYTES)
        .map_err(|error| format!("{context}: {error}"))?;
    if program.contains('\0') {
        return Err(format!("{context}: program contains a NUL byte"));
    }
    let path = PathBuf::from(&program);
    if !path.is_absolute() {
        return Err(format!(
            "{context}: program {program:?} must be an absolute path"
        ));
    }
    if path.components().any(|part| {
        matches!(
            part,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    }) {
        return Err(format!(
            "{context}: program {program:?} must not contain '.' or '..' components"
        ));
    }
    let args = match object.get("args") {
        None => Vec::new(),
        Some(value) => {
            let array = value
                .as_array()
                .ok_or_else(|| format!("{context}: args must be an array of strings"))?;
            if array.len() > MAX_ARGS {
                return Err(format!(
                    "{context}: args may hold at most {MAX_ARGS} entries"
                ));
            }
            let mut args = Vec::with_capacity(array.len());
            for (index, arg) in array.iter().enumerate() {
                let arg = arg
                    .as_str()
                    .ok_or_else(|| format!("{context}: args[{index}] must be a string"))?;
                if arg.len() > MAX_ARG_BYTES {
                    return Err(format!(
                        "{context}: args[{index}] is longer than {MAX_ARG_BYTES} bytes"
                    ));
                }
                if arg.contains('\0') {
                    return Err(format!("{context}: args[{index}] contains a NUL byte"));
                }
                args.push(arg.to_owned());
            }
            args
        }
    };
    Ok(Command {
        program: path,
        args,
    })
}

fn as_object<'a>(
    value: &'a Value,
    context: &str,
) -> Result<&'a serde_json::Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{context} must be a JSON object"))
}

fn required_localized(
    object: &serde_json::Map<String, Value>,
    key: &str,
    max_bytes: usize,
) -> Result<Localized, String> {
    let value = object
        .get(key)
        .ok_or_else(|| format!("{key} is required"))?;
    parse_localized(value, key, max_bytes, true)?.ok_or_else(|| format!("{key} must not be empty"))
}

fn optional_localized(
    object: &serde_json::Map<String, Value>,
    key: &str,
    max_bytes: usize,
) -> Result<Option<Localized>, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => parse_localized(value, key, max_bytes, false),
    }
}

fn parse_localized(
    value: &Value,
    key: &str,
    max_bytes: usize,
    required: bool,
) -> Result<Option<Localized>, String> {
    match value {
        Value::String(text) => {
            if text.is_empty() {
                return if required {
                    Err(format!("{key} must not be empty"))
                } else {
                    Ok(None)
                };
            }
            check_text(text, max_bytes, key)?;
            Ok(Some(Localized::plain(text.clone())))
        }
        Value::Object(entries) => {
            if entries.is_empty() {
                return Err(format!(
                    "{key} must map at least one language tag to a string"
                ));
            }
            if entries.len() > MAX_LOCALES_PER_TEXT {
                return Err(format!(
                    "{key} has more than {MAX_LOCALES_PER_TEXT} translations"
                ));
            }
            let mut parsed = BTreeMap::new();
            for (locale, text) in entries {
                validate_locale(locale).map_err(|error| format!("{key}: {error}"))?;
                let text = text
                    .as_str()
                    .ok_or_else(|| format!("{key}.{locale} must be a string"))?;
                if text.is_empty() {
                    return Err(format!("{key}.{locale} must not be empty"));
                }
                check_text(text, max_bytes, &format!("{key}.{locale}"))?;
                let normalized = locale.to_ascii_lowercase();
                if parsed.insert(normalized, text.to_owned()).is_some() {
                    return Err(format!("{key} has duplicate language tag {locale:?}"));
                }
            }
            Ok(Some(Localized { entries: parsed }))
        }
        _ => Err(format!(
            "{key} must be a string or an object mapping language tags to strings"
        )),
    }
}

fn check_text(text: &str, max_bytes: usize, key: &str) -> Result<(), String> {
    if text.len() > max_bytes {
        return Err(format!("{key} is longer than {max_bytes} bytes"));
    }
    if text.chars().any(char::is_control) {
        return Err(format!("{key} must not contain control characters"));
    }
    Ok(())
}

fn validate_locale(locale: &str) -> Result<(), String> {
    if locale.is_empty() || locale.len() > MAX_LOCALE_BYTES {
        return Err(format!(
            "language tag {locale:?} must be 1 to {MAX_LOCALE_BYTES} bytes"
        ));
    }
    let mut parts = locale.split('-');
    let first = parts.next().unwrap_or_default();
    if first.len() < 2 || first.len() > 8 || !first.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(format!(
            "language tag {locale:?} must start with 2 to 8 letters"
        ));
    }
    for part in parts {
        if part.is_empty()
            || part.len() > 8
            || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return Err(format!(
                "language tag {locale:?} has an invalid subtag {part:?}"
            ));
        }
    }
    Ok(())
}

fn required_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
    max_bytes: usize,
) -> Result<String, String> {
    let value = object
        .get(key)
        .ok_or_else(|| format!("{key} is required"))?;
    let text = value
        .as_str()
        .ok_or_else(|| format!("{key} must be a string"))?;
    if text.is_empty() {
        return Err(format!("{key} must not be empty"));
    }
    if text.len() > max_bytes {
        return Err(format!("{key} is longer than {max_bytes} bytes"));
    }
    if text.chars().any(char::is_control) {
        return Err(format!("{key} must not contain control characters"));
    }
    Ok(text.to_owned())
}

fn optional_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
    max_bytes: usize,
) -> Result<Option<String>, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let text = value
                .as_str()
                .ok_or_else(|| format!("{key} must be a string"))?;
            if text.len() > max_bytes {
                return Err(format!("{key} is longer than {max_bytes} bytes"));
            }
            if text.chars().any(char::is_control) {
                return Err(format!("{key} must not contain control characters"));
            }
            Ok((!text.is_empty()).then(|| text.to_owned()))
        }
    }
}

fn required_f64(
    object: &serde_json::Map<String, Value>,
    key: &str,
    context: &str,
) -> Result<f64, String> {
    let value = object
        .get(key)
        .ok_or_else(|| format!("{context}: {key} is required"))?;
    let number = value
        .as_f64()
        .filter(|number| number.is_finite())
        .ok_or_else(|| format!("{context}: {key} must be a finite number"))?;
    if number.abs() > 1e12 {
        return Err(format!("{context}: {key} is out of range"));
    }
    Ok(number)
}

/// Extension ids become directory names, so they are conservative: a
/// reverse-domain-like name starting with a letter or digit, with only
/// letters, digits, '.', '_' and '-'.
pub fn validate_extension_id(id: &str) -> Result<(), String> {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_ID_BYTES {
        return Err(format!("extension id must be 1 to {MAX_ID_BYTES} bytes"));
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return Err("extension id must start with a letter or digit".to_owned());
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("extension id may only contain letters, digits, '.', '_' and '-'".to_owned());
    }
    if id.contains("..") {
        return Err("extension id must not contain '..'".to_owned());
    }
    Ok(())
}

/// Page and item ids share one syntax: a letter or digit followed by
/// letters, digits, '.', '_' or '-'.
pub fn validate_item_id(id: &str) -> Result<(), String> {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_ID_BYTES {
        return Err(format!("id must be 1 to {MAX_ID_BYTES} bytes"));
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return Err("id must start with a letter or digit".to_owned());
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("id may only contain letters, digits, '.', '_' and '-'".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal() -> Value {
        serde_json::json!({
            "schema_version": 1,
            "id": "org.example.hello",
            "name": "Hello",
            "pages": [{
                "id": "main",
                "title": "Main",
                "sections": [{
                    "title": "General",
                    "items": [
                        { "id": "enabled", "type": "toggle", "title": "Enabled", "default": true },
                        { "id": "mode", "type": "choice", "title": "Mode", "default": "a",
                          "options": [{"value": "a", "label": "A"}, {"value": "b", "label": "B"}] },
                        { "id": "level", "type": "slider", "title": "Level", "min": 0, "max": 10, "step": 1, "default": 4, "unit": "%" },
                        { "id": "run", "type": "action", "title": "Run", "command": {"program": "/bin/true", "args": ["{value:level}"]} },
                        { "id": "about", "type": "info", "title": "About", "value": "1.0" }
                    ]
                }]
            }]
        })
    }

    #[test]
    fn parses_a_valid_manifest() {
        let bytes = serde_json::to_vec(&minimal()).unwrap();
        let manifest = parse_manifest(&bytes).unwrap();
        assert_eq!(manifest.id, "org.example.hello");
        assert_eq!(manifest.pages.len(), 1);
        assert_eq!(
            manifest.find_item("enabled").unwrap().default_value(),
            Some(Value::Bool(true))
        );
        assert_eq!(
            manifest
                .find_item("level")
                .unwrap()
                .value_text(&Value::from(4.0), Language::English)
                .as_deref(),
            Some("4%")
        );
    }

    #[test]
    fn rejects_missing_or_wrong_schema_version() {
        let mut value = minimal();
        value.as_object_mut().unwrap().remove("schema_version");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        let mut value = minimal();
        value["schema_version"] = Value::from(2);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn rejects_relative_programs_and_bad_ids() {
        let mut value = minimal();
        value["pages"][0]["sections"][0]["items"][3]["command"]["program"] = Value::from("true");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = minimal();
        value["id"] = Value::from("../escape");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn rejects_duplicate_item_ids() {
        let mut value = minimal();
        value["pages"][0]["sections"][0]["items"][1]["id"] = Value::from("enabled");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn rejects_choice_default_not_in_options() {
        let mut value = minimal();
        value["pages"][0]["sections"][0]["items"][1]["default"] = Value::from("c");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn parses_dynamic_script_manifests_and_handlers() {
        let value = serde_json::json!({
            "schema_version": 1,
            "id": "org.example.script",
            "name": "Script",
            "script": { "engine": "quickjs", "entry": "main.js" }
        });
        let manifest = parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(manifest.dynamic);
        assert!(manifest.pages.is_empty());
        assert!(manifest.script.is_some());

        let mut value = minimal();
        value["pages"][0]["sections"][0]["items"][3] = serde_json::json!({
            "id": "run", "type": "action", "title": "Run", "handler": "apply"
        });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        value["script"] = serde_json::json!({
            "engine": "quickjs", "entry": "main.js"
        });
        let manifest = parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(!manifest.dynamic);
        assert!(matches!(
            manifest.find_item("run").unwrap().widget,
            Widget::Action {
                handler: Some(_),
                command: None
            }
        ));

        let mut value = value;
        value["dynamic"] = Value::from(true);
        let manifest = parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(manifest.dynamic);
    }

    #[test]
    fn parses_quickjs_script_provider_and_rejects_bad_forms() {
        let mut value = serde_json::json!({
            "schema_version": 1,
            "id": "org.example.js",
            "name": "JS",
            "script": { "engine": "quickjs", "entry": "main.js" }
        });
        let manifest = parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(manifest.dynamic);
        assert_eq!(
            manifest.script,
            Some(ScriptProvider {
                entry: "main.js".to_owned()
            })
        );

        value["script"] = serde_json::json!({ "engine": "quickjs", "entry": "../main.js" });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        value["script"] = serde_json::json!({ "engine": "quickjs", "entry": "/main.js" });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        value["script"] =
            serde_json::json!({ "engine": "quickjs", "entry": "main.js", "args": [] });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        value["script"] = serde_json::json!({
            "program": "/usr/bin/python3",
            "args": ["{extension_dir}/main.py"]
        });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        value["script"] = serde_json::json!({
            "engine": "quickjs",
            "entry": "main.js",
            "program": "/usr/bin/python3"
        });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
        value["script"] = serde_json::json!({ "engine": "duktape", "entry": "main.js" });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn parses_localized_text_and_resolves_the_current_language() {
        let mut value = minimal();
        value["name"] = serde_json::json!({
            "en": "Hello",
            "zh-Hans": "你好",
            "zh-CN": "你好（大陆）"
        });
        value["pages"][0]["title"] = serde_json::json!({
            "en": "Main",
            "zh": "主页"
        });
        value["pages"][0]["sections"][0]["items"][4]["value"] =
            serde_json::json!({ "en": "1.0", "zh-Hans": "1.0 版" });
        let manifest = parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(manifest.name.resolve(Language::English), "Hello");
        assert_eq!(manifest.name.resolve(Language::Chinese), "你好");
        assert_eq!(manifest.pages[0].title.resolve(Language::Chinese), "主页");
        let about = manifest.find_item("about").unwrap();
        assert_eq!(
            about.value_text(&Value::Null, Language::Chinese).as_deref(),
            Some("1.0 版")
        );
        assert_eq!(
            about.value_text(&Value::Null, Language::English).as_deref(),
            Some("1.0")
        );
        // A plain string works in every language.
        let mode = manifest.find_item("mode").unwrap();
        assert_eq!(mode.title.resolve(Language::Chinese), "Mode");
    }

    #[test]
    fn rejects_invalid_localized_objects() {
        let mut value = minimal();
        value["name"] = serde_json::json!({});
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = minimal();
        value["name"] = serde_json::json!({ "zh-Hans": 5 });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = minimal();
        value["name"] = serde_json::json!({ "not_a_tag": "Hello" });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = minimal();
        value["name"] = serde_json::json!({ "en": "", "zh-Hans": "你好" });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = minimal();
        value["name"] = serde_json::json!({ "en": "Hello", "EN": "Hello again" });
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn coerce_value_checks_type_and_range() {
        let manifest = parse_manifest(&serde_json::to_vec(&minimal()).unwrap()).unwrap();
        let level = manifest.find_item("level").unwrap();
        assert_eq!(
            level.coerce_value(&Value::from(5.0)),
            Some(Value::from(5.0))
        );
        assert_eq!(level.coerce_value(&Value::from(50.0)), None);
        let mode = manifest.find_item("mode").unwrap();
        assert_eq!(mode.coerce_value(&Value::from("b")), Some(Value::from("b")));
        assert_eq!(mode.coerce_value(&Value::from("c")), None);
    }

    fn advanced() -> Value {
        serde_json::json!({
            "schema_version": 1,
            "id": "org.example.advanced",
            "name": "Advanced",
            "pages": [{
                "id": "main",
                "title": "Main",
                "sections": [{
                    "items": [
                        {
                            "id": "eq",
                            "type": "curve",
                            "title": "EQ",
                            "min": -12,
                            "max": 12,
                            "step": 1,
                            "unit": "dB",
                            "showRows": true,
                            "points": [
                                { "id": "high", "label": "High", "x": 4000 },
                                { "id": "low", "label": "Low", "x": 100 },
                                { "id": "mid", "label": "Mid", "x": 1000 }
                            ],
                            "default": [3, 1, -2]
                        },
                        {
                            "id": "bands",
                            "type": "slider-list",
                            "title": "Bands",
                            "rows": [
                                { "id": "a", "title": "A", "min": 0, "max": 10, "step": 2, "default": 4 },
                                { "id": "b", "title": "B", "min": -5, "max": 5, "step": 1, "default": 0, "unit": "dB" }
                            ]
                        },
                        {
                            "id": "name",
                            "type": "text",
                            "title": "Name",
                            "placeholder": { "en": "Type here", "zh-Hans": "在这里输入" },
                            "maxLength": 5,
                            "default": "abc"
                        }
                    ]
                }]
            }]
        })
    }

    #[test]
    fn parses_curve_slider_list_and_text_widgets() {
        let manifest = parse_manifest(&serde_json::to_vec(&advanced()).unwrap()).unwrap();
        let curve = manifest.find_item("eq").unwrap();
        let Widget::Curve {
            points,
            rows,
            show_rows,
            default,
            ..
        } = &curve.widget
        else {
            panic!("expected curve");
        };
        assert!(show_rows);
        assert_eq!(rows.len(), 3);
        // Points are sorted by frequency and defaults move with them.
        assert_eq!(points[0].id, "low");
        assert_eq!(points[1].id, "mid");
        assert_eq!(points[2].id, "high");
        assert_eq!(default, &vec![1.0, -2.0, 3.0]);
        assert_eq!(rows[0].id, "low");
        assert_eq!(rows[0].default, 1.0);
        assert_eq!(
            curve.default_value(),
            Some(serde_json::json!([1.0, -2.0, 3.0]))
        );

        let bands = manifest.find_item("bands").unwrap();
        assert_eq!(
            bands.default_value(),
            Some(serde_json::json!({"a": 4.0, "b": 0.0}))
        );
        assert_eq!(
            bands.coerce_value(&serde_json::json!({"a": 4.9})),
            Some(serde_json::json!({"a": 4.0, "b": 0.0}))
        );
        assert_eq!(
            bands.coerce_value(&serde_json::json!({"a": 6.9, "b": -2})),
            Some(serde_json::json!({"a": 6.0, "b": -2.0}))
        );
        assert_eq!(bands.coerce_value(&serde_json::json!({"a": 11})), None);
        assert_eq!(bands.coerce_value(&serde_json::json!({"c": 1})), None);
        assert_eq!(bands.coerce_value(&serde_json::json!({"a": "4"})), None);
        assert_eq!(bands.coerce_value(&serde_json::json!([1, 2])), None);

        let name = manifest.find_item("name").unwrap();
        assert_eq!(name.default_value(), Some(Value::from("abc")));
        assert_eq!(
            name.coerce_value(&Value::from("hello world")),
            Some(Value::from("hello"))
        );
        assert_eq!(
            name.coerce_value(&Value::from("a\u{1}b")),
            Some(Value::from("ab"))
        );
        assert_eq!(name.coerce_value(&Value::from("")), Some(Value::from("")));
        assert_eq!(name.coerce_value(&Value::from(4)), None);
        let Widget::Text {
            placeholder,
            max_length,
            ..
        } = &name.widget
        else {
            panic!("expected text");
        };
        assert_eq!(*max_length, 5);
        assert_eq!(
            placeholder.as_ref().unwrap().resolve(Language::Chinese),
            "在这里输入"
        );

        // Curve values must have the right length, be numbers, and be in range.
        assert_eq!(
            curve.coerce_value(&serde_json::json!([2.6, -2, 3])),
            Some(serde_json::json!([3.0, -2.0, 3.0]))
        );
        assert_eq!(curve.coerce_value(&serde_json::json!([0, 0])), None);
        assert_eq!(curve.coerce_value(&serde_json::json!([0, 0, 0, 0])), None);
        assert_eq!(curve.coerce_value(&serde_json::json!([0, 0, 13])), None);
        assert_eq!(curve.coerce_value(&serde_json::json!([0, "x", 0])), None);
        assert_eq!(curve.coerce_value(&serde_json::json!({"a": 1})), None);
    }

    #[test]
    fn rejects_invalid_curve_slider_list_and_text_manifests() {
        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][0]["points"][0]["x"] = Value::from(0);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][0]["default"] = serde_json::json!([0, 0]);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][0]["default"] = serde_json::json!([0, 0, 99]);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][0]["points"] =
            Value::Array((0..=MAX_CURVE_POINTS).map(|index| {
                serde_json::json!({ "id": format!("p{index}"), "label": "P", "x": 100 + index as i64 })
            }).collect());
        value["pages"][0]["sections"][0]["items"][0]["default"] =
            Value::Array((0..=MAX_CURVE_POINTS).map(|_| Value::from(0)).collect());
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][1]["rows"] = serde_json::json!([]);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][1]["rows"][1]["id"] = Value::from("a");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][1]["rows"][0]["min"] = Value::from(20);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][1]["rows"][0]["step"] = Value::from(0);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][2]["maxLength"] = Value::from(257);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][2]["maxLength"] = Value::from(0);
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][2]["default"] = Value::from("too long");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());

        let mut value = advanced();
        value["pages"][0]["sections"][0]["items"][2]["default"] = Value::from("a\u{1}b");
        assert!(parse_manifest(&serde_json::to_vec(&value).unwrap()).is_err());
    }
}
