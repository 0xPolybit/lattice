# lattice-ontology for Node

The Node library for Lattice. It reads, checks, queries, changes, and exports an ontology design written in plain YAML. It is a thin layer over the Rust core, so each call gives what the `lattice` command gives.

```js
const { Project } = require('lattice-ontology');

const project = Project.open('examples/shop'); // a folder, through its ontology.yaml, or a file
project.isValid();                             // true when the design has no errors
project.classes();                             // ['Customer', 'Product', 'Order']
project.classInfo('Order');                    // the class, with the members it inherits
project.queryRecords('Order', { filters: ['status=pending'], follow: ['customer'] });
console.log(project.export('owl'));            // owl, shacl, jsonschema, python, typescript, markdown, linkml, ossie
project.addAttribute('Order', 'total:decimal:required', { write: true }); // changes ontology.yaml
```

The methods throw an `Error` whose `code` says what refused the call:

- `LATTICE_VALIDATION`: the design has errors. The `diagnostics` array lists each finding, with its `code`, `severity`, `message`, `line`, `column`, `length`, and `hint`.
- `LATTICE_EXPORT`: the design is valid, but the format cannot express it. The `diagnostics` array lists each problem.
- `LATTICE_ERROR`: any other refusal, such as an unknown class or a change that the file does not allow.
- `ERR_INVALID_ARG_VALUE`: the format name is not one of the seven formats.
- A file that cannot be found, read, or created throws `ENOENT`, `EACCES`, or `EEXIST`, the codes that Node uses for those failures. A name that is not a valid path throws `ERR_INVALID_ARG_VALUE`. Any other file failure, such as a full disk, throws `LATTICE_ERROR`.

`Project.fromText` checks text that is already in memory. The `add*` methods return the new text unless `{ write: true }` is given, which changes the file as the command does. A number is returned as the text it was written as, such as `'1.0'` or `'1e3'`, because a JavaScript number cannot keep every digit. The properties of a class use JavaScript names, such as `isAbstract`.

Record queries are available on a `Project.open` instance. Filters use `field=value`, `field~text`, or comparisons such as `age>=18`; `follow` includes one level of related records, and `asOf` takes an RFC 3339 timestamp.
Query results use JavaScript property names such as `validFrom`, `validTo`, and `updatedAt`. The generated TypeScript declarations describe the query options and result shape.

`runQuestions()` runs the competency questions in `competency-questions.json` beside the design, as `lattice test` does, and returns `{ passed, questions }`. Each question has its `number` from 1, `question`, `passed`, and the `expected` and `actual` rows. It needs a design opened from a file or folder; `Project.fromText` has no question file to read.

The package also installs the `lattice` command, with the same commands and exit codes as the Rust binary. `runCli(args, { stdout, stderr })` runs the command in the current process and returns its exit code. The two callbacks receive the output in the order the command wrote it, and when they are not given the output goes to the process's own streams.

## Build and test

From the repository root:

```sh
cd bindings/node
npm install
npm run build
npm test
```

The tests read the golden files of the Rust crate, so they need a checkout of the repository.
