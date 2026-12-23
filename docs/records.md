# Records

A record is one actual thing: a customer, an order. Records live in `data/`, one JSON Lines file per class (`data/customer.jsonl`). These files are the source of truth, and Git can track and diff them.

## Create and update

```sh
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Customer cust-001 --attrs '{"name":"Ada King"}'
```

The first command creates the record. The second changes only `name`; `email` keeps its value.

## Link records

```sh
lattice link Order ord-100 customer cust-001
lattice link Order ord-100 items book-001
lattice unlink Order ord-100 items book-001
```

A relation with `many: false` holds one target, so a new link replaces the old one. A `many: true` relation holds a set.

## Look at one record

```sh
lattice show-record Customer cust-001
lattice show-record Customer cust-001 --format json
lattice show-record Customer cust-001 --as-of 2026-12-31T00:00:00Z
```

It shows the attributes, the links, where the values came from, the last change, and the records that link to this one.

## Duplicates

The same customer can end up as two records, say after two imports. `lattice duplicates` lists records that match once case, spacing, and punctuation are ignored:

```sh
lattice duplicates Customer
lattice duplicates Customer --by name
```

```text
Customer email "ada@example.org": cust-001, cust-007
To merge two, keeping the first: lattice merge <CLASS> <KEEP_ID> <OTHER_ID>
```

It compares the class's unique text attributes, or the ones you name with `--by`. A match is only a candidate, and nothing is merged until you say so:

```sh
lattice merge Customer cust-001 cust-007
```

Lattice shows what will happen and asks before writing (`--yes` skips the question):

- The first record's values win. It takes the values only the second one has, and lists are combined.
- Every link to the second record moves to the first.
- The second record is deleted. Views with `--as-of` an earlier time still show both.

In [`lattice explore`](explorer.md), the **Checks** page lists the duplicates, with a **Merge…** button for each. Choose **Compare** to match another text attribute, such as a name. To merge any two records, open one and choose **More actions**, then **Merge with…**. Both show the changes before you apply them.

Both records must be of the same class. There is no undo command, so commit your data first.

Importing the same file again keeps the merge: [`lattice import`](import.md#merged-records) skips the row of the merged record. If you add that record again with `lattice add record`, it is a record of its own again. `lattice forget` removes the record's history, including the merge, so an import can create it again.

## Delete and forget

| Command | What happens |
|---|---|
| `lattice delete Customer cust-001` | Hides the record. Its history stays in the file, and earlier views still show it. |
| `lattice forget Customer cust-001` | Removes every line about the record, after you confirm. Add `--yes` in scripts. |

`forget` does not rewrite Git history, and it does not remove links that other records hold to the forgotten one; `check-data` reports those.

## Check everything

```sh
lattice check-data
```

Each write is checked as you make it: the class, the attribute names and types, allowed values, patterns, limits, and uniqueness. Some things can only be checked once you are done, so `check-data` also reports:

- required attributes and relations that are still missing
- links to records that do not exist or were deleted

Records can be added in any order, so you may link to a record before you create it.

## Common problems

| Message | What to do |
|---|---|
| `unknown attribute 'nme' on class 'Customer'; did you mean 'name'?` | Use the attribute's name from `lattice show Customer` |
| `invalid JSON attributes object` | `--attrs` takes a JSON object in single quotes. PowerShell before 7.3 drops the double quotes inside it. |
| `value for unique attribute 'email' already belongs to another live record` | Update that record, or use another value |
| `record 'Order:ord-100' is missing required relation 'customer'` | Add the link with `lattice link`. It is fine to do this after adding the record. |

## The file format

Each line is one operation. Lattice adds lines and does not edit them.

```json
{"op":"put","class":"Customer","id":"cust-001","attrs":{"name":"Ada Lovelace","email":"ada@example.org"},"at":"2026-11-28T09:00:00Z","source":"import:customers.csv#row=1"}
{"op":"link","class":"Order","id":"ord-100","relation":"customer","to":"cust-001","at":"2026-11-28T09:05:01Z"}
```

| Field | Used by | Meaning |
|---|---|---|
| `op` | all | `put`, `unset`, `link`, `unlink`, or `delete` |
| `class`, `id` | all | The record. An `id` is unique within its class. |
| `attrs` | `put` | The values to set |
| `unset` | `unset` | The names of the attributes to clear, such as `["email"]`. Lattice 0.2.0 and earlier cannot read this operation. |
| `relation`, `to` | `link`, `unlink` | The relation and the target's `id` |
| `at` | all | When the change was made (RFC 3339 with a time zone) |
| `source` | optional | Where the value came from |
| `valid_from`, `valid_to` | optional | Dates (`YYYY-MM-DD`) for when the fact holds in the world |

You can edit these files by hand. Files are UTF-8, each line is at most 1 MiB, and many-valued attributes are JSON arrays. Lattice refuses to write to a log with a bad line and tells you which line to fix.

## History

Because nothing is overwritten, you can ask what Lattice knew at an earlier time with `--as-of` on [`query`](query.md) and `show-record`. It applies only the lines whose `at` is at or before that time.

## Next

[Import records from a file](import.md), or [query them](query.md).
