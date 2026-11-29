//! The JSON Schema export: draft 2020-12, with one `$defs` entry for each enum and each class. The
//! mapping follows the table in docs/04. `unique` cannot be written in JSON Schema, so it is not
//! written here, and `lattice check` still enforces it on records.

use super::flag;
use crate::schema::{Attribute, Class, Enum, Number, Relation, Schema};

/// A JSON value. Object keys keep the order in which they are written.
enum Json {
    Object(Vec<(String, Json)>),
    Array(Vec<Json>),
    Str(String),
    /// A number, already written as JSON text.
    Raw(String),
}

/// Writes the design as a JSON Schema document, with a trailing line break.
pub fn write(schema: &Schema) -> String {
    let mut root: Vec<(String, Json)> = vec![
        (
            "$schema".to_string(),
            text("https://json-schema.org/draft/2020-12/schema"),
        ),
        (
            "title".to_string(),
            text(schema.name.as_ref().map_or("", |name| name.value.as_str())),
        ),
    ];
    if let Some(description) = &schema.description {
        root.push(("description".to_string(), text(&description.value)));
    }
    let mut defs: Vec<(String, Json)> = Vec::new();
    for enum_def in &schema.enums {
        defs.push((enum_def.name.value.clone(), enum_schema(enum_def)));
    }
    for class in &schema.classes {
        defs.push((class.name.value.clone(), class_schema(class)));
    }
    root.push(("$defs".to_string(), Json::Object(defs)));
    let mut out = String::new();
    write_value(&Json::Object(root), 0, &mut out);
    out.push('\n');
    out
}

fn text(value: &str) -> Json {
    Json::Str(value.to_string())
}

fn enum_schema(enum_def: &Enum) -> Json {
    let mut fields = vec![(
        "enum".to_string(),
        Json::Array(enum_def.values.iter().map(|v| text(&v.value)).collect()),
    )];
    if let Some(description) = &enum_def.description {
        fields.push(("description".to_string(), text(&description.value)));
    }
    Json::Object(fields)
}

fn class_schema(class: &Class) -> Json {
    let mut fields = Vec::new();
    if let Some(description) = description_of(class) {
        fields.push(("description".to_string(), text(&description)));
    }
    match &class.is_a {
        None => fields.extend(object_fields(class)),
        Some(parent) => fields.push((
            "allOf".to_string(),
            Json::Array(vec![
                Json::Object(vec![(
                    "$ref".to_string(),
                    text(&format!("#/$defs/{}", parent.value)),
                )]),
                Json::Object(object_fields(class)),
            ]),
        )),
    }
    Json::Object(fields)
}

/// The description of a class, with a note when the class is abstract.
fn description_of(class: &Class) -> Option<String> {
    let note = "Abstract: create records of a child class instead.";
    match (&class.description, flag(class.is_abstract.as_ref())) {
        (Some(description), true) => Some(format!("{} {note}", description.value)),
        (Some(description), false) => Some(description.value.clone()),
        (None, true) => Some(note.to_string()),
        (None, false) => None,
    }
}

/// The type, properties, and required names of an object.
fn object_fields(class: &Class) -> Vec<(String, Json)> {
    let mut properties: Vec<(String, Json)> = Vec::new();
    let mut required: Vec<Json> = Vec::new();
    for attribute in &class.attributes {
        properties.push((attribute.name.value.clone(), attribute_schema(attribute)));
        if flag(attribute.required.as_ref()) {
            required.push(text(&attribute.name.value));
        }
    }
    for relation in &class.relations {
        properties.push((relation.name.value.clone(), relation_schema(relation)));
        if flag(relation.required.as_ref()) {
            required.push(text(&relation.name.value));
        }
    }
    let mut fields = vec![("type".to_string(), text("object"))];
    if !properties.is_empty() {
        fields.push(("properties".to_string(), Json::Object(properties)));
    }
    if !required.is_empty() {
        fields.push(("required".to_string(), Json::Array(required)));
    }
    fields
}

fn attribute_schema(attribute: &Attribute) -> Json {
    let ty = attribute.ty.as_ref().map_or("", |ty| ty.value.as_str());
    let mut item = type_fields(ty);
    if let Some(pattern) = &attribute.pattern {
        item.push(("pattern".to_string(), text(&pattern.value)));
    }
    if let Some(min) = &attribute.min {
        item.push(("minimum".to_string(), number(&min.value)));
    }
    if let Some(max) = &attribute.max {
        item.push(("maximum".to_string(), number(&max.value)));
    }
    if let Some(description) = &attribute.description {
        item.push(("description".to_string(), text(&description.value)));
    }
    if flag(attribute.many.as_ref()) {
        many_schema(Json::Object(item), flag(attribute.required.as_ref()))
    } else {
        Json::Object(item)
    }
}

/// A relation holds the identifier of its target, or a list of identifiers when it allows many.
fn relation_schema(relation: &Relation) -> Json {
    let target = relation.to.as_ref().map_or("", |to| to.value.as_str());
    let description = relation.description.as_ref().map_or_else(
        || format!("The identifier of a {target} record."),
        |description| description.value.clone(),
    );
    let identifier = Json::Object(vec![
        ("type".to_string(), text("string")),
        ("description".to_string(), text(&description)),
    ]);
    if flag(relation.many.as_ref()) {
        many_schema(identifier, flag(relation.required.as_ref()))
    } else {
        identifier
    }
}

/// A list of items. A required list has at least one item.
fn many_schema(items: Json, required: bool) -> Json {
    let mut fields = vec![
        ("type".to_string(), text("array")),
        ("items".to_string(), items),
    ];
    if required {
        fields.push(("minItems".to_string(), Json::Raw("1".to_string())));
    }
    Json::Object(fields)
}

/// The JSON Schema fields for a scalar type. An enum name becomes a reference to its `$defs` entry.
fn type_fields(ty: &str) -> Vec<(String, Json)> {
    match ty {
        "string" => vec![("type".to_string(), text("string"))],
        "integer" => vec![("type".to_string(), text("integer"))],
        "decimal" => vec![("type".to_string(), text("number"))],
        "boolean" => vec![("type".to_string(), text("boolean"))],
        "date" => vec![
            ("type".to_string(), text("string")),
            ("format".to_string(), text("date")),
        ],
        "datetime" => vec![
            ("type".to_string(), text("string")),
            ("format".to_string(), text("date-time")),
        ],
        other => vec![("$ref".to_string(), text(&format!("#/$defs/{other}")))],
    }
}

fn number(value: &Number) -> Json {
    Json::Raw(json_number(&value.text))
}

/// A number as JSON writes it. JSON has no leading plus sign and no zeros before the first digit, and
/// it needs a digit before and after the point. So `+3`, `01`, `.5`, and `5.` are written as `3`, `1`,
/// `0.5`, and `5.0`.
pub fn json_number(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text.strip_prefix('+').unwrap_or(text)),
    };
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    let (whole, fraction) = match mantissa.find('.') {
        Some(at) => (&mantissa[..at], Some(&mantissa[at + 1..])),
        None => (mantissa, None),
    };
    let whole = match whole.trim_start_matches('0') {
        "" => "0",
        digits => digits,
    };
    let mantissa = match fraction {
        None => whole.to_string(),
        Some("") => format!("{whole}.0"),
        Some(digits) => format!("{whole}.{digits}"),
    };
    format!("{sign}{mantissa}{exponent}")
}

fn write_value(value: &Json, depth: usize, out: &mut String) {
    match value {
        Json::Str(text) => out.push_str(&quote(text)),
        Json::Raw(text) => out.push_str(text),
        Json::Array(items) if items.is_empty() => out.push_str("[]"),
        Json::Array(items) => {
            let scalar = items
                .iter()
                .all(|item| !matches!(item, Json::Object(_) | Json::Array(_)));
            if scalar {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    write_value(item, depth, out);
                }
                out.push(']');
            } else {
                out.push_str("[\n");
                for (index, item) in items.iter().enumerate() {
                    out.push_str(&"  ".repeat(depth + 1));
                    write_value(item, depth + 1, out);
                    if index + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&"  ".repeat(depth));
                out.push(']');
            }
        }
        Json::Object(fields) if fields.is_empty() => out.push_str("{}"),
        Json::Object(fields) => {
            out.push_str("{\n");
            for (index, (key, item)) in fields.iter().enumerate() {
                out.push_str(&"  ".repeat(depth + 1));
                out.push_str(&quote(key));
                out.push_str(": ");
                write_value(item, depth + 1, out);
                if index + 1 < fields.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(depth));
            out.push('}');
        }
    }
}

/// A JSON string, with the characters that JSON requires written as escapes.
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::json_number;

    #[test]
    fn numbers_are_written_as_json_numbers() {
        assert_eq!(json_number("0"), "0");
        assert_eq!(json_number("+3"), "3");
        assert_eq!(json_number("-5"), "-5");
        assert_eq!(json_number(".5"), "0.5");
        assert_eq!(json_number("5."), "5.0");
        assert_eq!(json_number("1e3"), "1e3");
        assert_eq!(json_number("1.e3"), "1.0e3");
        assert_eq!(json_number("-.5E-2"), "-0.5E-2");
        assert_eq!(json_number("01"), "1");
        assert_eq!(json_number("00.5"), "0.5");
        assert_eq!(json_number("-01"), "-1");
        assert_eq!(json_number("+007.25"), "7.25");
        assert_eq!(json_number("00"), "0");
        assert_eq!(json_number("-0"), "-0");
        assert_eq!(json_number("01e03"), "1e03");
    }
}
