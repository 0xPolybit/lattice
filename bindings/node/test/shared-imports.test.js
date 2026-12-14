'use strict';

// Both shared-import examples must produce the same golden output as the Rust and Python tests.

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const { Project } = require('..');

const REPO = path.resolve(__dirname, '..', '..', '..');
const EXAMPLES = path.join(REPO, 'examples', 'shared-imports');
const EXPECTED = path.join(EXAMPLES, 'expected');

function golden(name) {
  return fs.readFileSync(path.join(EXPECTED, name), 'utf8');
}

for (const name of ['shop', 'clinic']) {
  test(`the ${name} shared-import example matches the golden output`, () => {
    const project = Project.open(path.join(EXAMPLES, name));
    assert.equal(project.isValid(), true, JSON.stringify(project.diagnostics()));
    assert.equal(project.show(), golden(`${name}.show.txt`));
    assert.equal(project.export('linkml'), golden(`${name}.linkml.yaml`));
  });
}

test('the shared terms follow the projects own terms', () => {
  const shop = Project.open(path.join(EXAMPLES, 'shop'));
  assert.deepEqual(shop.classes(), ['Customer', 'Party']);
  assert.equal(shop.enums()[0].name, 'PartyKind');
});
