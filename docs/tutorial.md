# Tutorial: model your own domain

This tutorial builds a small lending library from an empty project. The same steps work for your own domain.

## 1. Write down the questions first

A good model starts from the questions you need answered:

- Which books are out on loan?
- Which member has a given book?

The nouns become **classes** (`Book`, `Member`, `Loan`). The facts about them become **attributes**. The connections become **relations**.

## 2. Start an empty project

```sh
lattice init library
cd library
```

## 3. Describe the domain

Replace the contents of `ontology.yaml`:

```yaml
name: library
version: 0.1.0
description: A small lending library.

enums:
  LoanStatus:
    values: [out, returned]

classes:
  Member:
    description: A person who may borrow books.
    attributes:
      name: {type: string, required: true}

  Book:
    description: One physical book on the shelves.
    attributes:
      title: {type: string, required: true}
      year: {type: integer, min: 1450}

  Loan:
    description: One member borrowing one book.
    attributes:
      due: {type: date, required: true}
      status: {type: LoanStatus, required: true}
    relations:
      member: {to: Member, required: true}
      book: {to: Book, required: true}
```

`Loan` is its own class because borrowing has facts of its own: a due date and a status. A relation cannot hold attributes.

```sh
lattice check
```

## 4. Add to it from the command line

You can edit the file by hand or use `lattice add`:

```sh
lattice add attr Member email:string
lattice add class Author
lattice add attr Author name:string:required
lattice add rel Book authors:Author:many
lattice check
```

`check` now warns that class `Author` has no description (`LAT-W002`). Warnings do not fail a check. Add a `description` under `Author` to clear it.

## 5. Add records

```sh
lattice add record Member m1 --attrs '{"name":"Ada","email":"ada@example.org"}'
lattice add record Book b1 --attrs '{"title":"Emma","year":1815}'
lattice add record Loan l1 --attrs '{"due":"2026-02-01","status":"out"}'
lattice link Loan l1 member m1
lattice link Loan l1 book b1
lattice check-data
```

## 6. Answer the questions

```sh
lattice query Loan --where status=out --follow book --follow member
```

Save the question in `competency-questions.json` so it keeps being checked:

```json
{
  "questions": [
    {
      "question": "Which books are out on loan?",
      "query": {"class": "Loan", "where": ["status=out"], "follow": ["book"]},
      "expected": [{"id": "l1", "followed": {"book": [{"id": "b1"}]}}]
    }
  ]
}
```

```sh
lattice test
```

## 7. Change the model safely

Keep a copy, make a change, and compare:

```sh
cp ontology.yaml before.yaml
lattice add attr Member phone:string:required
lattice diff before.yaml ontology.yaml
```

```text
breaking  Member.phone  required attribute added
1 change: 1 breaking, 0 additive, 0 cosmetic
```

It is breaking because existing members have no phone, and `lattice check-data` now says so. Make the attribute optional, or give every member a phone. When you are done, delete `before.yaml`. In a Git project you can compare with an earlier commit instead ([CI guide](ci.md)).

## Next

The [schema language](schema.md) lists every key you can use.
