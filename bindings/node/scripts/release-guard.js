'use strict';

// The guard that runs before a package is packed or published. It stops an incomplete or wrong release from reaching
// npm, by checking what can be checked from the repository, and for the root package, what the registry already holds.
// RELEASING.md gives the order of the steps. The guard reads what is written in the packages: it cannot tell a module
// that was built from the release commit from one that was not, and that check belongs to the owner (RELEASING.md, step 2).
//
// Every field in a package manifest must be one the guard expects. A field that changes what npm packs or loads, such as
// exports, imports, or a bundled dependency, is refused until it has been checked here.
//
//   node scripts/release-guard.js root
//       the root package's prepack. The root must be named correctly, declare no platform, and carry the two scripts that
//       run this guard and no script that npm runs after it. Its version must be stable. It must name exactly the platform
//       packages in napi.targets, each at the root's version, and depend on none of them. Each platform folder must be a
//       complete package, checked as described below. The root's main, types, and bin files must be the package's entry
//       points, and its files must not pack a module.
//
//   node scripts/release-guard.js root-publish
//       the root package's prepublishOnly, which runs before prepack on publish. All of the above, and each platform
//       package must already be on the registry at the root's version, with the same integrity that npm gives its folder.
//
//   node ../../scripts/release-guard.js platform
//       a platform package's prepack and prepublishOnly. Its manifest must name the package at the root's version, and its
//       module, LICENSE, and both scripts must be in the folder, for this platform.

const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const ROOT_NAME = 'lattice-ontology';
const ROOT_PREPACK = 'node scripts/release-guard.js root';
const ROOT_PUBLISH = 'node scripts/release-guard.js root-publish';
const PLATFORM_COMMAND = 'node ../../scripts/release-guard.js platform';

// The fields that each manifest may have. The root's are the ones this repository writes; napi adds optionalDependencies to
// the root in the manifest step. A platform's are the ones that napi create-npm-dirs writes, and libc only for the Linux parts.
const ROOT_KEYS = [
  'name',
  'version',
  'description',
  'license',
  'main',
  'types',
  'bin',
  'files',
  'engines',
  'napi',
  'scripts',
  'devDependencies',
  'optionalDependencies',
];
const PLATFORM_KEYS = [
  'name',
  'version',
  'description',
  'license',
  'main',
  'os',
  'cpu',
  'libc',
  'files',
  'engines',
  'scripts',
];

// The entry points of the root. npm packs main, and packs types and bin only when files lists them, so these are the files
// that the root must name, and they are the only ones it may name.
const ROOT_MAIN = 'index.js';
const ROOT_TYPES = 'index.d.ts';
const ROOT_BIN = 'bin/lattice.js';

// The scripts that npm runs after the guard, or when the package is installed. A script that changed a file after the guard
// ran would make what the guard checked out of date, so these steps allow none of them.
const FORBIDDEN_HOOKS = [
  'prepare',
  'prepublish',
  'publish',
  'postpublish',
  'postpack',
  'preinstall',
  'install',
  'postinstall',
];

// A name in files must be a plain file or folder name. A glob, an extglob such as +(...), or any other pattern character
// would let npm expand the entry to files that the guard did not name.
const PLAIN_NAME = /^[A-Za-z0-9_-][A-Za-z0-9._-]*$/;

// The repository's LICENSE. Every package folder must hold a copy of it, byte for byte. The guard lives in
// bindings/node/scripts, so the repository is three folders up from its own folder.
const REPO_LICENSE = path.join(__dirname, '..', '..', '..', 'LICENSE');

// The root's manifest. A platform package reads its expected version from it, because the root's version is the one that
// every platform package must be at.
const ROOT_MANIFEST = path.join(__dirname, '..', 'package.json');

// The part of a platform package's name, and of its module's file name, for each Rust target that napi.targets can
// list. The part is the one that `napi artifacts` expects in the file name lattice-ontology.<part>.node.
const PART_FOR_TARGET = {
  'x86_64-pc-windows-msvc': 'win32-x64-msvc',
  'x86_64-apple-darwin': 'darwin-x64',
  'aarch64-apple-darwin': 'darwin-arm64',
  'x86_64-unknown-linux-gnu': 'linux-x64-gnu',
  'aarch64-unknown-linux-gnu': 'linux-arm64-gnu',
};

// What a platform package for each part must be: the file format and CPU of its module, and the os, cpu and libc that
// its manifest must declare. npm reads libc only on Linux, so the other parts declare none.
const PART_INFO = {
  'win32-x64-msvc': { format: 'pe', machine: 0x8664, os: 'win32', cpu: 'x64' },
  'darwin-x64': { format: 'macho', cputype: 0x01000007, os: 'darwin', cpu: 'x64' },
  'darwin-arm64': { format: 'macho', cputype: 0x0100000c, os: 'darwin', cpu: 'arm64' },
  'linux-x64-gnu': { format: 'elf', machine: 0x3e, os: 'linux', cpu: 'x64', libc: 'glibc' },
  'linux-arm64-gnu': { format: 'elf', machine: 0xb7, os: 'linux', cpu: 'arm64', libc: 'glibc' },
};

const FORMAT_NAME = { pe: 'Windows (PE)', macho: 'macOS (Mach-O)', elf: 'Linux (ELF)' };

// A stable version: three numbers. npm publishes a prerelease only with --tag, which these steps do not pass, so a
// prerelease is refused rather than left to fail at step 6.
const STABLE_VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

// How long npm may take to answer the registry or to describe a folder.
const NPM_TIMEOUT_MS = 120000;

function readJson(file) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch (error) {
    console.error(`release-guard: ${file} cannot be read as JSON here: ${error.message}`);
    process.exit(1);
  }
}

const manifest = readJson('package.json');
const mode = process.argv[2];

function refuse(message) {
  console.error(`${manifest.name}: ${message}`);
  process.exit(1);
}

// Refuses a manifest that has a field the guard does not expect.
function checkKeys(object, allowed, label) {
  for (const key of Object.keys(object)) {
    if (!allowed.includes(key)) {
      refuse(
        `${label} has the field ${key}, which the release guard does not expect. A field that changes what npm packs or ` +
          'loads is refused until the guard checks it.',
      );
    }
  }
}

// The parts of the platform packages that the root must name, in napi.targets order.
function expectedParts() {
  const targets = manifest.napi && manifest.napi.targets;
  if (!Array.isArray(targets) || targets.length === 0) {
    refuse('napi.targets lists no targets, so there are no platform packages to name.');
  }
  const parts = [];
  for (const target of targets) {
    if (!Object.hasOwn(PART_FOR_TARGET, target)) {
      refuse(`napi.targets names ${String(target)}, which the release guard does not know.`);
    }
    const part = PART_FOR_TARGET[target];
    if (parts.includes(part)) refuse(`napi.targets lists ${target} more than once.`);
    parts.push(part);
  }
  return parts;
}

// The os, cpu and libc that a platform manifest declares must be the ones its part needs. A copy of another part's
// manifest would otherwise pass, and npm would then skip the package on the platform it was made for.
function fieldProblem(platform, part) {
  const info = PART_INFO[part];
  const wanted = { os: [info.os], cpu: [info.cpu] };
  if (info.libc) wanted.libc = [info.libc];
  for (const key of ['os', 'cpu', 'libc']) {
    const actual = platform[key];
    const expected = wanted[key];
    const same = expected === undefined ? actual === undefined : JSON.stringify(actual) === JSON.stringify(expected);
    if (!same) {
      const needed = expected === undefined ? `no ${key} field` : `${key} ${JSON.stringify(expected)}`;
      const declared = actual === undefined ? 'nothing' : JSON.stringify(actual);
      return `${platform.name} declares ${key} ${declared}, but ${part} needs ${needed}.`;
    }
  }
  return null;
}

// Refuses a package whose manifest declares a script that npm runs after the guard, or on install.
function checkNoHooks(scripts, label) {
  for (const hook of FORBIDDEN_HOOKS) {
    if (scripts && Object.hasOwn(scripts, hook)) {
      refuse(
        `${label} declares the ${hook} script. npm runs it after the guard, or when the package is installed, so it could ` +
          'change what the guard checked; these steps allow none.',
      );
    }
  }
}

// A file that must be the repository's LICENSE, byte for byte. A zero-byte or different licence is refused, and so is a
// folder where the file should be.
function checkLicense(file) {
  if (!fs.existsSync(file)) refuse(`${file} is missing. Copy the repository LICENSE here.`);
  if (!fs.statSync(file).isFile()) refuse(`${file} is not a file, so it cannot be the repository LICENSE.`);
  let reference;
  try {
    reference = fs.readFileSync(REPO_LICENSE);
  } catch (error) {
    refuse(`the repository LICENSE cannot be read, so ${file} cannot be checked: ${error.message}`);
  }
  if (!fs.readFileSync(file).equals(reference)) refuse(`${file} is not the repository LICENSE, byte for byte.`);
}

// Do not follow links in the files and directories that make up a package. npm omits links from its tarball, and
// following one while checking content can make the checks describe something other than what will be published.
function checkNoLink(entry) {
  const stat = fs.lstatSync(entry);
  if (stat.isSymbolicLink()) refuse(`${entry} is a symbolic link; package files and directories must be real.`);
  if (stat.isDirectory()) {
    for (const name of fs.readdirSync(entry)) checkNoLink(path.join(entry, name));
  }
}

function checkPathNoLink(entry) {
  let current = '.';
  for (const part of entry.split(/[\\/]+/).filter(Boolean)) {
    current = path.join(current, part);
    if (fs.lstatSync(current).isSymbolicLink()) refuse(`${current} is a symbolic link.`);
  }
  checkNoLink(entry);
}

// npm decides the actual tarball contents, including automatically included files and ignore rules. Ask it without
// lifecycle scripts to avoid recursively invoking this guard, then compare every path to the intended package contents.
function checkPackedFiles(folder, expected) {
  const result = spawnSync('npm pack --dry-run --json --ignore-scripts', {
    cwd: folder,
    encoding: 'utf8',
    shell: true,
    timeout: NPM_TIMEOUT_MS,
  });
  if (result.error || result.status !== 0) {
    refuse(`npm pack could not describe ${folder}: ${result.error?.message || (result.stderr || result.stdout).trim()}`);
  }
  const packed = parseJsonOutput(result.stdout);
  if (!Array.isArray(packed) || packed.length !== 1 || !Array.isArray(packed[0].files)) {
    refuse(`npm pack did not list the files in ${folder}.`);
  }
  const actual = packed[0].files.map((file) => file.path).sort();
  const wanted = [...expected].sort();
  if (JSON.stringify(actual) !== JSON.stringify(wanted)) {
    refuse(`${folder} would pack ${JSON.stringify(actual)}, but must pack exactly ${JSON.stringify(wanted)}.`);
  }
}

// The module's header must be the one for this file format and CPU. It reads only the bytes that identify the format and
// the CPU, at the positions the format gives, so a file for another platform, or a file too short to have them, is refused.
function readBytes(fd, position, length) {
  const buffer = Buffer.alloc(length);
  const bytesRead = fs.readSync(fd, buffer, 0, length, position);
  return buffer.subarray(0, bytesRead);
}

function headerMatches(fd, size, info) {
  if (info.format === 'elf') {
    // ELF: the magic, 64-bit, little-endian, and e_machine at offset 18.
    const head = readBytes(fd, 0, 20);
    return (
      head.length === 20 &&
      head.readUInt32BE(0) === 0x7f454c46 &&
      head[4] === 2 &&
      head[5] === 1 &&
      head.readUInt16LE(18) === info.machine
    );
  }
  if (info.format === 'macho') {
    // Mach-O 64-bit, little-endian: the magic, then cputype at offset 4.
    const head = readBytes(fd, 0, 8);
    return head.length === 8 && head.readUInt32LE(0) === 0xfeedfacf && head.readUInt32LE(4) === info.cputype;
  }
  // PE: 'MZ', then the offset of the PE header at 0x3c. At that offset, the 'PE' signature and then the machine.
  const dos = readBytes(fd, 0, 0x40);
  if (dos.length < 0x40 || dos.readUInt16BE(0) !== 0x4d5a) return false;
  const offset = dos.readUInt32LE(0x3c);
  if (offset + 6 > size) return false;
  const pe = readBytes(fd, offset, 6);
  return pe.length === 6 && pe.readUInt32BE(0) === 0x50450000 && pe.readUInt16LE(4) === info.machine;
}

// Checks one platform package's folder: its manifest, its module, its LICENSE, and its two scripts, against the version
// that the root names. The root checks every folder, and a platform's own hooks check its folder, so the two agree on what
// a complete package is.
function checkPlatformFolder(folder, part, platform, expectedVersion) {
  const label = `${ROOT_NAME}-${part}`;
  if (folder !== '.') {
    let current = '.';
    for (const part of folder.split(/[\\/]+/)) {
      current = path.join(current, part);
      if (fs.lstatSync(current).isSymbolicLink()) refuse(`${current} is a symbolic link.`);
    }
  }
  checkKeys(platform, PLATFORM_KEYS, label);
  if (platform.name !== label) refuse(`${folder}/package.json names ${platform.name}, not ${label}.`);
  if (platform.version !== expectedVersion) {
    refuse(`${label} is at ${platform.version}, not ${expectedVersion}. Run the manifest step of RELEASING.md.`);
  }
  const problem = fieldProblem(platform, part);
  if (problem) refuse(problem);
  checkNoHooks(platform.scripts, label);
  if (!platform.scripts || platform.scripts.prepack !== PLATFORM_COMMAND || platform.scripts.prepublishOnly !== PLATFORM_COMMAND) {
    refuse(`${label} must run "${PLATFORM_COMMAND}" when it is packed and when it is published.`);
  }
  const module = `${ROOT_NAME}.${part}.node`;
  if (platform.main !== module) refuse(`${label}: main is ${platform.main}, not ${module}.`);
  if (JSON.stringify(platform.files) !== JSON.stringify([module])) {
    refuse(`${label} lists files ${JSON.stringify(platform.files)}, but a platform package packs only its module.`);
  }
  const modulePath = path.join(folder, module);
  if (!fs.existsSync(modulePath)) {
    refuse(`the native module ${module} is not in this folder. Copy the artifacts in first (RELEASING.md step 3).`);
  }
  for (const file of ['package.json', 'LICENSE', 'README.md', module]) {
    const entry = path.join(folder, file);
    if (!fs.existsSync(entry)) refuse(`${entry} is missing.`);
    checkNoLink(entry);
  }
  const stat = fs.statSync(modulePath);
  if (!stat.isFile() || stat.size === 0) {
    refuse(`${modulePath} is not a file with content, so the package could not load it.`);
  }
  const info = PART_INFO[part];
  const fd = fs.openSync(modulePath, 'r');
  let matches;
  try {
    matches = headerMatches(fd, stat.size, info);
  } finally {
    fs.closeSync(fd);
  }
  if (!matches) {
    refuse(`${modulePath} is not a ${FORMAT_NAME[info.format]} module for ${part}, so the package could not load it.`);
  }
  checkLicense(path.join(folder, 'LICENSE'));
  checkPackedFiles(folder, ['package.json', 'LICENSE', 'README.md', module]);
}

// The root's own manifest: its fields, its name, its platform declarations, its version, and the platform packages it names.
function checkRootManifest() {
  if (manifest.name !== ROOT_NAME) {
    refuse(`the package is named ${manifest.name}, but the root is ${ROOT_NAME}.`);
  }
  for (const key of ['os', 'cpu', 'libc']) {
    if (manifest[key] !== undefined) {
      refuse(`the root declares ${key}, which would stop npm installing it on other platforms.`);
    }
  }
  checkKeys(manifest, ROOT_KEYS, 'the root');
  if (!STABLE_VERSION.test(manifest.version)) {
    refuse(
      `the version ${manifest.version} is not a stable version such as 0.2.0. A prerelease such as 0.2.0-rc.1 needs ` +
        '--tag on publish, which these steps do not pass.',
    );
  }
  const parts = expectedParts();
  const expectedNames = parts.map((part) => `${ROOT_NAME}-${part}`).sort();
  const dependencies = manifest.optionalDependencies || {};
  const namedNames = Object.keys(dependencies).sort();
  if (JSON.stringify(namedNames) !== JSON.stringify(expectedNames)) {
    refuse(
      `optionalDependencies names ${namedNames.join(', ') || 'nothing'}, but napi.targets needs exactly ` +
        `${expectedNames.join(', ')}. Run the manifest step of RELEASING.md first.`,
    );
  }
  for (const name of expectedNames) {
    if (dependencies[name] !== manifest.version) {
      refuse(`optionalDependencies pins ${name} to ${dependencies[name]}, not to ${manifest.version}.`);
    }
  }
  return parts;
}

// The root must carry the two scripts that run this guard, and no script that npm runs after it.
function checkRootScripts() {
  const scripts = manifest.scripts || {};
  if (scripts.prepack !== ROOT_PREPACK) {
    refuse(`scripts.prepack must be "${ROOT_PREPACK}", so that the root is checked when it is packed.`);
  }
  if (scripts.prepublishOnly !== ROOT_PUBLISH) {
    refuse(`scripts.prepublishOnly must be "${ROOT_PUBLISH}", so that the root is checked before it is published.`);
  }
  checkNoHooks(scripts, 'the root');
}

// An entry point, as npm reads it: a relative path, where "./index.js" and "index.js" name the same file. It must name the
// expected file, and that file must be a plain file with content.
function checkEntry(value, expected, description) {
  if (typeof value !== 'string' || path.posix.normalize(value) !== expected) {
    refuse(`${description} ${JSON.stringify(value)}, but it must be ${expected}.`);
  }
  if (!fs.existsSync(expected)) refuse(`${description} ${expected}, but that file is not in the package folder.`);
  const stat = fs.statSync(expected);
  if (!stat.isFile()) refuse(`${description} ${expected}, but that is not a file.`);
  if (stat.size === 0) refuse(`${description} ${expected}, but that file is empty.`);
}

// The root's files: each is a plain name, exists, and holds no module or package. The entry points are the ones that the
// root names, and types must be listed, because npm packs types only when files lists it.
function checkRootFiles() {
  const files = Array.isArray(manifest.files) ? manifest.files : [];
  for (const entry of files) {
    const name = typeof entry === 'string' ? entry.replace(/\/$/, '') : '';
    if (!name || !name.split('/').every((part) => PLAIN_NAME.test(part))) {
      refuse(`files lists ${String(entry)}, which is not a plain relative path. Name files and folders exactly.`);
    }
    if (!fs.existsSync(name)) refuse(`files lists ${entry}, but that file is not in the package folder.`);
    checkPathNoLink(name);
  }
  const isListed = (file) =>
    files.some((entry) => file === entry || file.startsWith(entry.endsWith('/') ? entry : `${entry}/`));
  checkEntry(manifest.main, ROOT_MAIN, 'main is');
  if (typeof manifest.types !== 'string') refuse('types is not set, so the root would ship without type declarations.');
  checkEntry(manifest.types, ROOT_TYPES, 'types is');
  if (!isListed(ROOT_TYPES)) refuse(`types is ${ROOT_TYPES}, but files does not list it, so npm would not pack it.`);
  const bin = manifest.bin && typeof manifest.bin === 'object' ? manifest.bin : {};
  if (typeof bin.lattice !== 'string') refuse('bin does not name the lattice command, which the root must provide.');
  if (Object.keys(bin).join(',') !== 'lattice') refuse('bin names more than the lattice command, which the root does not carry.');
  checkEntry(bin.lattice, ROOT_BIN, 'bin names');
  for (const file of ['package.json', 'LICENSE', 'README.md', ROOT_MAIN, ROOT_TYPES, 'bin']) {
    if (!fs.existsSync(file)) refuse(`${file} is missing.`);
    checkNoLink(file);
  }
  checkPackedFiles('.', ['package.json', 'LICENSE', 'README.md', ROOT_MAIN, ROOT_TYPES, ROOT_BIN]);
}

// Every platform folder must be complete, and the root must be packable: the checks that both the root's prepack and its
// prepublishOnly make before anything else.
function checkRootPackage() {
  checkRootScripts();
  const parts = checkRootManifest();
  for (const part of parts) {
    const folder = path.join('npm', part);
    const manifestPath = path.join(folder, 'package.json');
    if (!fs.existsSync(manifestPath)) refuse(`${manifestPath} is missing.`);
    checkPlatformFolder(folder, part, readJson(manifestPath), manifest.version);
  }
  checkRootFiles();
  checkLicense('LICENSE');
  return parts;
}

function parseJsonOutput(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

// The integrity that the registry records for a version, or null when the version is not on the registry. npm answers
// E404 for a version that does not exist, on stdout as JSON and on stderr as text, depending on the npm version. Any other
// failure stops the guard, so that a login or network problem is not read as a missing package.
function registryIntegrity(name, version) {
  // The name comes from the fixed table and the version has passed STABLE_VERSION. The shell is needed to run npm on
  // Windows, where npm is a command script, so these two values are the only text that reaches the command line.
  const result = spawnSync(`npm view ${name}@${version} dist.integrity --json --prefer-online`, {
    encoding: 'utf8',
    shell: true,
    timeout: NPM_TIMEOUT_MS,
  });
  if (result.error) refuse(`npm view for ${name}@${version} did not finish: ${result.error.message}`);
  if (result.status === 0) {
    const integrity = parseJsonOutput(result.stdout);
    if (typeof integrity !== 'string') refuse(`the registry gave no integrity for ${name}@${version}.`);
    return integrity;
  }
  const error = parseJsonOutput(result.stdout);
  const notFound = (error && error.error && error.error.code === 'E404') || /\bE404\b/.test(result.stderr || '');
  if (notFound) return null;
  const reason = (result.stderr || result.stdout || 'no output').trim().split('\n').slice(0, 2).join(' ');
  refuse(`npm view could not check ${name}@${version} on the registry: ${reason}`);
}

// The integrity that npm gives the tarball of a folder's package. A dry run builds the tarball that npm publish uploads,
// and its integrity does not depend on the times of the files, so the two can be compared. It depends on the npm, Node,
// and zlib versions that build it, so the same toolchain must publish and check.
function localIntegrity(folder) {
  const result = spawnSync('npm pack --dry-run --json', {
    cwd: folder,
    encoding: 'utf8',
    shell: true,
    timeout: NPM_TIMEOUT_MS,
  });
  if (result.error) refuse(`npm pack for ${folder} did not finish: ${result.error.message}`);
  if (result.status !== 0) {
    refuse(`npm pack refused ${folder}: ${(result.stderr || result.stdout).trim().split('\n').slice(0, 3).join(' ')}`);
  }
  // Lifecycle output, such as a prepack banner, can come before the JSON, so the array starts at its own line.
  const start = result.stdout.search(/^\[/m);
  const described = start < 0 ? undefined : parseJsonOutput(result.stdout.slice(start));
  if (!Array.isArray(described) || typeof described[0]?.integrity !== 'string') {
    refuse(`npm pack did not describe ${folder}.`);
  }
  return described[0].integrity;
}

function checkPlatformPackage() {
  const name = String(manifest.name);
  const prefix = `${ROOT_NAME}-`;
  if (!name.startsWith(prefix)) refuse(`${name} is not a platform package of ${ROOT_NAME}.`);
  const part = name.slice(prefix.length);
  if (!Object.hasOwn(PART_INFO, part)) refuse(`${name} is not one of the platform packages.`);
  // The version to match is the root's, not this package's own, so a platform package cannot pass by agreeing with itself.
  const rootVersion = readJson(ROOT_MANIFEST).version;
  checkPlatformFolder('.', part, manifest, rootVersion);
}

if (mode === 'root') {
  checkRootPackage();
} else if (mode === 'root-publish') {
  const parts = checkRootPackage();
  for (const part of parts) {
    const name = `${ROOT_NAME}-${part}`;
    const integrity = registryIntegrity(name, manifest.version);
    if (integrity === null) {
      refuse(
        `${name}@${manifest.version} is not on the registry yet, so the root package would install without it. ` +
          'Publish the platform packages first (RELEASING.md step 6).',
      );
    }
    if (integrity !== localIntegrity(path.join('npm', part))) {
      refuse(
        `${name}@${manifest.version} on the registry is not the package in npm/${part}. npm does not replace a ` +
          'published version, so bump the version and start again (RELEASING.md step 6).',
      );
    }
  }
} else if (mode === 'platform') {
  checkPlatformPackage();
} else {
  refuse(`unknown mode '${mode}': use root, root-publish, or platform`);
}
