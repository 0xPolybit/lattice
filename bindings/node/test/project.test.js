'use strict';

// Tests for the Node library. The export tests read the golden files of the Rust crate, so the Node output is checked
// against the same files as the Rust output.

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { Project } = require('..');

const REPO = path.resolve(__dirname, '..', '..', '..');
const SHOP = path.join(REPO, 'examples', 'shop');
const CORE_GOLDEN = path.join(REPO, 'crates', 'lattice-ontology', 'tests', 'golden');
const EXPORT_GOLDEN = path.join(CORE_GOLDEN, 'export');

const SMALL = `name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
      email: {type: string}
`;

const SMALL_WITHOUT_EMAIL = `name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
`;

const BROKEN = `name: shop
version: 0.1.0
description: A test design.
classes:
  Order:
    description: An order.
    relations:
      customer: {to: Custmer, required: true}
`;

const PARTIES = `name: demo
version: 0.1.0
classes:
  Party:
    description: A person or organisation.
    abstract: true
    synonyms: [agent]
    attributes:
      name: {type: string, required: true}
    relations:
      owns: {to: Asset, many: true}
  Asset:
    description: Something that can be owned.
  Customer:
    is_a: Party
    description: A buyer.
    attributes:
      email: {type: string, required: true}
`;

// A valid design whose attribute name is a JavaScript-reserved word for Python, so the Python export refuses it.
const FROM_ATTRIBUTE = `name: shop
version: 0.1.0
classes:
  Order:
    description: An order.
    attributes:
      from: {type: string}
`;

// A valid design without a namespace, which the OWL export refuses.
const NO_NAMESPACE = `name: shop
version: 0.1.0
description: A test design.
classes:
  Thing:
    description: A thing.
`;

function productWithMin(value) {
  return `name: demo
version: 0.1.0
classes:
  Product:
    description: A product.
    attributes:
      weight: {type: decimal, min: ${value}}
`;
}

/** The minimum of the one attribute in a design made by productWithMin, as written. */
function minimumOfWeight(text) {
  return Project.fromText(productWithMin(text)).classInfo('Product').attributes[0].min;
}

/** A validation function for assert.throws that accepts an error with the given code. */
function withCode(code) {
  return (error) => error.code === code;
}

/** Runs the action in a new folder under the temporary folder, and removes the folder afterwards. */
function withFolder(name, action) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), `lattice-node-${name}-`));
  try {
    return action(folder);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
}

test('open reads the shop folder and checks it', () => {
  const project = Project.open(SHOP);
  assert.equal(project.isValid(), true);
  assert.deepEqual(project.classes(), ['Customer', 'Product', 'Order']);
  assert.ok(project.path.endsWith('ontology.yaml'));
});

test('a missing file throws an error whose code is the file error code', () => {
  assert.throws(() => Project.open(path.join(REPO, 'missing', 'design.yaml')), withCode('ENOENT'));
});

test('a design from text has no path', () => {
  assert.equal(Project.fromText(SMALL).path, null);
});

test('a design file opens by its own name, and bytes that are not UTF-8 are reported', () => {
  withFolder('open-file', (folder) => {
    const file = path.join(folder, 'design.yaml');
    fs.writeFileSync(file, SMALL);
    const project = Project.open(file);
    assert.deepEqual(project.classes(), ['Customer']);
    assert.ok(project.path.endsWith('design.yaml'));

    const bytes = path.join(folder, 'latin.yaml');
    fs.writeFileSync(
      bytes,
      Buffer.concat([Buffer.from('name: shop\nversion: 0.1.0\ndescription: caf'), Buffer.from([0xe9, 0x0a])]),
    );
    const invalid = Project.open(bytes);
    assert.equal(invalid.isValid(), false);
    assert.ok(invalid.diagnostics().some((finding) => finding.code === 'LAT-E010'));
  });
});

test('errors are listed with their places, and they refuse the operations', () => {
  const project = Project.fromText(BROKEN);
  assert.equal(project.isValid(), false);
  assert.ok(project.counts().errors >= 1);
  const finding = project.diagnostics().find((d) => d.code === 'LAT-E002');
  assert.equal(finding.severity, 'error');
  assert.equal(finding.line, 8);
  assert.throws(() => project.show(), (error) => {
    assert.equal(error.code, 'LATTICE_VALIDATION');
    assert.ok(error.diagnostics.some((d) => d.code === 'LAT-E002' && d.line === 8));
    return true;
  });
});

test('diff refuses a side with errors', () => {
  assert.throws(() => Project.fromText(SMALL).diff(Project.fromText(BROKEN)), withCode('LATTICE_VALIDATION'));
  assert.throws(() => Project.fromText(BROKEN).diff(Project.fromText(SMALL)), withCode('LATTICE_VALIDATION'));
});

test('every format of the shop is the golden file that the Rust tests read', () => {
  const project = Project.open(SHOP);
  const golden = {
    owl: 'shop.owl.ttl',
    shacl: 'shop.shacl.ttl',
    jsonschema: 'shop.schema.json',
    python: 'shop.python.py',
    typescript: 'shop.typescript.ts',
    markdown: 'shop.md',
  };
  for (const [format, file] of Object.entries(golden)) {
    assert.equal(project.export(format), fs.readFileSync(path.join(EXPORT_GOLDEN, file), 'utf8'), format);
  }
});

test('an export refusal carries each problem in its diagnostics', () => {
  assert.throws(() => Project.fromText(FROM_ATTRIBUTE).export('python'), (error) => {
    assert.equal(error.code, 'LATTICE_EXPORT');
    assert.match(error.message, /cannot express/);
    const problem = error.diagnostics.find((d) => d.code === 'LAT-E020');
    assert.equal(problem.line, 7);
    assert.match(problem.message, /from/);
    return true;
  });
  assert.throws(
    () => Project.fromText(NO_NAMESPACE).export('owl'),
    (error) => error.code === 'LATTICE_EXPORT' && error.diagnostics.some((d) => d.code === 'LAT-E020'),
  );
});

test('an unknown format throws with the code of a bad argument value', () => {
  assert.throws(
    () => Project.open(SHOP).export('pdf'),
    (error) => error.code === 'ERR_INVALID_ARG_VALUE' && error.message.includes('markdown'),
  );
});

test('show prints the golden file, and showClass prints what a class inherits', () => {
  assert.equal(Project.open(SHOP).show(), fs.readFileSync(path.join(CORE_GOLDEN, 'shop-show.txt'), 'utf8'));
  assert.match(Project.fromText(PARTIES).showClass('Customer'), /inherited from Party/);
});

test('a comment stops the layout, and the layout of a design without comments is stable', () => {
  assert.throws(
    () => Project.open(SHOP).canonicalText(),
    (error) => error.code === 'LATTICE_ERROR' && /comment/.test(error.message),
  );
  const first = Project.fromText(SMALL).canonicalText();
  assert.equal(Project.fromText(first).canonicalText(), first);
});

test('a class lists its inherited members under their owner', () => {
  const info = Project.fromText(PARTIES).classInfo('Customer');
  assert.equal(info.parent, 'Party');
  assert.deepEqual(info.attributes.map((a) => a.name), ['email', 'name']);
  assert.deepEqual(info.attributes.map((a) => a.owner), ['Customer', 'Party']);
  assert.deepEqual(info.relations.map((r) => [r.name, r.owner, r.target, r.many]), [['owns', 'Party', 'Asset', true]]);
});

test('numbers are kept exactly as they are written, however many digits they have', () => {
  assert.equal(minimumOfWeight('0'), '0');
  assert.equal(minimumOfWeight('-5'), '-5');
  assert.equal(minimumOfWeight('+5'), '+5');
  assert.equal(minimumOfWeight('1.0'), '1.0');
  assert.equal(minimumOfWeight('1e3'), '1e3');
  const digits = `1${'0'.repeat(4300)}`;
  assert.equal(minimumOfWeight(digits), digits);
});

test('an unknown class is refused with its name', () => {
  assert.throws(
    () => Project.open(SHOP).classInfo('Custmer'),
    (error) => error.code === 'LATTICE_ERROR' && error.message.includes("'Custmer'"),
  );
});

test('enums list their values in file order', () => {
  const [status] = Project.open(SHOP).enums();
  assert.equal(status.name, 'OrderStatus');
  assert.deepEqual(status.values, ['pending', 'paid', 'shipped', 'cancelled']);
});

test('addClass returns the new text and leaves the project unchanged', () => {
  const project = Project.fromText(SMALL);
  const edited = project.addClass('Shelf');
  assert.deepEqual(project.classes(), ['Customer']);
  assert.deepEqual(Project.fromText(edited).classes(), ['Customer', 'Shelf']);
});

test('a non-writing addAttribute leaves the project unchanged, and addRelation returns the relation', () => {
  const project = Project.fromText(SMALL);
  assert.match(project.addAttribute('Customer', 'phone:string'), /phone/);
  assert.equal(project.text, SMALL);

  const parties = Project.fromText(PARTIES);
  const relations = Project.fromText(parties.addRelation('Customer', 'placed:Asset:one:required'))
    .classInfo('Customer')
    .relations.map((r) => r.name);
  assert.deepEqual(relations, ['placed', 'owns']);
  assert.deepEqual(parties.classInfo('Customer').relations.map((r) => r.name), ['owns']);
});

test('a spec in the wrong form, or with an unknown target, is refused', () => {
  const project = Project.fromText(SMALL);
  assert.throws(() => project.addAttribute('Customer', 'phone'), withCode('LATTICE_ERROR'));
  assert.throws(() => project.addRelation('Customer', 'owns:Nowhere:many'), withCode('LATTICE_ERROR'));
});

test('write changes the file, and the project describes the text it wrote', () => {
  withFolder('write', (folder) => {
    const file = path.join(folder, 'ontology.yaml');
    fs.writeFileSync(file, SMALL);
    const project = Project.open(file);
    const text = project.addAttribute('Customer', 'code:string:required:unique', { write: true });
    assert.equal(text, fs.readFileSync(file, 'utf8'));
    assert.equal(project.text, text);
    assert.equal(project.classInfo('Customer').attributes.at(-1).name, 'code');
  });
});

test('a change to a design from text cannot be written', () => {
  assert.throws(
    () => Project.fromText(SMALL).addClass('Shelf', { write: true }),
    (error) => error.code === 'LATTICE_ERROR' && /not read from a file/.test(error.message),
  );
});

test('a file deleted before a write throws ENOENT and leaves the project as it was', () => {
  withFolder('deleted', (folder) => {
    const file = path.join(folder, 'design.yaml');
    fs.writeFileSync(file, SMALL);
    const project = Project.open(file);
    fs.rmSync(file);
    assert.throws(
      () => project.addClass('Shelf', { write: true }),
      (error) => error.code === 'ENOENT' && error.message.includes('design.yaml'),
    );
    assert.equal(project.text, SMALL);
    assert.deepEqual(project.classes(), ['Customer']);
  });
});

test('a write to a file that has errors is refused and leaves the file as it was', () => {
  withFolder('broken', (folder) => {
    const file = path.join(folder, 'ontology.yaml');
    fs.writeFileSync(file, BROKEN);
    const project = Project.open(file);
    assert.throws(() => project.addClass('Shelf', { write: true }), withCode('LATTICE_VALIDATION'));
    assert.equal(fs.readFileSync(file, 'utf8'), BROKEN);
  });
});

test('diff lists each change with its category', () => {
  const changes = Project.fromText(SMALL).diff(Project.fromText(SMALL_WITHOUT_EMAIL));
  assert.equal(changes.length, 1);
  assert.equal(changes[0].category, 'breaking');
  assert.equal(changes[0].location, 'Customer.email');
});

test('a class has every key with its value, and a value that is not set is null', () => {
  const catalogue = `name: catalogue
version: 1.2.3
description: Things for sale.
namespace: https://example.org/catalogue#
enums:
  Colour:
    description: The colours a product comes in.
    values: [red, green_blue]
classes:
  Item:
    description: A thing for sale.
    abstract: true
    synonyms: [article, good]
    examples: [a mug, a lamp]
  Product:
    description: A product in the catalogue.
    is_a: Item
    attributes:
      sku: {type: string, required: true, unique: true, pattern: '^[A-Z]{3}$', description: 'The stock code.', synonyms: [code], examples: [ABC]}
      price: {type: decimal, required: true, min: 0, max: 1000, unit: EUR}
      tags: {type: string, many: true}
      colour: {type: Colour}
    relations:
      supplier: {to: Supplier, required: true, inverse: supplies, description: 'Who makes it.'}
  Supplier:
    description: 'A maker of products.'
    relations:
      supplies: {to: Product, many: true, inverse: supplier}
`;
  const design = Project.fromText(catalogue);
  assert.deepStrictEqual(design.classInfo('Product'), {
    name: 'Product',
    iri: null,
    deprecated: null,
    description: 'A product in the catalogue.',
    parent: 'Item',
    isAbstract: false,
    synonyms: [],
    examples: [],
    attributes: [
      {
        name: 'sku', iri: null, deprecated: null, owner: 'Product', type: 'string', required: true, unique: true, many: false,
        pattern: '^[A-Z]{3}$', min: null, max: null, unit: null, description: 'The stock code.',
        synonyms: ['code'], examples: ['ABC'],
      },
      {
        name: 'price', iri: null, deprecated: null, owner: 'Product', type: 'decimal', required: true, unique: false, many: false,
        pattern: null, min: '0', max: '1000', unit: 'EUR', description: null, synonyms: [], examples: [],
      },
      {
        name: 'tags', iri: null, deprecated: null, owner: 'Product', type: 'string', required: false, unique: false, many: true,
        pattern: null, min: null, max: null, unit: null, description: null, synonyms: [], examples: [],
      },
      {
        name: 'colour', iri: null, deprecated: null, owner: 'Product', type: 'Colour', required: false, unique: false, many: false,
        pattern: null, min: null, max: null, unit: null, description: null, synonyms: [], examples: [],
      },
    ],
    relations: [
      {
        name: 'supplier', iri: null, deprecated: null, owner: 'Product', target: 'Supplier', required: true, many: false,
        inverse: 'supplies', description: 'Who makes it.',
      },
    ],
    metrics: [],
    ownedBy: null,
    review: null,
  });
  assert.deepStrictEqual(design.enums(), [
    {
      name: 'Colour', iri: null, deprecated: null, description: 'The colours a product comes in.',
      values: ['red', 'green_blue'],
      valueDetails: [
        { name: 'red', iri: null, deprecated: null },
        { name: 'green_blue', iri: null, deprecated: null },
      ],
      ownedBy: null,
      review: null,
    },
  ]);
});

test('a finding, the counts, and a diff change have every key', () => {
  const finding = Project.fromText(BROKEN).diagnostics().find((d) => d.code === 'LAT-E002');
  assert.deepStrictEqual(Object.keys(finding).sort(), ['code', 'column', 'hint', 'length', 'line', 'message', 'severity']);
  assert.ok(finding.hint === null || typeof finding.hint === 'string');
  assert.deepStrictEqual(Object.keys(Project.fromText(BROKEN).counts()).sort(), ['errors', 'hints', 'warnings']);
  const [change] = Project.fromText(SMALL).diff(Project.fromText(SMALL_WITHOUT_EMAIL));
  assert.deepStrictEqual(Object.keys(change).sort(), ['category', 'location', 'message']);
});

test('a path with a NUL character throws ERR_INVALID_ARG_VALUE, as Node reports it', () => {
  assert.throws(() => Project.open('bad\u0000name'), withCode('ERR_INVALID_ARG_VALUE'));
});

test('a write refused because the file has errors carries the findings', () => {
  withFolder('refused-findings', (folder) => {
    const file = path.join(folder, 'ontology.yaml');
    fs.writeFileSync(file, BROKEN);
    const project = Project.open(file);
    assert.throws(
      () => project.addClass('Shelf', { write: true }),
      (error) => error.code === 'LATTICE_VALIDATION' && error.diagnostics.some((d) => d.code === 'LAT-E002'),
    );
  });
});

test('an inherited member keeps its owner through every ancestor', () => {
  const chain = `name: demo
version: 0.1.0
classes:
  Root:
    description: The root.
    attributes:
      code: {type: string, required: true, unique: true}
  Party:
    is_a: Root
    description: A person or organisation.
    attributes:
      name: {type: string, required: true}
  Customer:
    is_a: Party
    description: A buyer.
    attributes:
      email: {type: string}
`;
  const info = Project.fromText(chain).classInfo('Customer');
  assert.equal(info.parent, 'Party');
  assert.deepStrictEqual(
    info.attributes.map((attribute) => [attribute.name, attribute.owner]),
    [['email', 'Customer'], ['name', 'Party'], ['code', 'Root']],
  );
});

test('a design whose parents do not resolve is refused by the query', () => {
  const cycle = `name: demo
version: 0.1.0
classes:
  Alpha:
    is_a: Beta
    description: A.
  Beta:
    is_a: Alpha
    description: B.
`;
  assert.throws(() => Project.fromText(cycle).classInfo('Alpha'), withCode('LATTICE_VALIDATION'));
});

test('queryRecords filters records and supports an event-time cutoff', () => {
  withFolder('query-records', (folder) => {
    const file = path.join(folder, 'ontology.yaml');
    const schema = SMALL.replace(
      '      email: {type: string}\n',
      '      email: {type: string}\n    relations:\n      owns: {to: Asset}\n  Asset:\n    description: An asset.\n    attributes:\n      sku: {type: string}\n',
    );
    fs.writeFileSync(file, schema);
    fs.mkdirSync(path.join(folder, 'data'));
    fs.writeFileSync(
      path.join(folder, 'data', 'customer.jsonl'),
      '{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada Lovelace","email":"ada@example.org"},"at":"2026-11-28T09:00:00Z"}\n{"op":"link","class":"Customer","id":"c-1","relation":"owns","to":"a-1","at":"2026-11-28T09:02:00Z"}\n',
    );
    fs.writeFileSync(
      path.join(folder, 'data', 'asset.jsonl'),
      '{"op":"put","class":"Asset","id":"a-1","attrs":{"sku":"SKU-1"},"at":"2026-11-28T09:01:00Z"}\n',
    );
    const project = Project.open(file);
    const rows = project.queryRecords('Customer', {
      filters: ['name~Ada'],
      follow: ['owns'],
    });
    assert.equal(rows.length, 1);
    assert.equal(rows[0].id, 'c-1');
    assert.equal(rows[0].attrs.email, 'ada@example.org');
    assert.equal(typeof rows[0].updatedAt, 'string');
    assert.equal(rows[0].updated_at, undefined);
    assert.equal(rows[0].followed.owns[0].id, 'a-1');
    assert.equal(rows[0].followed.owns[0].attrs.sku, 'SKU-1');
    assert.equal(typeof rows[0].followed.owns[0].updatedAt, 'string');
    assert.deepStrictEqual(project.queryRecords('Customer', {
      filters: ['name~Ada'],
      asOf: '2000-01-01T00:00:00Z',
    }), []);
  });
});

test('find leads from a synonym to the term', () => {
  const [term] = Project.open(SHOP).find('client', 1);
  assert.equal(term.name, 'Customer');
  assert.deepEqual(term.synonyms, ['client', 'buyer']);
});

test('queryTotals adds up linked records for each group', () => {
  assert.deepEqual(
    Project.open(SHOP).queryTotals('Order', { totals: ['count', 'sum:items.price'], groupBy: ['status'] }),
    [
      { group: { status: 'pending' }, totals: { count: 1, 'sum:items.price': 28.45 } },
      { group: { status: 'shipped' }, totals: { count: 1, 'sum:items.price': 4 } },
    ],
  );
});

test('queries can leave out, sort, and stop early', () => {
  const project = Project.open(SHOP);
  const [order] = project.queryRecords('Order', { filters: ['status!=cancelled'], sort: ['placed_at:desc'], limit: 1 });
  assert.equal(order.id, 'ord-101');
  const top = project.queryTotals('Order', {
    totals: ['sum:items.price'], groupBy: ['customer.name'], sort: ['sum:items.price:desc'], limit: 1,
  });
  assert.deepEqual(top, [{ group: { 'customer.name': 'Ada Lovelace' }, totals: { 'sum:items.price': 28.45 } }]);
  const small = project.queryTotals('Order', {
    totals: ['sum:items.price'], groupBy: ['customer.name'], having: ['sum:items.price<20'],
  });
  assert.deepEqual(small, [{ group: { 'customer.name': 'Grace Hopper' }, totals: { 'sum:items.price': 4 } }]);
  const customers = project.queryTotals('Order', { groupBy: ['customer.id'], countGroups: 'customer.id' });
  assert.deepEqual(customers, [{ group: {}, totals: { count: 2 } }]);
  const latest = { latest: 'placed_at', forEach: 'customer.id', thenWhere: ['status=shipped'] };
  assert.deepEqual(project.queryRecords('Order', latest).map((found) => found.id), ['ord-101']);
  assert.deepEqual(project.queryTotals('Order', latest), [{ group: {}, totals: { count: 1 } }]);
});

test('a metric is listed with its class and used as a total', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'lattice-metric-'));
  try {
    fs.writeFileSync(path.join(dir, 'ontology.yaml'), [
      'name: shop', 'version: 0.1.0', 'classes:', '  Order:', '    description: A purchase.',
      '    attributes:', '      amount: {type: decimal}', '      paid: {type: boolean}',
      '    metrics:', '      revenue: {total: sum:amount, where: [paid=true], owner: sales, reviewed: {by: Ada, date: 2026-12-24, digest: old}}', '',
    ].join('\n'));
    const project = Project.open(dir);
    const [metric] = project.classInfo('Order').metrics;
    assert.deepEqual([metric.name, metric.total, metric.filters], ['revenue', 'sum:amount', ['paid=true']]);
    assert.equal(metric.ownedBy, 'sales');
    assert.deepEqual({ ...metric.review }, { by: 'Ada', date: '2026-12-24', current: false });
    assert.deepEqual(project.queryTotals('Order', { totals: ['revenue'] }), [{ group: {}, totals: { revenue: 0 } }]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('runQuestions passes every shop question, as lattice test does', () => {
  const report = Project.open(SHOP).runQuestions();
  assert.equal(report.passed, true);
  assert.equal(report.questions.length, 5);
  assert.equal(report.questions[0].number, 1);
  assert.ok(report.questions.every((question) => question.passed));
});

test('runQuestions in a folder without a question file names the file', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'lattice-node-questions-'));
  try {
    fs.writeFileSync(path.join(dir, 'ontology.yaml'), SMALL);
    assert.throws(() => Project.open(dir).runQuestions(), (error) => error.message.includes('competency-questions.json'));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
