'use strict';

const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { test } = require('node:test');

const source = path.resolve(__dirname, '..');
const repoLicense = path.resolve(source, '..', '..', 'LICENSE');
const parts = ['darwin-arm64', 'darwin-x64', 'linux-arm64-gnu', 'linux-x64-gnu', 'win32-x64-msvc'];

function moduleHeader(part) {
  if (part.startsWith('darwin')) {
    const bytes = Buffer.alloc(8);
    bytes.writeUInt32LE(0xfeedfacf, 0);
    bytes.writeUInt32LE(part.endsWith('arm64') ? 0x0100000c : 0x01000007, 4);
    return bytes;
  }
  if (part.startsWith('linux')) {
    const bytes = Buffer.alloc(20);
    bytes.writeUInt32BE(0x7f454c46, 0);
    bytes[4] = 2;
    bytes[5] = 1;
    bytes.writeUInt16LE(part.includes('arm64') ? 0xb7 : 0x3e, 18);
    return bytes;
  }
  const bytes = Buffer.alloc(70);
  bytes.write('MZ');
  bytes.writeUInt32LE(64, 0x3c);
  bytes.writeUInt32BE(0x50450000, 64);
  bytes.writeUInt16LE(0x8664, 68);
  return bytes;
}

function fixture(t) {
  const repo = fs.mkdtempSync(path.join(os.tmpdir(), 'lattice-release-'));
  t.after(() => fs.rmSync(repo, { recursive: true, force: true }));
  const root = path.join(repo, 'bindings', 'node');
  fs.mkdirSync(root, { recursive: true });
  fs.copyFileSync(repoLicense, path.join(repo, 'LICENSE'));
  for (const entry of ['package.json', 'LICENSE', 'README.md', 'index.js', 'index.d.ts', 'bin', 'scripts', 'npm']) {
    fs.cpSync(path.join(source, entry), path.join(root, entry), { recursive: true });
  }
  const manifestPath = path.join(root, 'package.json');
  const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  manifest.optionalDependencies = Object.fromEntries(parts.map((part) => [`lattice-ontology-${part}`, manifest.version]));
  fs.writeFileSync(manifestPath, JSON.stringify(manifest));
  for (const part of parts) {
    fs.writeFileSync(path.join(root, 'npm', part, `lattice-ontology.${part}.node`), moduleHeader(part));
  }
  return root;
}

function guard(root, mode, cwd = root) {
  return spawnSync(process.execPath, [path.join(root, 'scripts', 'release-guard.js'), mode], {
    cwd, encoding: 'utf8', timeout: 120000,
  });
}

test('a complete package has the exact expected packed files', (t) => {
  const root = fixture(t);
  const result = guard(root, 'root');
  assert.equal(result.status, 0, result.stderr);
});

test('an extra file in a listed directory is refused', (t) => {
  const root = fixture(t);
  fs.writeFileSync(path.join(root, 'bin', 'extra.js'), 'extra');
  const result = guard(root, 'root');
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /would pack.*bin\/extra\.js/);
});

test('paths that escape the package are refused', (t) => {
  const root = fixture(t);
  const file = path.join(root, 'package.json');
  const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
  manifest.files.push('../outside');
  fs.writeFileSync(file, JSON.stringify(manifest));
  const result = guard(root, 'root');
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /not a plain relative path/);
});

test('a missing packed platform README is refused', (t) => {
  const root = fixture(t);
  const folder = path.join(root, 'npm', 'linux-x64-gnu');
  fs.unlinkSync(path.join(folder, 'README.md'));
  const result = guard(root, 'platform', folder);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /README\.md is missing/);
});

test('a link inside a listed directory is refused', (t) => {
  const root = fixture(t);
  try {
    fs.symlinkSync(path.join(root, 'index.js'), path.join(root, 'bin', 'linked.js'), 'file');
  } catch (error) {
    if (['EPERM', 'EACCES'].includes(error.code)) return t.skip('creating symlinks is not permitted');
    throw error;
  }
  const result = guard(root, 'root');
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /symbolic link/);
});
