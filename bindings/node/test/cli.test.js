'use strict';

// Tests for the lattice command, run from the Node package. The export output is checked against the golden file
// that the Rust tests read, so the command line agrees in Rust and in Node.

const { test } = require('node:test');
const assert = require('node:assert/strict');
const childProcess = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { runCli } = require('..');
const pkg = require('../package.json');

const REPO = path.resolve(__dirname, '..', '..', '..');
const SHOP = path.join(REPO, 'examples', 'shop');
const EXPORT_GOLDEN = path.join(REPO, 'crates', 'lattice-ontology', 'tests', 'golden', 'export');
const BIN = path.join(__dirname, '..', 'bin', 'lattice.js');

const BROKEN = `name: shop
version: 0.1.0
description: A test design.
classes:
  Order:
    description: An order.
    relations:
      customer: {to: Custmer, required: true}
`;

/** Runs the lattice bin in Node, and returns the exit status and the output as text. */
function bin(args, cwd) {
  const result = childProcess.spawnSync(process.execPath, [BIN, ...args], {
    cwd,
    encoding: 'utf8',
  });
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

/** Runs the action in a new folder under the temporary folder, and removes the folder afterwards. */
function withFolder(name, action) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), `lattice-node-cli-${name}-`));
  try {
    return action(folder);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
}

test('runCli sends the output to the callbacks and returns the exit code', () => {
  const out = [];
  const err = [];
  const code = runCli(['--version'], { stdout: (text) => out.push(text), stderr: (text) => err.push(text) });
  assert.equal(code, 0);
  assert.ok(out.join('').includes(pkg.version));
  assert.deepEqual(err, []);
});

test('a usage error returns 2 and reports on the error stream', () => {
  const err = [];
  const code = runCli(['frobnicate'], { stdout: () => {}, stderr: (text) => err.push(text) });
  assert.equal(code, 2);
  assert.match(err.join(''), /frobnicate/);
});

test('check of the shop returns 0 and prints its summary through the callback', () => {
  const out = [];
  const code = runCli(['check', SHOP], { stdout: (text) => out.push(text), stderr: () => {} });
  assert.equal(code, 0);
  assert.match(out.join(''), /0 errors/);
});

test('a stream that throws makes the exit code 2', () => {
  const code = runCli(['check', SHOP], {
    stdout: () => {
      throw new Error('the stream is closed');
    },
    stderr: () => {},
  });
  assert.equal(code, 2);
});

test('the lattice bin prints the version and exits with its code', () => {
  const result = bin(['--version'], SHOP);
  assert.equal(result.status, 0, result.stderr);
  assert.ok(result.stdout.includes(pkg.version));
});

test('the lattice bin exits 2 for a usage error', () => {
  const result = bin(['frobnicate'], SHOP);
  assert.equal(result.status, 2);
  assert.equal(result.stdout, '');
  assert.match(result.stderr, /frobnicate/);
});

test('export markdown from the shop folder writes the golden file, and nothing to standard error', () => {
  const result = bin(['export', 'markdown'], SHOP);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, fs.readFileSync(path.join(EXPORT_GOLDEN, 'shop.md'), 'utf8'));
  assert.equal(result.stderr, '');
});

test('a design with errors exits 1 from check, and export writes nothing to standard output', () => {
  withFolder('errors', (folder) => {
    fs.writeFileSync(path.join(folder, 'ontology.yaml'), BROKEN);
    const checked = bin(['check'], folder);
    assert.equal(checked.status, 1, checked.stderr);
    assert.match(checked.stdout, /error/);
    const exported = bin(['export', 'owl'], folder);
    assert.equal(exported.status, 1);
    assert.equal(exported.stdout, '');
    assert.match(exported.stderr, /error/);
  });
});

test('a usage error still returns 2 when the error stream throws', () => {
  const code = runCli(['frobnicate'], {
    stdout: () => {},
    stderr: () => {
      throw new Error('the stream is closed');
    },
  });
  assert.equal(code, 2);
});

test('a stream that throws a value that is not an Error still makes the exit code 2', () => {
  const code = runCli(['check', SHOP], {
    stdout: () => {
      throw 'the stream is closed';
    },
    stderr: () => {},
  });
  assert.equal(code, 2);
});
