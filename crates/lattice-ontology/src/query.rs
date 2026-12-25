//! The schema query: the design as plain values, with the members that a class inherits, for code and
//! for the language bindings. Each function reads a schema that has passed the checks.

use std::fmt;

use serde::Serialize;

use crate::canon::{class_digest, enum_digest, metric_digest};
use crate::names::closest;
use crate::schema::{Attribute, Class, Enum, Metric, Number, Relation, Reviewed, Schema, Text};
use crate::show::{ancestors, is_set, ShowError};

/// Who last agreed with a definition, and whether it still says what it said then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Review {
    pub by: String,
    pub date: String,
    /// `false` when the definition changed after the review.
    pub current: bool,
}

impl fmt::Display for Review {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Review { by, date, current } = self;
        if *current {
            write!(f, "reviewed by {by} on {date}")
        } else {
            write!(f, "changed since {by} reviewed it on {date}")
        }
    }
}

pub(crate) fn class_review(class: &Class) -> Option<Review> {
    review(&class.reviewed, || class_digest(class))
}

pub(crate) fn enum_review(enum_def: &Enum) -> Option<Review> {
    review(&enum_def.reviewed, || enum_digest(enum_def))
}

pub(crate) fn metric_review(metric: &Metric) -> Option<Review> {
    review(&metric.reviewed, || metric_digest(metric))
}

fn review(reviewed: &Option<Reviewed>, digest: impl Fn() -> String) -> Option<Review> {
    reviewed.as_ref().map(|review| Review {
        by: review.by.value.clone(),
        date: review.date.value.clone(),
        current: review.digest.value == digest(),
    })
}

/// Such as `owner sales, reviewed by Ada on 2026-12-24`, or nothing.
pub(crate) fn review_note(owner: Option<&str>, review: Option<&Review>) -> Option<String> {
    let owner = owner.map(|owner| format!("owner {owner}"));
    let parts: Vec<String> = owner
        .into_iter()
        .chain(review.map(Review::to_string))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// A class, with its own members and the members it inherits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub description: Option<String>,
    /// The parent class, which the file names with `is_a`.
    pub parent: Option<String>,
    pub is_abstract: bool,
    pub synonyms: Vec<String>,
    pub examples: Vec<String>,
    /// The class's own attributes in file order, then those of each parent, nearest parent first.
    pub attributes: Vec<AttributeInfo>,
    /// The class's own relations, then those of each parent, in the same order.
    pub relations: Vec<RelationInfo>,
    /// The class's own metrics, then those of each parent, in the same order.
    pub metrics: Vec<MetricInfo>,
    /// The person or team that answers for it, from `owner` in the file.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

/// An attribute with the rules that the file states. `owner` is the class that declares it, which
/// is the class itself or one of its parents. `ty` is the type as written, and the numbers are the
/// numbers as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub owner: String,
    pub ty: String,
    pub required: bool,
    pub unique: bool,
    pub many: bool,
    pub pattern: Option<String>,
    pub min: Option<Number>,
    pub max: Option<Number>,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub synonyms: Vec<String>,
    pub examples: Vec<String>,
}

/// A relation. `owner` is the class that declares it, and `target` is the class it points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub owner: String,
    pub target: String,
    pub required: bool,
    pub many: bool,
    pub inverse: Option<String>,
    pub description: Option<String>,
}

/// A named total. `owner` is the class that declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricInfo {
    pub name: String,
    pub deprecated: Option<String>,
    pub owner: String,
    /// `count`, or a total such as `sum:items.price` or `revenue / count`.
    pub total: String,
    /// The records that count, as query filters.
    pub filters: Vec<String>,
    pub description: Option<String>,
    pub synonyms: Vec<String>,
    /// The person or team that answers for it, from `owner` in the file.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

impl MetricInfo {
    /// What it works out, such as `sum:items.price where status=shipped`.
    pub fn definition(&self) -> String {
        if self.filters.is_empty() {
            self.total.clone()
        } else {
            format!("{} where {}", self.total, self.filters.join(" and "))
        }
    }
}

/// An enum and its values, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub description: Option<String>,
    pub values: Vec<String>,
    pub value_details: Vec<EnumValueInfo>,
    /// The person or team that answers for it, from `owner` in the file.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

/// Stable identity and deprecation note for an enum value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumValueInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
}

/// The names of the classes, in the order the file lists them.
pub fn classes(schema: &Schema) -> Vec<String> {
    schema
        .classes
        .iter()
        .map(|class| class.name.value.clone())
        .collect()
}

/// The enums, in the order the file lists them.
pub fn enums(schema: &Schema) -> Vec<EnumInfo> {
    schema.enums.iter().map(enum_info).collect()
}

/// One class with the members it inherits. A name that no class has is refused, with the closest
/// class name when that is a likely typo.
pub fn class(schema: &Schema, name: &str) -> Result<ClassInfo, ShowError> {
    let Some(target) = schema.classes.iter().find(|class| class.name.value == name) else {
        let suggestion = closest(
            name,
            schema.classes.iter().map(|class| class.name.value.as_str()),
        )
        .map(str::to_string);
        return Err(ShowError::UnknownClass {
            name: name.to_string(),
            suggestion,
        });
    };
    let mut info = ClassInfo {
        name: target.name.value.clone(),
        iri: optional_text(&target.iri),
        deprecated: optional_text(&target.deprecated),
        description: target.description.as_ref().map(|text| text.value.clone()),
        parent: target.is_a.as_ref().map(|text| text.value.clone()),
        is_abstract: is_set(target.is_abstract.as_ref()),
        synonyms: texts(&target.synonyms),
        examples: texts(&target.examples),
        attributes: Vec::new(),
        relations: Vec::new(),
        metrics: Vec::new(),
        owned_by: optional_text(&target.owner),
        review: class_review(target),
    };
    let mut owners: Vec<&Class> = vec![target];
    owners.extend(ancestors(schema, target));
    for owner in owners {
        info.attributes.extend(
            owner
                .attributes
                .iter()
                .map(|attribute| attribute_info(attribute, &owner.name.value)),
        );
        info.relations.extend(
            owner
                .relations
                .iter()
                .map(|relation| relation_info(relation, &owner.name.value)),
        );
        info.metrics.extend(
            owner
                .metrics
                .iter()
                .map(|metric| metric_info(metric, &owner.name.value)),
        );
    }
    Ok(info)
}

fn enum_info(enum_def: &Enum) -> EnumInfo {
    EnumInfo {
        name: enum_def.name.value.clone(),
        iri: optional_text(&enum_def.iri),
        deprecated: optional_text(&enum_def.deprecated),
        description: enum_def.description.as_ref().map(|text| text.value.clone()),
        values: enum_def
            .values
            .iter()
            .map(|value| value.name.value.clone())
            .collect(),
        value_details: enum_def
            .values
            .iter()
            .map(|value| EnumValueInfo {
                name: value.name.value.clone(),
                iri: optional_text(&value.iri),
                deprecated: optional_text(&value.deprecated),
            })
            .collect(),
        owned_by: optional_text(&enum_def.owner),
        review: enum_review(enum_def),
    }
}

fn attribute_info(attribute: &Attribute, owner: &str) -> AttributeInfo {
    AttributeInfo {
        name: attribute.name.value.clone(),
        iri: optional_text(&attribute.iri),
        deprecated: optional_text(&attribute.deprecated),
        owner: owner.to_string(),
        ty: attribute
            .ty
            .as_ref()
            .map_or(String::new(), |text| text.value.clone()),
        required: is_set(attribute.required.as_ref()),
        unique: is_set(attribute.unique.as_ref()),
        many: is_set(attribute.many.as_ref()),
        pattern: attribute.pattern.as_ref().map(|text| text.value.clone()),
        min: attribute.min.as_ref().map(|spanned| spanned.value.clone()),
        max: attribute.max.as_ref().map(|spanned| spanned.value.clone()),
        unit: attribute.unit.as_ref().map(|text| text.value.clone()),
        description: attribute
            .description
            .as_ref()
            .map(|text| text.value.clone()),
        synonyms: texts(&attribute.synonyms),
        examples: texts(&attribute.examples),
    }
}

fn relation_info(relation: &Relation, owner: &str) -> RelationInfo {
    RelationInfo {
        name: relation.name.value.clone(),
        iri: optional_text(&relation.iri),
        deprecated: optional_text(&relation.deprecated),
        owner: owner.to_string(),
        target: relation
            .to
            .as_ref()
            .map_or(String::new(), |text| text.value.clone()),
        required: is_set(relation.required.as_ref()),
        many: is_set(relation.many.as_ref()),
        inverse: relation.inverse.as_ref().map(|text| text.value.clone()),
        description: relation.description.as_ref().map(|text| text.value.clone()),
    }
}

pub(crate) fn metric_info(metric: &Metric, owner: &str) -> MetricInfo {
    MetricInfo {
        name: metric.name.value.clone(),
        deprecated: optional_text(&metric.deprecated),
        owner: owner.to_string(),
        total: optional_text(&metric.total).unwrap_or_default(),
        filters: texts(&metric.filters),
        description: optional_text(&metric.description),
        synonyms: texts(&metric.synonyms),
        owned_by: optional_text(&metric.owner),
        review: metric_review(metric),
    }
}

fn texts(items: &[Text]) -> Vec<String> {
    items.iter().map(|item| item.value.clone()).collect()
}

fn optional_text(item: &Option<Text>) -> Option<String> {
    item.as_ref().map(|text| text.value.clone())
}
