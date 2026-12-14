//! LinkML is a one-way projection of the checked, resolved schema. Imported terms are flattened;
//! mappings and provenance are written where LinkML has a direct mapping field, with evidence kept
//! in Lattice's source `mappings.yaml`.

use crate::canon::text_value;
use crate::schema::{Class, EnumValue, Mapping, Relation, Schema, Text};

/// Writes one checked schema as a LinkML YAML schema.
pub fn write(schema: &Schema) -> String {
    let name = schema
        .name
        .as_ref()
        .map_or("ontology", |name| name.value.as_str());
    let prefix = "lattice";
    let base = schema.namespace.as_ref().map_or_else(
        || format!("https://w3id.org/lattice/{name}#"),
        |namespace| namespace.value.clone(),
    );
    let mut out = format!(
        "id: {}\nname: {}\ndefault_prefix: {prefix}\ndefault_range: string\nprefixes:\n  {prefix}: {}\n\n",
        text_value(&base),
        text_value(name),
        text_value(&base),
    );
    if let Some(description) = &schema.description {
        out.push_str(&format!(
            "description: {}\n\n",
            text_value(&description.value)
        ));
    }
    if !schema.enums.is_empty() {
        out.push_str("enums:\n");
        for enumeration in &schema.enums {
            out.push_str(&format!("  {}:\n", text_value(&enumeration.name.value)));
            if let Some(iri) = &enumeration.iri {
                out.push_str(&format!("    enum_uri: {}\n", text_value(&iri.value)));
            }
            if let Some(description) = &enumeration.description {
                out.push_str(&format!(
                    "    description: {}\n",
                    text_value(&description.value)
                ));
            }
            if enumeration.deprecated.is_some() {
                out.push_str("    deprecated: true\n");
            }
            mappings_lines(
                &mut out,
                &enumeration.name.value,
                enumeration.iri.as_ref(),
                &schema.mappings,
                schema,
                4,
            );
            out.push_str("    permissible_values:\n");
            for value in &enumeration.values {
                value_lines(&mut out, value, &enumeration.name, &schema.namespace);
            }
        }
        out.push('\n');
    }
    if !schema.classes.is_empty() {
        out.push_str("classes:\n");
        for class in &schema.classes {
            class_lines(&mut out, class, schema);
        }
    }
    out
}

fn class_lines(out: &mut String, class: &Class, schema: &Schema) {
    out.push_str(&format!("  {}:\n", text_value(&class.name.value)));
    if let Some(iri) = &class.iri {
        out.push_str(&format!("    class_uri: {}\n", text_value(&iri.value)));
    }
    if let Some(description) = &class.description {
        out.push_str(&format!(
            "    description: {}\n",
            text_value(&description.value)
        ));
    }
    if let Some(parent) = &class.is_a {
        out.push_str(&format!("    is_a: {}\n", text_value(&parent.value)));
    }
    if class.is_abstract.as_ref().is_some_and(|flag| flag.value) {
        out.push_str("    abstract: true\n");
    }
    if class.deprecated.is_some() {
        out.push_str("    deprecated: true\n");
    }
    mappings_lines(
        out,
        &class.name.value,
        class.iri.as_ref(),
        &schema.mappings,
        schema,
        4,
    );
    let members = class.attributes.len() + class.relations.len();
    if members > 0 {
        out.push_str("    attributes:\n");
        for attribute in &class.attributes {
            attribute_lines(
                out,
                &attribute.name,
                &attribute.iri,
                &attribute.deprecated,
                attribute.description.as_ref(),
                attribute.ty.as_ref(),
                attribute.required.as_ref().is_some_and(|flag| flag.value),
                attribute.many.as_ref().is_some_and(|flag| flag.value),
                attribute.pattern.as_ref(),
                attribute
                    .min
                    .as_ref()
                    .map(|number| number.value.text.as_str()),
                attribute
                    .max
                    .as_ref()
                    .map(|number| number.value.text.as_str()),
                schema,
            );
        }
        for relation in &class.relations {
            relation_lines(out, relation, schema);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn attribute_lines(
    out: &mut String,
    name: &Text,
    iri: &Option<Text>,
    deprecated: &Option<Text>,
    description: Option<&Text>,
    range: Option<&Text>,
    required: bool,
    multivalued: bool,
    pattern: Option<&Text>,
    minimum: Option<&str>,
    maximum: Option<&str>,
    schema: &Schema,
) {
    out.push_str(&format!("      {}:\n", text_value(&name.value)));
    if let Some(iri) = iri {
        out.push_str(&format!("        slot_uri: {}\n", text_value(&iri.value)));
    }
    let range = range.map_or("string", |range| range.value.as_str());
    let range = if matches!(
        range,
        "string" | "integer" | "decimal" | "boolean" | "date" | "datetime"
    ) {
        range.to_string()
    } else if schema.enums.iter().any(|item| item.name.value == range) {
        range.to_string()
    } else {
        schema
            .classes
            .iter()
            .find(|class| class.name.value == range)
            .map_or_else(|| range.to_string(), |class| class.name.value.clone())
    };
    out.push_str(&format!("        range: {}\n", text_value(&range)));
    if required {
        out.push_str("        required: true\n");
    }
    if multivalued {
        out.push_str("        multivalued: true\n");
    }
    if let Some(pattern) = pattern {
        out.push_str(&format!(
            "        pattern: {}\n",
            text_value(&pattern.value)
        ));
    }
    if let Some(minimum) = minimum {
        out.push_str(&format!("        minimum_value: {minimum}\n"));
    }
    if let Some(maximum) = maximum {
        out.push_str(&format!("        maximum_value: {maximum}\n"));
    }
    if let Some(description) = description {
        out.push_str(&format!(
            "        description: {}\n",
            text_value(&description.value)
        ));
    }
    if deprecated.is_some() {
        out.push_str("        deprecated: true\n");
    }
    mappings_lines(out, &name.value, iri.as_ref(), &schema.mappings, schema, 8);
}

fn relation_lines(out: &mut String, relation: &Relation, schema: &Schema) {
    attribute_lines(
        out,
        &relation.name,
        &relation.iri,
        &relation.deprecated,
        relation.description.as_ref(),
        relation.to.as_ref(),
        relation.required.as_ref().is_some_and(|flag| flag.value),
        relation.many.as_ref().is_some_and(|flag| flag.value),
        None,
        None,
        None,
        schema,
    );
}

fn value_lines(out: &mut String, value: &EnumValue, enum_name: &Text, namespace: &Option<Text>) {
    out.push_str(&format!("      {}:\n", text_value(&value.name.value)));
    if let Some(iri) = &value.iri {
        out.push_str(&format!("        meaning: {}\n", text_value(&iri.value)));
    } else if let Some(namespace) = namespace {
        out.push_str(&format!(
            "        meaning: {}\n",
            text_value(&format!(
                "{}{}.{}",
                namespace.value, enum_name.value, value.name.value
            ))
        ));
    }
    if value.deprecated.is_some() {
        out.push_str("        deprecated: true\n");
    }
}

fn mappings_lines(
    out: &mut String,
    name: &str,
    iri: Option<&Text>,
    mappings: &[Mapping],
    schema: &Schema,
    indent: usize,
) {
    let pad = " ".repeat(indent);
    let reference = iri.map_or(name, |iri| iri.value.as_str());
    for (kind, key) in [
        ("exact", "exact_mappings"),
        ("close", "close_mappings"),
        ("broad", "broad_mappings"),
        ("narrow", "narrow_mappings"),
    ] {
        let targets: Vec<String> = mappings
            .iter()
            .filter(|mapping| {
                (mapping.from.value == name || mapping.from.value == reference)
                    && mapping.match_type.value == kind
            })
            .map(|mapping| mapping_target(&mapping.to.value, schema))
            .collect();
        if !targets.is_empty() {
            out.push_str(&format!("{pad}{key}: [{}]\n", targets.join(", ")));
        }
    }
}

fn mapping_target(reference: &str, schema: &Schema) -> String {
    let term_iri = schema
        .classes
        .iter()
        .find(|class| class.name.value == reference)
        .and_then(|class| {
            class
                .iri
                .as_ref()
                .map(|iri| iri.value.clone())
                .or_else(|| default_iri(schema, &class.name.value))
        })
        .or_else(|| {
            schema
                .enums
                .iter()
                .find(|item| item.name.value == reference)
                .and_then(|item| {
                    item.iri
                        .as_ref()
                        .map(|iri| iri.value.clone())
                        .or_else(|| default_iri(schema, &item.name.value))
                })
        })
        .or_else(|| {
            schema.classes.iter().find_map(|class| {
                let slot = reference.strip_prefix(&format!("{}.", class.name.value))?;
                class
                    .attributes
                    .iter()
                    .find(|item| item.name.value == slot)
                    .and_then(|item| {
                        item.iri
                            .as_ref()
                            .map(|iri| iri.value.clone())
                            .or_else(|| default_iri(schema, reference))
                    })
                    .or_else(|| {
                        class
                            .relations
                            .iter()
                            .find(|item| item.name.value == slot)
                            .and_then(|item| {
                                item.iri
                                    .as_ref()
                                    .map(|iri| iri.value.clone())
                                    .or_else(|| default_iri(schema, reference))
                            })
                    })
            })
        })
        .or_else(|| {
            schema.enums.iter().find_map(|enumeration| {
                let value = reference.strip_prefix(&format!("{}.", enumeration.name.value))?;
                enumeration
                    .values
                    .iter()
                    .find(|item| item.name.value == value)
                    .and_then(|item| {
                        item.iri
                            .as_ref()
                            .map(|iri| iri.value.clone())
                            .or_else(|| default_iri(schema, reference))
                    })
            })
        })
        .unwrap_or_else(|| reference.to_string());
    text_value(&term_iri)
}

fn default_iri(schema: &Schema, term: &str) -> Option<String> {
    let base = schema.namespace.as_ref().map_or_else(
        || {
            format!(
                "https://w3id.org/lattice/{}#",
                schema
                    .name
                    .as_ref()
                    .map_or("ontology", |name| name.value.as_str())
            )
        },
        |namespace| namespace.value.clone(),
    );
    Some(format!("{base}{term}"))
}
