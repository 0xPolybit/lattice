//! Finds the classes, attributes, relations, metrics, and allowed values that a few words are about, so a
//! person or an assistant can go from "client" to `Customer` without reading the whole design.
//!
//! It compares words with names, synonyms, allowed values, examples, and descriptions. It knows
//! only the synonyms that the ontology lists.

use std::cmp::Reverse;
use std::fmt;

use serde::Serialize;

use crate::names::{closest, to_snake_case};
use crate::query::{class, enums, Review};
use crate::schema::Schema;

const NAME: usize = 12;
const DESCRIPTION: usize = 4;
/// The class of an attribute or relation: enough for `order status` to prefer `Order.status` to
/// the enum `OrderStatus`.
const OWNER: usize = 9;

const STOP_WORDS: [&str; 24] = [
    "a", "an", "and", "are", "by", "did", "do", "does", "for", "from", "how", "in", "is", "many",
    "of", "on", "or", "our", "the", "to", "was", "what", "which", "with",
];

/// Something the ontology defines, and what it says about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundTerm {
    /// `class`, `attribute`, `relation`, `metric`, or `enum`.
    pub kind: &'static str,
    /// Such as `Order`, or `Order.status`.
    pub name: String,
    /// The type of an attribute, the target of a relation, or what a metric works out.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub synonyms: Vec<String>,
    /// The allowed values of an enum, or of an attribute that uses one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    /// The person or team that answers for a class, metric, or enum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

impl fmt::Display for FoundTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind, self.name)?;
        match (&self.ty, self.kind) {
            (Some(ty), "relation") => write!(f, " → {ty}")?,
            (Some(ty), _) => write!(f, ": {ty}")?,
            (None, _) => {}
        }
        if !self.values.is_empty() {
            write!(f, " ({})", self.values.join(", "))?;
        }
        if !self.synonyms.is_empty() {
            write!(f, ", also {}", self.synonyms.join(", "))?;
        }
        if let Some(description) = &self.description {
            write!(f, " — {description}")?;
        }
        if let Some(note) = &self.deprecated {
            write!(f, " [deprecated: {note}]")?;
        }
        if let Some(review) = self.review.as_ref().filter(|review| !review.current) {
            write!(f, " [{review}]")?;
        }
        Ok(())
    }
}

/// The terms that `text` is about, best match first, and no more than `limit` of them.
pub fn find(schema: &Schema, text: &str, limit: usize) -> Vec<FoundTerm> {
    let mut wanted = words(text);
    let meaningful: Vec<String> = wanted
        .iter()
        .filter(|word| !STOP_WORDS.contains(&word.as_str()))
        .cloned()
        .collect();
    if !meaningful.is_empty() {
        wanted = meaningful;
    }
    wanted.sort();
    wanted.dedup();
    let mut found: Vec<(usize, FoundTerm)> = terms(schema)
        .into_iter()
        .filter_map(|term| score(&term, &wanted).map(|score| (score, term)))
        .collect();
    // The sort keeps the order of the file for equal scores.
    found.sort_by_key(|(score, _)| Reverse(*score));
    found
        .into_iter()
        .take(limit)
        .map(|(_, term)| term)
        .collect()
}

/// How well a term fits, or `None` when nothing but the class it belongs to does.
fn score(term: &FoundTerm, wanted: &[String]) -> Option<usize> {
    let (owner, own_name) = term.name.split_once('.').unwrap_or(("", &term.name));
    let name = words(own_name);
    let names: Vec<Vec<String>> = std::iter::once(name)
        .chain(term.synonyms.iter().map(|text| words(text)))
        .chain(term.values.iter().map(|text| words(text)))
        .collect();
    let description = words(term.description.as_deref().unwrap_or_default());
    let owner = words(owner);
    let mut total = 0;
    let mut own = false;
    for word in wanted {
        // A name that is only this word fits better than a longer one that holds it.
        let by_name = names
            .iter()
            .map(|name| NAME * alike(word, name) / (name.len() + 1))
            .max()
            .unwrap_or(0);
        let by_text = DESCRIPTION * usize::from(description.contains(word));
        own |= by_name + by_text > 0;
        total += by_name + by_text + OWNER * usize::from(owner.contains(word));
    }
    if term.deprecated.is_some() {
        total /= 2;
    }
    own.then_some(total)
}

/// 4 for the same word, 2 for the start of one, 1 for a likely typo, and 0 otherwise.
fn alike(word: &str, name: &[String]) -> usize {
    if name.iter().any(|part| part == word) {
        4
    } else if word.len() >= 3
        && name.iter().any(|part| {
            part.starts_with(word) || (part.len() >= 3 && word.starts_with(part.as_str()))
        })
    {
        2
    } else {
        usize::from(word.len() >= 4 && closest(word, name.iter().map(String::as_str)).is_some())
    }
}

/// The words of a text in lower case and singular: `placedAt` and `Order-Items` are two words each.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .flat_map(|part| {
            // Capitals start a word inside a name, but not in an acronym or in other scripts.
            let split = if part.is_ascii() && part.chars().any(|c| c.is_ascii_lowercase()) {
                to_snake_case(part)
            } else {
                part.to_lowercase()
            };
            split.split('_').map(singular).collect::<Vec<_>>()
        })
        .collect()
}

fn singular(word: &str) -> String {
    match word.strip_suffix("ies") {
        Some(start) if start.len() > 1 => format!("{start}y"),
        _ if word.len() > 3
            && word.ends_with('s')
            && !word.ends_with("ss")
            && !word.ends_with("us") =>
        {
            word[..word.len() - 1].to_string()
        }
        _ => word.to_string(),
    }
}

/// Everything the design defines. A member is listed once, under the class that declares it.
fn terms(schema: &Schema) -> Vec<FoundTerm> {
    let enums = enums(schema);
    let mut terms = Vec::new();
    for item in &schema.classes {
        let Ok(info) = class(schema, &item.name.value) else {
            continue;
        };
        terms.push(FoundTerm {
            kind: "class",
            name: info.name.clone(),
            ty: None,
            description: info.description,
            synonyms: info.synonyms,
            values: Vec::new(),
            deprecated: info.deprecated,
            owned_by: info.owned_by,
            review: info.review,
        });
        for attribute in info.attributes.into_iter().filter(|a| a.owner == info.name) {
            let values = enums.iter().find(|item| item.name == attribute.ty);
            terms.push(FoundTerm {
                kind: "attribute",
                name: format!("{}.{}", info.name, attribute.name),
                values: values.map(|item| item.values.clone()).unwrap_or_default(),
                ty: Some(attribute.ty),
                description: attribute.description,
                synonyms: attribute.synonyms,
                deprecated: attribute.deprecated,
                owned_by: None,
                review: None,
            });
        }
        for relation in info.relations.into_iter().filter(|r| r.owner == info.name) {
            terms.push(FoundTerm {
                kind: "relation",
                name: format!("{}.{}", info.name, relation.name),
                ty: Some(relation.target),
                description: relation.description,
                // Its reverse is another name for the same link.
                synonyms: relation.inverse.into_iter().collect(),
                values: Vec::new(),
                deprecated: relation.deprecated,
                owned_by: None,
                review: None,
            });
        }
        for metric in info.metrics.into_iter().filter(|m| m.owner == info.name) {
            terms.push(FoundTerm {
                kind: "metric",
                name: format!("{}.{}", info.name, metric.name),
                ty: Some(metric.definition()),
                description: metric.description,
                synonyms: metric.synonyms,
                values: Vec::new(),
                deprecated: metric.deprecated,
                owned_by: metric.owned_by,
                review: metric.review,
            });
        }
    }
    terms.extend(enums.into_iter().map(|item| FoundTerm {
        kind: "enum",
        name: item.name,
        ty: None,
        description: item.description,
        synonyms: Vec::new(),
        values: item.values,
        deprecated: item.deprecated,
        owned_by: item.owned_by,
        review: item.review,
    }));
    terms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(text: &str) -> Vec<String> {
        let design = "name: shop\nversion: 0.1.0\nenums:\n  OrderStatus: {values: [pending, paid]}\nclasses:\n  Customer:\n    description: A person that buys from the shop.\n    synonyms: [client, account holder]\n    attributes:\n      name: {type: string}\n  Order:\n    description: A purchase.\n    attributes:\n      status: {type: OrderStatus}\n      placed_at: {type: datetime, description: When the buyer paid.}\n    relations:\n      customer: {to: Customer}\n  Return:\n    description: An order sent back.\n    attributes:\n      status: {type: string}\n";
        let (schema, report) = crate::report::load_text(design);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        find(&schema.unwrap(), text, 3)
            .into_iter()
            .map(|term| term.name)
            .collect()
    }

    #[test]
    fn words_lead_to_the_term_that_means_them() {
        assert_eq!(best("client")[0], "Customer");
        assert_eq!(best("How many clients are there?")[0], "Customer");
        assert_eq!(best("order status")[0], "Order.status");
        assert_eq!(best("return status")[0], "Return.status");
        assert_eq!(best("purchase")[0], "Order");
        assert_eq!(best("costumer")[0], "Customer");
        assert!(best("pending").contains(&"Order.status".to_string()));
        assert!(best("warehouse").is_empty());
        assert!(best("").is_empty());
    }
}
