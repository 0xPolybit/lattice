# lattice-ontology

The Lattice core. It reads `ontology.yaml`, checks it against [docs/04](../../docs/04-schema-language.md), and prints the findings. It is part of Phase 0, after the parser spike ([ADR-011](../../docs/14-decisions.md)).

**Built so far:** the schema reader (with the reader policy from ADR-011), the schema shape checks, the semantic checks, the `lattice check` command, the `lattice init` command with two starter templates, `blank` and `shop`, the `lattice show` command, the `lattice fmt` command, the `lattice add` command, the `lattice diff` command, the `lattice export jsonschema`, `lattice export owl`, and `lattice export shacl` commands.

**Not built yet:** the exports to Python, TypeScript, and Markdown, `check-data`, the Python and Node bindings, and package imports. Imports and references to packages are reported as LAT-E009 until package support exists.

## Run it

```bash
cargo run -p lattice-ontology -- check examples/shop
```

The command reads `ontology.yaml` in the folder, or the file you name. It prints each finding with its code, its position, the line, and a hint, then a count line. Exit codes: `0` means no errors, `1` means the check found errors, and `2` means the command was used wrongly or a file cannot be read.

`lattice init NAME` creates a folder named `NAME` in the current folder. The folder holds `ontology.yaml`, `lattice.toml`, a `.gitignore` that ignores `.lattice/`, and an empty `data/` folder. `--template` picks the starter: `blank` (the default) or `shop`. The name must use lowercase letters, digits, and hyphens. The command never writes into a folder that already has files in it.

`lattice show` prints the design in `ontology.yaml`: the name and version, the enums, and every class with its attributes and relations. `lattice show NAME` prints one class, with the members it inherits from its parents. Both need a file that checks with no errors. If the file has errors, `show` prints them as `check` does and exits with `1`. A class name that does not exist exits with `2`, with the closest name as a hint.

`lattice fmt` rewrites `ontology.yaml` in the canonical layout: keys in the order of docs/04, two-space indentation, and quotes only where a value needs them. `lattice fmt --check` writes nothing, and exits with `1` if the file would change. `fmt` refuses a file with errors, and it refuses a file with a comment, because comments are not kept yet. It also refuses a link, or a file with more than one name, because replacing either would leave the other name with the old text.

`lattice add` changes the design without rewriting the file: `lattice add class NAME`, `lattice add attr CLASS NAME:TYPE[:required][:unique][:many]`, and `lattice add rel CLASS NAME:TARGET:one|many[:required]`. The new lines go where they belong, so comments and the rest of the file stay as they were. A class or section written on one line is refused, with a hint. Before it writes, the command reads the new text back and checks that the design is the old design plus the new item. It refuses a name that breaks the naming rules, a name the record format reserves, a duplicate, an unknown class or type, and a link.

`lattice diff OLD NEW` compares two designs, and prints each change as breaking, additive, or cosmetic, with a summary line. `--fail-on breaking` exits with `1` when a breaking change is found, so a build can stop. Each argument is a file, or a folder that holds `ontology.yaml`. Both designs must pass the checks with no errors. Renames are not detected: a renamed class or attribute shows as a removal and an addition, so it counts as breaking. It checks that the new layout reads back as the same design before it writes anything, and it writes through a temporary file.

`lattice export jsonschema` writes the design as JSON Schema (draft 2020-12) to standard output, so `lattice export jsonschema > schema.json` saves it. Each enum and each class becomes an entry in `$defs`. A child class refers to its parent with `allOf`, and a relation holds the identifier of its target, or a list of identifiers when it allows many. `unique` is not written, because JSON Schema cannot express it, and `lattice check` still enforces it. Before it writes, the command checks what JSON Schema cannot express, and refuses with `LAT-E020`, writing nothing to standard output. A pattern is written only when every part reads the same way in JSON Schema: literal characters, escapes of syntax characters, `\n`, `\t`, `\xHH`, and `\uHHHH`, anchors, `(?:...)` groups, quantifiers that follow a character, an escape, a class, or a group (a `?` after a quantifier makes it lazy), and classes of plain characters and ranges. Anything else is refused and named, such as `\d`, `\b`, `\u{...}`, the dot, a class inside a class, a set operation (`&&`, `--`, `~~`), or a quantifier after `^`, `$`, or another quantifier. The export also refuses a character beyond U+FFFF in a pattern, a class or enum name with a character other than a letter, a digit, `_`, or `-`, and an enum and a class that share a name. Errors and refusals go to standard error, so a redirected file is empty after a refusal. `lattice export owl` writes the design as Turtle, to standard output. A class is an `owl:Class`, and an enum is a class whose values are listed with `owl:oneOf`. Each value is an individual named `Enum.value`, and any character other than a letter, a digit, `-`, `.`, `_`, or `~` is percent-encoded. Each attribute and relation is a property named `Class.name`, so two classes can each have a `name` without sharing one. A scalar attribute is an `owl:DatatypeProperty` with an XSD range. A relation, or an attribute whose type is an enum, is an `owl:ObjectProperty` whose range is the target. A property that holds one value is an `owl:FunctionalProperty`. An abstract class and a unique attribute carry a note in their comments, because OWL cannot state either rule. OWL cannot state `required`, `pattern`, `min`, `max`, `unit`, `inverse`, or `examples`, so they are not written, and SHACL and the checks carry them. The export needs a namespace: an IRI with a scheme that ends in `#` or `/` and has no other `#`, such as `https://example.org/shop#`. The ontology is named by the namespace exactly as written, so that two namespaces never name one ontology. It refuses a missing or malformed namespace, a class, enum, attribute, or relation name with a character other than a letter, a digit, `_`, or `-`, and an enum and a class that share a name. Errors and refusals go to standard error, as they do for JSON Schema. `lattice export shacl` writes SHACL shapes as Turtle. Each class is a node shape named `ClassShape`, which targets the class with `sh:targetClass`, so a class named `CustomerShape` next to `Customer` is refused. The shape has one property shape for each attribute and relation of its class and of each class it inherits from, so a child's shape is flattened. Each property shape names the same property as the OWL export. A scalar attribute has `sh:datatype`, an enum attribute has `sh:in` with the enum's individuals, and a relation has `sh:class`. `required` gives `sh:minCount 1`, and a property that holds one value gives `sh:maxCount 1`. `min` and `max` give `sh:minInclusive` and `sh:maxInclusive`. A `pattern` is `sh:pattern`, which SHACL reads as XPath 2.0 does, so a pattern that uses `\x41`, `\f`, `\s`, `\w`, or `(?:` is refused, and so is an unescaped `^` inside a class or a `-` that is neither first, last, nor a range. The descriptions, and the notes for abstract classes and unique attributes, are `sh:description`. `unique` is not in SHACL Core, so Lattice checks it and the shapes do not state it. `synonyms`, `unit`, `inverse`, and `examples` are not written. The namespace and the naming rules are the same as for OWL. The other formats are not built yet, so `lattice export python` and the rest exit with `2`, whatever the design.

## Test it

```bash
cargo test -p lattice-ontology
```

The tests cover every rule in docs/04, the reader policy (nesting of 64 levels in each form, anchors and alias bombs, duplicate keys, NUL bytes, invalid UTF-8, the 1 MiB limit, and positions counted in characters), the exit codes, golden files for a known report (`tests/golden/shop-typo.txt`) and for the shop design (`tests/golden/shop-show.txt`), the starters that `lattice init` writes, the `show` command, and the JSON Schema export, with a golden file for the shop design (`tests/golden/export/shop.schema.json`). The OWL export has a golden file for the shop design (`tests/golden/export/shop.owl.ttl`), and its output is read back by oxttl, a second Turtle parser, which checks the statements that the mapping in docs/04 promises. The SHACL export has a golden file (`tests/golden/export/shop.shacl.ttl`), and its shapes are checked property by property.

## Where things are

- `src/yaml.rs`: the reader. It builds the tree from saphyr's event parser and enforces the policy.
- `src/schema.rs`: builds the schema model and checks the shape of each value.
- `src/check.rs`: the rules that need the whole schema, such as class references and inheritance cycles.
- `src/report.rs` and `src/main.rs`: the findings, their layout, and the command line.
- `src/show.rs`: the views that `lattice show` prints, the whole design and one class.
- `src/canon.rs`: the canonical layout that `lattice fmt` writes, and the check that the layout reads back as the same design.
- `src/add.rs`: the `lattice add` command, which inserts the new lines as text.
- `src/files.rs`: the link check and the atomic write that the commands share.
- `src/diff.rs`: the comparison of two designs and the category of each change.
- `src/names.rs`: naming rules and the suggestions for close matches.
- `src/init.rs` and `templates/`: the starters that `lattice init` writes.
- `src/export/`: the exports. `mod.rs` holds the formats and the checks that refuse a design a format cannot express. `jsonschema.rs` writes JSON Schema, `owl.rs` writes OWL as Turtle, `shacl.rs` writes SHACL shapes, and `turtle.rs` holds the Turtle that the OWL and SHACL exports share.

## Limits in this version

- A file is at most 1 MiB.
- Nesting is at most 64 levels, and anchors, aliases, and a second document are rejected.
- Patterns use Rust's regular-expression syntax. A pattern that JSON Schema reads differently is refused at export with `LAT-E020`, and so is one that SHACL, which reads patterns as XPath does, reads differently.
- The crate is not published yet (`publish = false`). The first release reserves the name ([ADR-014](../../docs/14-decisions.md)).
