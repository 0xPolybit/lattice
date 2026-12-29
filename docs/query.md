# Query

`lattice query` lists the records of a class that match your filters.

```sh
lattice query Order
lattice query Order --where status=pending --follow customer
lattice query Customer --where 'name~Ada' --format json
lattice query Order --where 'placed_at>=2026-12-01T00:00:00Z' --where status=shipped
```

Quote any filter that contains `>`, `<`, `!`, `[`, or spaces, so the shell passes it through.

## Filters

| Filter | Matches |
|---|---|
| `status=pending` | equal |
| `status!=cancelled` | everything that `status=cancelled` does not match, so also records with no status |
| `status=[pending, paid]` | any of the list |
| `status!=[shipped, cancelled]` | none of the list |
| `email is missing`, `email is present` | records with no value, or with one |
| `name~Ada` | text containing `Ada` |
| `id=ord-100` | the record with that id |
| `price>10`, `price>=10`, `price<10`, `price<=10` | comparisons |

Repeat `--where` to require all of them. For a `many` attribute, a record matches when any value matches. Querying a class includes its subclasses.

A field can go through relations. This finds the orders placed by Ada, whatever her id is:

```sh
lattice query Order --where 'customer.name~Ada'
```

When a relation has several targets, one that matches is enough. With `!=`, none of them may match.

`is missing` and `is present` also take a relation:

```sh
lattice query Order --where 'customer is missing'
```

A value in a list cannot contain a comma.

## Follow relations

`--follow customer` adds the linked records to each result, one step deep. Repeat it for more relations.

## Sort and limit

`--sort` orders the records, and `--limit` shows only the first ones. Add `:desc` to put the largest or latest first.

```sh
lattice query Order --sort placed_at:desc --limit 10
lattice query Order --sort customer.name --sort placed_at
```

- Records with no value are last, in both directions. Records that are equal stay in order of id.
- A path such as `customer.name` works when each record has one of it at most.
- Text is ordered by its characters, so capitals come before small letters, and an enum by the text of its values.

## The latest for each

`--latest` with `--for-each` keeps one record for each value of a field: the one with the largest date, or other value. This gives the latest order of each customer:

```sh
lattice query Order --latest placed_at --for-each customer.id
```

`--where` chooses the records it picks from, and `--then-where` filters the ones it picked. These two ask for different things:

```sh
lattice query Order --latest placed_at --for-each customer.id --where status=shipped
lattice query Order --latest placed_at --for-each customer.id --then-where status=shipped
```

The first gives the latest shipped order of each customer. The second gives the customers' latest orders that are shipped, so a customer who has ordered again since is not in it.

- For the latest up to a day, filter first: `--where 'placed_at<2027-01-01T00:00:00Z'`.
- When two records have the same date, it keeps the one with the highest id. A longer id is higher, so `10` is after `9`.
- Records with no date or no customer are left out.
- Both fields can be paths such as `customer.id`, when each record has one of it at most.
- `--sort`, `--limit`, and [totals](#totals) then work on the records that are left: add `--total count --group-by status` for how many customers have a latest order of each status.

## Totals

`--total` works out amounts instead of listing records. Repeat it for more than one.

```sh
lattice query Order --where status=shipped --total count --total sum:items.price
lattice query Order --total count --group-by status
lattice query Order --total sum:items.price --group-by placed_at:month
```

| `--total` | Gives |
|---|---|
| `count` | The number of records |
| `sum:price`, `average:price` | For numbers. An average is rounded to 6 decimal places. |
| `min:price`, `max:price` | For numbers and dates |
| `distinct:customer.id` | How many different values there are, for a field of any type |
| `sum:quantity * unit_price` | The two multiplied for each record, then added up. Works with `average`, `min`, and `max` too. |
| `sum:price / count` | One total divided by another, rounded to 6 decimal places. Empty when there is nothing to divide by. |
| `revenue` | A [metric](schema.md#metrics) that your ontology defines, with its own filters |

To find the top ones, sort by a total. This gives the ten customers with the largest orders in all:

```sh
lattice query Order --total sum:items.price --group-by customer.name --sort sum:items.price:desc --limit 10
```

To ask how many customers ordered, and not how many orders there are, count the different ones. A customer with three orders counts once:

```sh
lattice query Order --where status=shipped --total distinct:customer.id
lattice query Order --total 'sum:items.price / distinct:customer.id'
```

The second gives the amount for each customer who ordered. Count `customer.id` and not `customer.name`, as two customers can share a name.

`--sort` takes any `--total` or `--group-by` of the same command, written the same way.

`--group-by` gives one line for each value, and counts when you name no total:

```text
status	count
pending	1
shipped	1
```

To see only some of the groups, filter them by a total with `--having`. This gives the customers whose orders are worth less than 20 in all:

```sh
lattice query Order --total sum:items.price --group-by customer.name --having 'sum:items.price<20'
```

`--where` chooses the records before they are added up, and `--having` the groups after. It takes the same [filters](#filters), on any `--total` or `--group-by` of the same command, written the same way. Repeat it to require all of them. A customer with no orders has no group, so is not in the answer.

To get how many groups there are instead of a list, name the field to count with `--count-groups`. This gives the number of customers whose orders are worth less than 20:

```sh
lattice query Order --total sum:items.price --group-by customer.id --having 'sum:items.price<20' --count-groups customer.id
```

Add another `--group-by` to count them for each of its values, such as the customers with two or more orders of each status:

```sh
lattice query Order --group-by status --group-by customer.id --having 'count>=2' --count-groups customer.id
```

The answer has a `count`, and no other totals. `--sort` and `--limit` then apply to these counts. Records with no customer are not counted as one, and a status that has no groups left is not in the answer.

- Both accept a path such as `customer.name`. Group by `customer.id` when two customers can share a name. Group dates with `:year`, `:month`, or `:day`; date-times are read in UTC.
- Sums are exact: `0.1` and `0.2` give `0.3`.
- A value is added once for each record that reaches it, so a product in two orders counts twice in `sum:items.price`.
- Quote a total that has spaces or `*`, so the shell passes it through: `--total 'sum:quantity * unit_price'`.
- `*` multiplies values of the same record. When an order has several lines, `sum:lines.quantity * lines.unit_price` takes each line's quantity with that line's price. A line that lacks one of them adds nothing.
- A total can multiply two fields and divide once. It has no `+`, `-`, or brackets.
- `sum` and `average` cannot be grouped by something a record can have several of, such as `items.sku`: the same order would be added to several groups.
- `--follow` lists records, so it does not combine with totals.

## Output

| `--format` | Output |
|---|---|
| `table` (default) | Tab-separated, one record a line |
| `json` | An array of records |
| `csv` | The same fields, with nested values as JSON |

A JSON result:

```json
[
  {
    "class": "Order",
    "id": "ord-100",
    "attrs": {"placed_at": "2026-01-15T10:00:00Z", "status": "pending"},
    "relations": {"customer": ["cust-001"], "items": ["book-001"]},
    "source": null,
    "valid_from": null,
    "valid_to": null,
    "updated_at": "2026-12-22T10:58:52.4234261Z",
    "followed": {}
  }
]
```

## Query a database

`--database shop.db` answers from a SQLite database instead of your records, and prints the SQL. `--database env:SHOP_DB` does the same for [PostgreSQL](tables.md#postgresql). First [name its tables](tables.md#query-the-database).

## Look back in time

```sh
lattice query Order --where status=pending --as-of 2026-12-31T00:00:00Z
```

This reads only the changes made at or before that moment.

## Speed

A selective equality filter builds an index in `.lattice/` the first time after your data changes, and later queries reuse it. It is only a cache: you can delete it at any time.

A [`sqlite` build](install.md#optional-features) adds `--accelerator sqlite`, which keeps the same cache in a SQLite file. Results are identical.

## Next

[Turn a query into a test](testing.md).
