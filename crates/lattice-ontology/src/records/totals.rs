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
    column_filter, did_you_mean, matching_records, parse_filter, parse_sort, prepare_query, sorted,
    unknown_class, values, ClassFilter, PreparedQuery, Reach,
};
use super::validation::Operand;
use super::{parse_timestamp, QueryOptions, Record, RecordError, Replay};
use crate::query::{ClassInfo, MetricInfo};
use crate::schema::{self, Schema};

/// An average or a ratio that does not come out even is rounded to this many decimal places.
const AVERAGE_PLACES: i64 = 6;

/// What to work out about the records a query matches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TotalsOptions {
    /// `count`, or `sum:`, `average:`, `min:`, `max:`, or `distinct:` followed by an attribute, such as
    /// `sum:price`. `distinct:customer.id` counts the different values. A path such as
    /// `sum:items.price` reads linked records, and
    /// `sum:quantity * unit_price` multiplies two attributes. The name of a metric of the class works
    /// too, and `revenue / count` divides two totals. Empty means `count`.
    pub totals: Vec<String>,
    /// Attributes or paths, such as `status` or `customer.name`. A date can be grouped by `:year`,
    /// `:month`, or `:day`, as in `placed_at:month`.
    pub group_by: Vec<String>,
    /// Filters on the answer, such as `sum:price>100`. Only the groups that match all are kept. Each
    /// names an entry of `totals` or `group_by`.
    pub having: Vec<String>,
    /// An entry of `group_by`, to count its groups instead of listing them. With `customer.id` this
    /// gives how many customers are left after `having`, for each group of the other entries. The
    /// answer is in `count`.
    pub count_groups: Option<String>,
}

impl TotalsOptions {
    /// The names of the groups and totals that an answer has, in the order they were asked for.
    pub(crate) fn columns(&self) -> (Vec<&str>, Vec<&str>) {
        let counted = self.count_groups.as_deref().map(str::trim);
        let groups = self.group_by.iter().map(|name| name.trim());
        let groups = groups.filter(|name| Some(*name) != counted).collect();
        let totals = if counted.is_some() || self.totals.is_empty() {
            vec![COUNT]
        } else {
            self.totals.iter().map(|name| name.trim()).collect()
        };
        (groups, totals)
    }
}

/// The total that counts records, and the name of a count of groups.
const COUNT: &str = "count";

/// The totals of one group. Without `group_by` there is one row, and its `group` is empty.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TotalsRow {
    /// The group's value for each entry of `group_by`; `null` for records that have none.
    pub group: BTreeMap<String, Value>,
    /// The result of each entry of `totals`; `null` when there was no value to work with.
    pub totals: BTreeMap<String, Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Function {
    Sum,
    Average,
    Min,
    Max,
    /// How many different values there are.
    Distinct,
}

pub(super) struct Measure {
    pub(super) label: String,
    top: Side,
    /// What a ratio divides by.
    pub(super) bottom: Option<Side>,
}

/// One total: all of a measure, or one side of a ratio.
pub(super) struct Side {
    /// `None` counts the records.
    pub(super) of: Option<(Function, Source)>,
    /// The records that a metric is about, when it is not about all of them.
    pub(super) only: Vec<PreparedQuery>,
}

/// The values that a total reads from each record.
pub(super) enum Source {
    Values(Reach),
    /// Two attributes multiplied. `base` leads to the records that have both, such as the lines of an
    /// order, and each of those has one value for `left` and one for `right` at most.
    Product {
        base: Reach,
        left: Reach,
        right: Reach,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Part {
    Year,
    Month,
    Day,
}

pub(super) struct GroupKey {
    pub(super) label: String,
    pub(super) reach: Reach,
    pub(super) part: Option<Part>,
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

pub(super) struct Plan {
    pub(super) query: PreparedQuery,
    pub(super) measures: Vec<Measure>,
    pub(super) keys: Vec<GroupKey>,
    /// What the rows must match.
    having: Vec<(Column, ClassFilter<'static>)>,
    /// The key whose groups are counted, by its place.
    counted: Option<usize>,
    /// What the rows are ordered by, and whether the largest comes first.
    sort: Vec<(Column, bool)>,
    limit: Option<usize>,
}

/// A column of the answer, by its place.
enum Column {
    Key(usize),
    Measure(usize),
    /// How many groups were counted.
    Groups,
}

impl Plan {
    pub(super) fn new(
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
        // These are about the rows of the answer, and not the records.
        let records = QueryOptions {
            sort: Vec::new(),
            limit: None,
            ..options.clone()
        };
        let query = prepare_query(schema, class, &records)?;
        let reach = |path: &str| Reach::new(schema, class, &query.candidate_classes, path);
        let count = ["count".to_string()];
        let totals = if wanted.totals.is_empty() {
            &count[..]
        } else {
            &wanted.totals
        };
        let scope = Scope::new(schema, class)?;
        let measures = totals
            .iter()
            .map(|text| scope.measure(&query.candidate_classes, text.trim()))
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
                .find(|measure| measure.sides().any(Side::adds_up))
            {
                return Err(invalid(format!(
                    "'{}' cannot be grouped by '{}': one record can be in several of its groups, so amounts would be counted more than once. Use count, distinct, min, or max, or group by something each record has one of",
                    measure.label, key.label
                )));
            }
        }
        let column = |name: &str, action: &str| {
            let key = keys.iter().position(|key| key.label == name);
            let measure = measures.iter().position(|item| item.label == name);
            let column = key.map(Column::Key).or(measure.map(Column::Measure));
            column.ok_or_else(|| {
                let groups = keys.iter().map(|key| key.label.as_str());
                let known = groups.chain(measures.iter().map(|item| item.label.as_str()));
                invalid(format!(
                    "cannot {action} totals by '{name}'; use a column of the answer: {}",
                    known.collect::<Vec<_>>().join(", ")
                ))
            })
        };
        let mut having = Vec::new();
        for text in &wanted.having {
            let filter = parse_filter(text)?;
            let column = column(&filter.field, "filter")?;
            let ty = match column {
                Column::Key(at) => keys[at].ty(),
                Column::Measure(at) => measures[at].ty(),
                Column::Groups => "integer",
            };
            having.push((column, column_filter(schema, &filter, ty)?));
        }
        let counted = match wanted.count_groups.as_deref().map(str::trim) {
            None => None,
            Some(name) => {
                let at = keys.iter().position(|key| key.label == name);
                Some(at.ok_or_else(|| {
                    invalid(format!(
                        "cannot count the groups of '{name}'; group by it too, or name something that you group by"
                    ))
                })?)
            }
        };
        let mut sort = Vec::new();
        for text in &options.sort {
            let (name, descending) = parse_sort(text);
            let column = match counted {
                None => column(name, "sort")?,
                Some(_) if name == COUNT => Column::Groups,
                Some(counted) => match column(name, "sort") {
                    Ok(Column::Key(at)) if at != counted => Column::Key(at),
                    _ => return Err(invalid(format!(
                        "cannot sort counted groups by '{name}'; use a column of the answer: {}",
                        wanted
                            .columns()
                            .0
                            .into_iter()
                            .chain([COUNT])
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))),
                },
            };
            sort.push((column, descending));
        }
        Ok(Self {
            query,
            measures,
            keys,
            having,
            counted,
            sort,
            limit: options.limit,
        })
    }

    /// Keeps the rows that were asked for, puts them in order, and leaves out those past the limit.
    pub(super) fn arrange(&self, mut rows: Vec<TotalsRow>) -> Vec<TotalsRow> {
        rows.retain(|row| {
            self.having.iter().all(|(column, filter)| {
                let (value, _) = self.cell(row, column);
                filter.matches_value(value)
            })
        });
        if let Some(counted) = self.counted {
            rows = self.count_groups(rows, counted);
        }
        if !self.sort.is_empty() {
            let descending: Vec<_> = self
                .sort
                .iter()
                .map(|(_, descending)| *descending)
                .collect();
            rows = sorted(rows, &descending, |row| {
                let keys = self.sort.iter().map(|(column, _)| {
                    let (value, ty) = self.cell(row, column);
                    (!value.is_null()).then(|| (value.clone(), ty.to_string()))
                });
                keys.collect()
            });
        }
        rows.truncate(self.limit.unwrap_or(usize::MAX));
        rows
    }

    /// The value of a column and its type.
    fn cell<'a>(&'a self, row: &'a TotalsRow, column: &Column) -> (&'a Value, &'a str) {
        match column {
            Column::Key(at) => (&row.group[&self.keys[*at].label], self.keys[*at].ty()),
            Column::Measure(at) => {
                let measure = &self.measures[*at];
                (&row.totals[&measure.label], measure.ty())
            }
            Column::Groups => (&row.totals[COUNT], "integer"),
        }
    }

    /// One row for each group of the other keys, with how many values of `counted` it has. The group
    /// of records that have no value is not one of them.
    fn count_groups(&self, rows: Vec<TotalsRow>, counted: usize) -> Vec<TotalsRow> {
        let mut found: Vec<(Vec<Value>, u64)> = rows
            .into_iter()
            .map(|mut row| {
                let values = self.keys.iter().map(|key| row.group.remove(&key.label));
                let mut values: Vec<_> = values.map(Option::unwrap_or_default).collect();
                let has_value = !values[counted].is_null();
                values[counted] = Value::Null;
                (values, u64::from(has_value))
            })
            .collect();
        found.sort_by(|(left, _), (right, _)| self.compare(left, right));
        found.dedup_by(|(next, more), (group, count)| {
            let same = self.compare(next, group).is_eq();
            if same {
                *count += *more;
            }
            same
        });
        if found.is_empty() && self.keys.len() == 1 {
            found.push((vec![Value::Null], 0));
        }
        let rows = found.into_iter().map(|(values, count)| {
            let labels = self.keys.iter().map(|key| key.label.clone());
            let mut group: BTreeMap<_, _> = labels.zip(values).collect();
            group.remove(&self.keys[counted].label);
            TotalsRow {
                group,
                totals: BTreeMap::from([(COUNT.to_string(), count.into())]),
            }
        });
        rows.collect()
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
        let only: Vec<Vec<Vec<BTreeSet<_>>>> = self
            .measures
            .iter()
            .map(|measure| {
                let sides = measure.sides().map(|side| {
                    let matching = side.only.iter().map(|only| {
                        let records = matching_records(snapshot, schema, only);
                        records.into_iter().map(|(_, record)| key(record)).collect()
                    });
                    matching.collect()
                });
                sides.collect()
            })
            .collect();
        let rows: Result<Vec<_>, _> = found
            .into_iter()
            .map(|(shown, records)| {
                let totals = self
                    .measures
                    .iter()
                    .zip(&only)
                    .map(|(measure, only)| {
                        let records: Vec<Vec<&Record>> = only
                            .iter()
                            .map(|only| {
                                let mut records = records.clone();
                                records.retain(|record| {
                                    only.iter().all(|only| only.contains(&key(record)))
                                });
                                records
                            })
                            .collect();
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
            .collect();
        Ok(self.arrange(rows?))
    }

    /// Orders two groups by value, with the group that has none first.
    fn compare(&self, left: &[Value], right: &[Value]) -> Ordering {
        self.keys
            .iter()
            .zip(left.iter().zip(right))
            .map(
                |(key, (left, right))| match (left.is_null(), right.is_null()) {
                    (false, false) => Operand::new(Cow::Borrowed(left), key.ty())
                        .compare(&Operand::new(Cow::Borrowed(right), key.ty())),
                    (left, right) => right.cmp(&left),
                },
            )
            .find(|ordering| ordering.is_ne())
            .unwrap_or(Ordering::Equal)
    }
}

impl GroupKey {
    /// The type of the group's values. A part of a date, such as `2026-12`, is text.
    pub(super) fn ty(&self) -> &str {
        match self.part {
            Some(_) => "string",
            None => self.reach.ty(),
        }
    }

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
    /// The type of the result, which is a number unless it is the smallest or largest of something else.
    pub(super) fn ty(&self) -> &str {
        match &self.top.of {
            Some((Function::Min | Function::Max, Source::Values(reach)))
                if self.bottom.is_none() =>
            {
                reach.ty()
            }
            _ => "decimal",
        }
    }

    pub(super) fn sides(&self) -> impl Iterator<Item = &Side> {
        std::iter::once(&self.top).chain(&self.bottom)
    }

    /// `records` holds the records of each side.
    fn total(
        &self,
        snapshot: &BTreeMap<String, Replay>,
        schema: &Schema,
        records: &[Vec<&Record>],
    ) -> Result<Value, RecordError> {
        let too_long = || invalid(format!("'{}' has too many digits", self.label));
        let mut fractions = Vec::new();
        for (side, records) in self.sides().zip(records) {
            let found = side
                .values(snapshot, schema, records)
                .ok_or_else(too_long)?;
            if self.bottom.is_none() && !side.adds_up() && matches!(found, Found::Values(_)) {
                // The smallest or largest value is shown as it was written, and can be a date.
                return Ok(side.best(found).unwrap_or_default());
            }
            fractions.push(side.fraction(found).ok_or_else(too_long)?);
        }
        self.divide(&fractions)
    }

    /// The result from the number of each side and what to divide it by. An average is kept as its sum
    /// and count until here, so a ratio is rounded once.
    pub(super) fn divide(&self, fractions: &[(Decimal, Decimal)]) -> Result<Value, RecordError> {
        let too_long = || invalid(format!("'{}' has too many digits", self.label));
        let (mut top, mut by) = fractions[0];
        if let Some((sum, count)) = fractions.get(1) {
            top = top.times(*count).ok_or_else(too_long)?;
            by = by.times(*sum).ok_or_else(too_long)?;
        }
        if by.digits == 0 {
            return Ok(Value::Null);
        }
        let result = if by.digits == 1 && by.exponent == 0 {
            Some(top)
        } else {
            top.divided_by(by)
        };
        result.and_then(Decimal::json).ok_or_else(too_long)
    }
}

impl Side {
    fn adds_up(&self) -> bool {
        matches!(self.of, Some((Function::Sum | Function::Average, _)))
    }

    /// Every value of the records, or how many for a count. `None` when a product has too many digits.
    fn values<'a>(
        &'a self,
        snapshot: &'a BTreeMap<String, Replay>,
        schema: &Schema,
        records: &[&'a Record],
    ) -> Option<Found<'a>> {
        let Some((function, source)) = &self.of else {
            return Some(Found::Count(records.len()));
        };
        if let (Function::Distinct, Source::Values(reach)) = (function, source) {
            let values = records
                .iter()
                .flat_map(|record| reach.values(snapshot, schema, record));
            let different: BTreeSet<_> = values
                .map(|(value, ty)| canonical_value(&value, ty))
                .collect();
            return Some(Found::Count(different.len()));
        }
        let mut found = Vec::new();
        for record in records {
            match source {
                Source::Values(reach) => found.extend(reach.values(snapshot, schema, record)),
                Source::Product { base, left, right } => {
                    for record in base.records(snapshot, schema, record) {
                        let left = left.values(snapshot, schema, record).pop();
                        let right = right.values(snapshot, schema, record).pop();
                        // Like an attribute with no value, a product that lacks a side adds nothing.
                        if let (Some((left, _)), Some((right, _))) = (left, right) {
                            let product = Decimal::read(&left)?.times(Decimal::read(&right)?)?;
                            found.push((Cow::Owned(product.json()?), "decimal"));
                        }
                    }
                }
            }
        }
        Some(Found::Values(found))
    }

    /// The smallest or largest value.
    fn best(&self, found: Found) -> Option<Value> {
        let Found::Values(values) = found else {
            return None;
        };
        let operands = values
            .into_iter()
            .map(|(value, ty)| Operand::new(value, ty));
        let best = if matches!(self.of, Some((Function::Min, _))) {
            operands.min_by(Operand::compare)
        } else {
            operands.max_by(Operand::compare)
        };
        best.map(|best| best.value.into_owned())
    }

    /// The result as a number and what to divide it by, which is zero when there is no result. `None`
    /// when it has too many digits.
    fn fraction(&self, found: Found) -> Option<(Decimal, Decimal)> {
        let one = Decimal::whole(1);
        let values = match found {
            Found::Count(count) => return Some((Decimal::whole(count.try_into().ok()?), one)),
            Found::Values(values) => values,
        };
        if !self.adds_up() {
            return match self.best(Found::Values(values)) {
                Some(best) => Some((Decimal::read(&best)?, one)),
                None => Some((Decimal::ZERO, Decimal::ZERO)),
            };
        }
        let count = Decimal::whole(values.len().try_into().ok()?);
        let sum = values.iter().try_fold(Decimal::ZERO, |sum, (value, _)| {
            sum.plus(Decimal::read(value)?)
        })?;
        let average = matches!(self.of, Some((Function::Average, _)));
        Some((sum, if average { count } else { one }))
    }
}

/// What a side reads from its records.
enum Found<'a> {
    Count(usize),
    Values(Vec<(Cow<'a, Value>, &'a str)>),
}

/// An exact decimal number: `digits` times ten to the power `exponent`.
#[derive(Clone, Copy)]
pub(super) struct Decimal {
    digits: i128,
    exponent: i64,
}

impl Decimal {
    const ZERO: Decimal = Decimal::whole(0);

    pub(super) const fn whole(digits: i128) -> Self {
        Decimal {
            digits,
            exponent: 0,
        }
    }

    pub(super) fn read(value: &Value) -> Option<Self> {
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

    fn times(self, other: Self) -> Option<Self> {
        Some(Decimal {
            digits: self.digits.checked_mul(other.digits)?,
            exponent: self.exponent.checked_add(other.exponent)?,
        })
    }

    /// Rounded half away from zero to at least `AVERAGE_PLACES` decimal places. `other` is not zero.
    fn divided_by(self, other: Self) -> Option<Self> {
        let exponent = self
            .exponent
            .checked_sub(other.exponent)?
            .min(-AVERAGE_PLACES);
        let digits = self.digits_at(exponent.checked_add(other.exponent)?)?;
        let by = other.digits.checked_abs()?;
        let rounded = digits.checked_abs()?.checked_mul(2)?.checked_add(by)? / by.checked_mul(2)?;
        Some(Decimal {
            digits: rounded * digits.signum() * other.digits.signum(),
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

/// Whether `text` is a total that a metric of a class can have.
pub(crate) fn check_total(schema: &Schema, class: &str, text: &str) -> Result<(), RecordError> {
    let start = prepare_query(schema, class, &QueryOptions::default())?.candidate_classes;
    Scope::new(schema, class)?
        .sides(&start, text.trim())
        .map(drop)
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

type Classes = [(String, ClassInfo)];

/// Where the text of a total is read: a class and its metrics.
struct Scope<'a> {
    schema: &'a Schema,
    class: &'a str,
    metrics: Vec<MetricInfo>,
}

impl<'a> Scope<'a> {
    fn new(schema: &'a Schema, class: &'a str) -> Result<Self, RecordError> {
        let info = crate::query::class(schema, class).map_err(unknown_class)?;
        Ok(Self {
            schema,
            class,
            metrics: info.metrics,
        })
    }

    fn metric(&self, name: &str) -> Option<&MetricInfo> {
        self.metrics.iter().find(|metric| metric.name == name)
    }

    /// A metric by its name, or a total such as `sum:price`.
    fn measure(&self, start: &Classes, text: &str) -> Result<Measure, RecordError> {
        let (top, bottom) = match self.metric(text) {
            Some(metric) => {
                let only = || filtered(self.schema, self.class, &metric.filters);
                let start = only()?.candidate_classes;
                let (mut top, mut bottom) = self.sides(&start, metric.total.trim())?;
                if !metric.filters.is_empty() {
                    for side in std::iter::once(&mut top).chain(&mut bottom) {
                        side.only.push(only()?);
                    }
                }
                (top, bottom)
            }
            None if text != "count" && !text.contains([':', '/']) => {
                return Err(self.unknown(text));
            }
            None => self.sides(start, text)?,
        };
        Ok(Measure {
            label: text.to_string(),
            top,
            bottom,
        })
    }

    /// One total, or the two of a ratio such as `revenue / count`.
    fn sides(&self, start: &Classes, text: &str) -> Result<(Side, Option<Side>), RecordError> {
        let Some((top, bottom)) = text.split_once('/') else {
            return Ok((self.total(start, text)?, None));
        };
        let side = |part: &str| {
            let part = part.trim();
            let metric = self.metric(part);
            if part.contains('/') || metric.is_some_and(|metric| metric.total.contains('/')) {
                return Err(invalid(format!(
                    "'{text}' divides more than once; a ratio has two totals, and neither can be a ratio"
                )));
            }
            let side = match metric {
                Some(_) => self.measure(start, part)?.top,
                None if part != "count" && !part.contains(':') => return Err(self.unknown(part)),
                None => self.total(start, part)?,
            };
            if let Some((function, Source::Values(reach))) = &side.of {
                if *function != Function::Distinct && !reach.types().all(is_number) {
                    return Err(invalid(format!(
                        "'{text}' needs two numbers, and '{part}' has type '{}'",
                        reach.ty()
                    )));
                }
            }
            Ok(side)
        };
        Ok((side(top)?, Some(side(bottom)?)))
    }

    fn unknown(&self, name: &str) -> RecordError {
        invalid(format!(
            "unknown total '{name}' on class '{}'{}; use a metric of the class, count, or sum, average, min, max, or distinct with an attribute, such as sum:price",
            self.class,
            did_you_mean(name, self.metrics.iter().map(|metric| metric.name.as_str()))
        ))
    }

    /// `count`, or a function of an attribute or of two multiplied.
    fn total(&self, start: &Classes, text: &str) -> Result<Side, RecordError> {
        let only = Vec::new();
        if text == "count" {
            return Ok(Side { of: None, only });
        }
        let parsed = text.split_once(':').and_then(|(name, path)| {
            let function = match name {
                "sum" => Function::Sum,
                "average" => Function::Average,
                "min" => Function::Min,
                "max" => Function::Max,
                "distinct" => Function::Distinct,
                _ => return None,
            };
            Some((function, path.trim()))
        });
        let Some((function, path)) = parsed else {
            return Err(invalid(format!(
                "unknown total '{text}'; use count, or sum, average, min, max, or distinct with an attribute, such as sum:price"
            )));
        };
        let product = path.split_once('*');
        let distinct = function == Function::Distinct;
        if distinct && product.is_some() {
            return Err(invalid(format!(
                "'{text}' counts the different values of one attribute, and cannot multiply"
            )));
        }
        let numbers = product.is_some() || matches!(function, Function::Sum | Function::Average);
        let reach = |path: &str| {
            let reach = Reach::new(self.schema, self.class, start, path)?;
            if reach.types().all(|ty| {
                distinct || is_number(ty) || (!numbers && matches!(ty, "date" | "datetime"))
            }) {
                return Ok(reach);
            }
            Err(invalid(format!(
                "'{text}' needs {}, and '{path}' has type '{}'",
                if numbers {
                    "a number"
                } else {
                    "a number or a date"
                },
                reach.ty()
            )))
        };
        let source = match product {
            None => Source::Values(reach(path)?),
            Some((_, right)) if right.contains('*') => {
                return Err(invalid(format!(
                    "'{text}' multiplies more than two attributes"
                )))
            }
            Some((left, right)) => {
                let (left, right) = (left.trim(), right.trim());
                // These have the clearest errors, as they start from the class that was asked for.
                reach(left)?;
                reach(right)?;
                self.product(start, text, left, right)?
            }
        };
        Ok(Side {
            of: Some((function, source)),
            only,
        })
    }

    /// Pairs the values of the records that both paths go through: in `lines.quantity * lines.price`,
    /// those of each line.
    fn product(
        &self,
        start: &Classes,
        text: &str,
        left: &str,
        right: &str,
    ) -> Result<Source, RecordError> {
        let mut base = String::new();
        let (mut left_rest, mut right_rest) = (left, right);
        while let (Some((step, next)), Some((other, other_next))) =
            (left_rest.split_once('.'), right_rest.split_once('.'))
        {
            if step != other {
                break;
            }
            base.push_str(step);
            base.push('.');
            (left_rest, right_rest) = (next, other_next);
        }
        let base = Reach::new(self.schema, self.class, start, &format!("{base}id"))?;
        let classes = base
            .classes()
            .map(|name| {
                crate::query::class(self.schema, name)
                    .map(|info| (name.to_string(), info))
                    .map_err(unknown_class)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let from_base = |path: &str, rest: &str| {
            let reach = Reach::new(self.schema, self.class, &classes, rest)?;
            if reach.many {
                return Err(invalid(format!(
                    "'{text}' multiplies two values of the same record, and one record can have several of '{path}'"
                )));
            }
            Ok(reach)
        };
        Ok(Source::Product {
            left: from_base(left, left_rest)?,
            right: from_base(right, right_rest)?,
            base,
        })
    }
}

fn is_number(ty: &str) -> bool {
    matches!(ty, "integer" | "decimal")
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
        assert_eq!(text(number("19.95").times(number("-3"))), "-59.85");
        for (left, right, result) in [
            ("10", "4", "2.5"),
            ("2", "3", "0.666667"),
            ("-2", "3", "-0.666667"),
            ("2", "-3", "-0.666667"),
            ("0.5", "1000", "0.0005"),
            ("1e3", "0.03", "33333.333333"),
            ("0.0000005", "1", "0.0000005"),
            ("0", "7", "0"),
        ] {
            assert_eq!(text(number(left).divided_by(number(right))), result);
        }
        assert!(number("1e40").plus(number("1")).is_none());
        assert!(number("92345678901234567891")
            .times(number("12345678901234567891"))
            .is_none());
    }
}
