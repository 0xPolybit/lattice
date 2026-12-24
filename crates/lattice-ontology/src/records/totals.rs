//! Totals over records: counts, sums, averages, and the smallest and largest value, for the whole
//! result of a query or for each group in it. Numbers are added from their digits, so money adds up
//! exactly.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::str::FromStr;

use serde::Serialize;
use serde_json::{Number as JsonNumber, Value};
use time::{OffsetDateTime, UtcOffset};

use super::index::canonical_value;
use super::query::{
    did_you_mean, matching_records, prepare_query, unknown_class, values, PreparedQuery, Reach,
};
use super::validation::Operand;
use super::{parse_timestamp, QueryOptions, Record, RecordError, Replay};
use crate::query::MetricInfo;
use crate::schema::{self, Schema};

/// An average that does not come out even is rounded to this many decimal places.
const AVERAGE_PLACES: i64 = 6;

/// What to work out about the records a query matches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TotalsOptions {
    /// `count`, or `sum:`, `average:`, `min:`, or `max:` followed by an attribute, such as
    /// `sum:price`. A path such as `sum:items.price` reads linked records. The name of a metric of
    /// the class works too. Empty means `count`.
    pub totals: Vec<String>,
    /// Attributes or paths, such as `status` or `customer.name`. A date can be grouped by `:year`,
    /// `:month`, or `:day`, as in `placed_at:month`.
    pub group_by: Vec<String>,
}

/// The totals of one group. Without `group_by` there is one row, and its `group` is empty.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TotalsRow {
    /// The group's value for each entry of `group_by`; `null` for records that have none.
    pub group: BTreeMap<String, Value>,
    /// The result of each entry of `totals`; `null` when there was no value to work with.
    pub totals: BTreeMap<String, Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Function {
    Sum,
    Average,
    Min,
    Max,
}

struct Measure {
    label: String,
    /// `None` counts the records.
    of: Option<(Function, Reach)>,
    /// The records that a metric is about, when it is not about all of them.
    only: Option<PreparedQuery>,
}

#[derive(Clone, Copy)]
enum Part {
    Year,
    Month,
    Day,
}

struct GroupKey {
    label: String,
    reach: Reach,
    part: Option<Part>,
}

/// The comparison key of each value of a group, and `None` where it has no value.
type GroupId = Vec<Option<String>>;

/// Loads the records known at a time, with or without the project lock.
type Load =
    fn(&Path, &Schema, Option<OffsetDateTime>) -> Result<BTreeMap<String, Replay>, RecordError>;

/// Works out totals over the records that `lattice query` would list.
pub(crate) fn query_totals(
    project_dir: &Path,
    schema: &Schema,
    class: &str,
    options: &QueryOptions,
    wanted: &TotalsOptions,
    load: Load,
) -> Result<Vec<TotalsRow>, RecordError> {
    let plan = Plan::new(schema, class, options, wanted)?;
    let snapshot = load(project_dir, schema, plan.query.as_of)?;
    plan.run(&snapshot, schema)
}

/// The same over records that were already loaded.
pub(crate) fn query_totals_from_snapshot(
    snapshot: &BTreeMap<String, Replay>,
    schema: &Schema,
    class: &str,
    options: &QueryOptions,
    wanted: &TotalsOptions,
) -> Result<Vec<TotalsRow>, RecordError> {
    Plan::new(schema, class, options, wanted)?.run(snapshot, schema)
}

struct Plan {
    query: PreparedQuery,
    measures: Vec<Measure>,
    keys: Vec<GroupKey>,
}

impl Plan {
    fn new(
        schema: &Schema,
        class: &str,
        options: &QueryOptions,
        wanted: &TotalsOptions,
    ) -> Result<Self, RecordError> {
        if !options.follow.is_empty() {
            return Err(invalid(
                "totals do not list records, so they cannot follow a relation; use a path such as sum:items.price",
            ));
        }
        let query = prepare_query(schema, class, options)?;
        let reach = |path: &str| Reach::new(schema, class, &query.candidate_classes, path);
        let count = ["count".to_string()];
        let totals = if wanted.totals.is_empty() {
            &count[..]
        } else {
            &wanted.totals
        };
        let metrics = crate::query::class(schema, class)
            .map_err(unknown_class)?
            .metrics;
        let measures = totals
            .iter()
            .map(|text| {
                let name = text.trim();
                match metrics.iter().find(|metric| metric.name == name) {
                    Some(metric) => metric_measure(schema, class, metric),
                    None if name == "count" || name.contains(':') => measure(name, reach),
                    None => Err(invalid(format!(
                        "unknown total '{name}' on class '{class}'{}; use a metric of the class, count, or sum, average, min, or max with an attribute, such as sum:price",
                        did_you_mean(name, metrics.iter().map(|metric| metric.name.as_str()))
                    ))),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let keys = wanted
            .group_by
            .iter()
            .map(|text| group_key(text, reach))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(key) = keys.iter().find(|key| key.reach.many) {
            // A record with three products would be in three groups, and its amount added three times.
            if let Some(measure) = measures
                .iter()
                .find(|measure| matches!(&measure.of, Some((Function::Sum | Function::Average, _))))
            {
                return Err(invalid(format!(
                    "'{}' cannot be grouped by '{}': one record can be in several of its groups, so amounts would be counted more than once. Use count, min, or max, or group by something each record has one of",
                    measure.label, key.label
                )));
            }
        }
        Ok(Self {
            query,
            measures,
            keys,
        })
    }

    fn run(
        &self,
        snapshot: &BTreeMap<String, Replay>,
        schema: &Schema,
    ) -> Result<Vec<TotalsRow>, RecordError> {
        // Groups by the comparison key of their values, so 5 and 5.0 are one group.
        let mut groups: BTreeMap<GroupId, (Vec<Value>, Vec<&Record>)> = BTreeMap::new();
        if self.keys.is_empty() {
            groups.insert(Vec::new(), (Vec::new(), Vec::new()));
        }
        for (_, record) in matching_records(snapshot, schema, &self.query) {
            let mut places = vec![(Vec::new(), Vec::new())];
            for key in &self.keys {
                let options = key.values(snapshot, schema, record);
                places = places
                    .into_iter()
                    .flat_map(|(id, shown)| {
                        options.iter().map(move |(option, value)| {
                            let (mut id, mut shown): (GroupId, Vec<Value>) =
                                (id.clone(), shown.clone());
                            id.push(option.clone());
                            shown.push(value.clone());
                            (id, shown)
                        })
                    })
                    .collect();
            }
            for (id, shown) in places {
                groups
                    .entry(id)
                    .or_insert_with(|| (shown, Vec::new()))
                    .1
                    .push(record);
            }
        }
        let mut found: Vec<_> = groups.into_values().collect();
        found.sort_by(|(left, _), (right, _)| self.compare(left, right));
        let only: Vec<Option<BTreeSet<(&str, &str)>>> = self
            .measures
            .iter()
            .map(|measure| {
                let records = matching_records(snapshot, schema, measure.only.as_ref()?);
                Some(records.into_iter().map(|(_, record)| key(record)).collect())
            })
            .collect();
        found
            .into_iter()
            .map(|(shown, records)| {
                let totals = self
                    .measures
                    .iter()
                    .zip(&only)
                    .map(|(measure, only)| {
                        let mut records = records.clone();
                        if let Some(only) = only {
                            records.retain(|record| only.contains(&key(record)));
                        }
                        measure
                            .total(snapshot, schema, &records)
                            .map(|total| (measure.label.clone(), total))
                    })
                    .collect::<Result<_, _>>()?;
                let labels = self.keys.iter().map(|key| key.label.clone());
                Ok(TotalsRow {
                    group: labels.zip(shown).collect(),
                    totals,
                })
            })
            .collect()
    }

    /// Orders two groups by value, with the group that has none first.
    fn compare(&self, left: &[Value], right: &[Value]) -> Ordering {
        self.keys
            .iter()
            .zip(left.iter().zip(right))
            .map(
                |(key, (left, right))| match (left.is_null(), right.is_null()) {
                    (false, false) => {
                        let ty = if key.part.is_some() {
                            "string"
                        } else {
                            key.reach.ty()
                        };
                        Operand::new(Cow::Borrowed(left), ty)
                            .compare(&Operand::new(Cow::Borrowed(right), ty))
                    }
                    (left, right) => right.cmp(&left),
                },
            )
            .find(|ordering| ordering.is_ne())
            .unwrap_or(Ordering::Equal)
    }
}

impl GroupKey {
    /// The groups a record belongs to: each distinct value it reaches, or the one with no value.
    fn values(
        &self,
        snapshot: &BTreeMap<String, Replay>,
        schema: &Schema,
        record: &Record,
    ) -> BTreeMap<Option<String>, Value> {
        let mut found = BTreeMap::new();
        for (value, ty) in self.reach.values(snapshot, schema, record) {
            let (id, value) = match self.part {
                Some(part) => {
                    let text = part.of(&value, ty);
                    (Some(text.clone()), Value::from(text))
                }
                None => (canonical_value(&value, ty), value.into_owned()),
            };
            found.entry(id).or_insert(value);
        }
        if found.is_empty() {
            found.insert(None, Value::Null);
        }
        found
    }
}

impl Part {
    /// The start of the date, such as `2026-12` for a month. A date-time is read in UTC, so records
    /// written with different offsets fall in the same day.
    fn of(self, value: &Value, ty: &str) -> String {
        let text = value.as_str().unwrap_or_default();
        let date = match (ty, parse_timestamp(text)) {
            ("datetime", Ok(time)) => time.to_offset(UtcOffset::UTC).date().to_string(),
            _ => text.to_string(),
        };
        let parts = match self {
            Part::Year => 1,
            Part::Month => 2,
            Part::Day => 3,
        };
        date.split('-').take(parts).collect::<Vec<_>>().join("-")
    }
}

impl Measure {
    fn total(
        &self,
        snapshot: &BTreeMap<String, Replay>,
        schema: &Schema,
        records: &[&Record],
    ) -> Result<Value, RecordError> {
        let Some((function, reach)) = &self.of else {
            return Ok(Value::from(records.len()));
        };
        let found = records
            .iter()
            .flat_map(|record| reach.values(snapshot, schema, record));
        if matches!(function, Function::Min | Function::Max) {
            let operands = found.map(|(value, ty)| Operand::new(value, ty));
            let best = if *function == Function::Min {
                operands.min_by(Operand::compare)
            } else {
                operands.max_by(Operand::compare)
            };
            return Ok(best.map_or(Value::Null, |best| best.value.into_owned()));
        }
        let mut count: i128 = 0;
        let mut sum = Decimal::ZERO;
        for (value, _) in found {
            let next = Decimal::read(&value).and_then(|number| sum.plus(number));
            sum = next.ok_or_else(|| {
                invalid(format!(
                    "'{}' has too many digits to add exactly",
                    self.label
                ))
            })?;
            count += 1;
        }
        let result = match (function, count) {
            (Function::Average, 0) => return Ok(Value::Null),
            (Function::Average, _) => sum.divided_by(count),
            _ => Some(sum),
        };
        result
            .and_then(Decimal::json)
            .ok_or_else(|| invalid(format!("'{}' has too many digits", self.label)))
    }
}

/// An exact decimal number: `digits` times ten to the power `exponent`.
#[derive(Clone, Copy)]
struct Decimal {
    digits: i128,
    exponent: i64,
}

impl Decimal {
    const ZERO: Decimal = Decimal {
        digits: 0,
        exponent: 0,
    };

    fn read(value: &Value) -> Option<Self> {
        let number = schema::parse_number(&value.as_number()?.to_string()).ok()?;
        // The key is written as `<digits>e<exponent>`, or `0`.
        let key = number.equality_key();
        let (digits, exponent) = key.split_once('e').unwrap_or((&key, "0"));
        Some(Decimal {
            digits: digits.parse().ok()?,
            exponent: exponent.parse().ok()?,
        })
    }

    /// The digits when the number is written with a smaller exponent.
    fn digits_at(self, exponent: i64) -> Option<i128> {
        if self.digits == 0 {
            return Some(0);
        }
        let shift = u32::try_from(self.exponent.checked_sub(exponent)?).ok()?;
        self.digits.checked_mul(10_i128.checked_pow(shift)?)
    }

    fn plus(self, other: Self) -> Option<Self> {
        if self.digits == 0 {
            return Some(other);
        }
        if other.digits == 0 {
            return Some(self);
        }
        let exponent = self.exponent.min(other.exponent);
        Some(Decimal {
            digits: self
                .digits_at(exponent)?
                .checked_add(other.digits_at(exponent)?)?,
            exponent,
        })
    }

    /// Rounded half away from zero to at least `AVERAGE_PLACES` decimal places.
    fn divided_by(self, count: i128) -> Option<Self> {
        let exponent = self.exponent.min(-AVERAGE_PLACES);
        let digits = self.digits_at(exponent)?;
        let rounded = (digits.checked_abs()?.checked_mul(2)?.checked_add(count)?) / (2 * count);
        Some(Decimal {
            digits: rounded * digits.signum(),
            exponent,
        })
    }

    /// Plain notation without trailing zeros: 59.98, 20.
    fn json(mut self) -> Option<Value> {
        while self.exponent < 0 && self.digits % 10 == 0 {
            self.digits /= 10;
            self.exponent += 1;
        }
        let text = if self.exponent >= 0 {
            self.digits_at(0)?.to_string()
        } else {
            let places = usize::try_from(-self.exponent).ok()?;
            let digits = format!(
                "{:0>width$}",
                self.digits.unsigned_abs(),
                width = places + 1
            );
            let (whole, fraction) = digits.split_at(digits.len() - places);
            let sign = if self.digits < 0 { "-" } else { "" };
            format!("{sign}{whole}.{fraction}")
        };
        JsonNumber::from_str(&text).ok().map(Value::Number)
    }
}

fn key(record: &Record) -> (&str, &str) {
    (&record.class, &record.id)
}

/// Whether `text` is a total that the records of a class can be asked for.
pub(crate) fn check_total(schema: &Schema, class: &str, text: &str) -> Result<(), RecordError> {
    let start = prepare_query(schema, class, &QueryOptions::default())?.candidate_classes;
    measure(text, |path| Reach::new(schema, class, &start, path)).map(drop)
}

/// Whether `text` is a filter that fits the records of a class.
pub(crate) fn check_filter(schema: &Schema, class: &str, text: &str) -> Result<(), RecordError> {
    filtered(schema, class, &[text.to_string()]).map(drop)
}

fn filtered(
    schema: &Schema,
    class: &str,
    filters: &[String],
) -> Result<PreparedQuery, RecordError> {
    let options = QueryOptions {
        filters: filters.to_vec(),
        ..QueryOptions::default()
    };
    prepare_query(schema, class, &options)
}

fn metric_measure(
    schema: &Schema,
    class: &str,
    metric: &MetricInfo,
) -> Result<Measure, RecordError> {
    let only = filtered(schema, class, &metric.filters)?;
    let reach = |path: &str| Reach::new(schema, class, &only.candidate_classes, path);
    let of = measure(&metric.total, reach)?.of;
    Ok(Measure {
        label: metric.name.clone(),
        of,
        only: (!metric.filters.is_empty()).then_some(only),
    })
}

fn measure(
    text: &str,
    reach: impl Fn(&str) -> Result<Reach, RecordError>,
) -> Result<Measure, RecordError> {
    let label = text.trim().to_string();
    if label == "count" {
        return Ok(Measure {
            label,
            of: None,
            only: None,
        });
    }
    let parsed = label.split_once(':').and_then(|(name, path)| {
        let function = match name {
            "sum" => Function::Sum,
            "average" => Function::Average,
            "min" => Function::Min,
            "max" => Function::Max,
            _ => return None,
        };
        Some((function, path))
    });
    let Some((function, path)) = parsed else {
        return Err(invalid(format!(
            "unknown total '{label}'; use count, or sum, average, min, or max with an attribute, such as sum:price"
        )));
    };
    let reach = reach(path)?;
    let numbers = matches!(function, Function::Sum | Function::Average);
    if !reach.types().all(|ty| {
        matches!(ty, "integer" | "decimal") || (!numbers && matches!(ty, "date" | "datetime"))
    }) {
        return Err(invalid(format!(
            "'{label}' needs {}, and '{path}' has type '{}'",
            if numbers {
                "a number"
            } else {
                "a number or a date"
            },
            reach.ty()
        )));
    }
    Ok(Measure {
        label,
        of: Some((function, reach)),
        only: None,
    })
}

fn group_key(
    text: &str,
    reach: impl Fn(&str) -> Result<Reach, RecordError>,
) -> Result<GroupKey, RecordError> {
    let label = text.trim().to_string();
    let (path, part) = match label.split_once(':') {
        None => (label.as_str(), None),
        Some((path, "year")) => (path, Some(Part::Year)),
        Some((path, "month")) => (path, Some(Part::Month)),
        Some((path, "day")) => (path, Some(Part::Day)),
        Some((_, other)) => {
            return Err(invalid(format!(
                "a date can be grouped by :year, :month, or :day, not ':{other}'"
            )))
        }
    };
    let reach = reach(path)?;
    if part.is_some() && !reach.types().all(|ty| matches!(ty, "date" | "datetime")) {
        return Err(invalid(format!(
            "'{label}' needs a date, and '{path}' has type '{}'",
            reach.ty()
        )));
    }
    Ok(GroupKey { label, reach, part })
}

/// The values one record holds for an attribute, one by one.
pub(super) fn attribute_values<'a>(
    record: &'a Record,
    attribute: &crate::query::AttributeInfo,
) -> Vec<Cow<'a, Value>> {
    if attribute.name == "id" {
        return vec![Cow::Owned(Value::from(record.id.as_str()))];
    }
    record
        .attrs
        .get(&attribute.name)
        .map(|value| values(value, attribute.many).map(Cow::Borrowed).collect())
        .unwrap_or_default()
}

fn invalid(message: impl Into<String>) -> RecordError {
    RecordError::at(0, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Decimal {
        Decimal::read(&serde_json::from_str(text).unwrap()).unwrap()
    }

    fn text(value: Option<Decimal>) -> String {
        value.and_then(Decimal::json).unwrap().to_string()
    }

    #[test]
    fn decimals_add_and_divide_exactly() {
        assert_eq!(text(number("0.1").plus(number("0.2"))), "0.3");
        assert_eq!(text(number("19.95").plus(number("0.05"))), "20");
        assert_eq!(text(number("-0.05").plus(number("0.02"))), "-0.03");
        assert_eq!(text(number("1e3").plus(number("5"))), "1005");
        assert_eq!(
            text(number("9007199254740993").plus(number("1"))),
            "9007199254740994"
        );
        assert_eq!(text(number("10").divided_by(4)), "2.5");
        assert_eq!(text(number("2").divided_by(3)), "0.666667");
        assert_eq!(text(number("-2").divided_by(3)), "-0.666667");
        assert!(number("1e40").plus(number("1")).is_none());
    }
}
