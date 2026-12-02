# Releasing the Node package

**Status:** not released, and nothing has been published. An earlier rehearsal used header-valid stand-in modules for four platforms, so it proved the order of the steps, not the modules. Only the Windows module was real, and nothing has yet been released with real modules for all five targets.

## What is released

Five platform packages, one per target in `napi.targets`. Each holds one native module. The part in the table's second column is what names the module file, `lattice-ontology.<part>.node`. It is not the Rust target triple.

| Target | Part | Folder and package | Native module |
|---|---|---|---|
| `x86_64-pc-windows-msvc` | `win32-x64-msvc` | `npm/win32-x64-msvc`, `lattice-ontology-win32-x64-msvc` | `lattice-ontology.win32-x64-msvc.node` |
| `x86_64-apple-darwin` | `darwin-x64` | `npm/darwin-x64`, `lattice-ontology-darwin-x64` | `lattice-ontology.darwin-x64.node` |
| `aarch64-apple-darwin` | `darwin-arm64` | `npm/darwin-arm64`, `lattice-ontology-darwin-arm64` | `lattice-ontology.darwin-arm64.node` |
| `x86_64-unknown-linux-gnu` | `linux-x64-gnu` | `npm/linux-x64-gnu`, `lattice-ontology-linux-x64-gnu` | `lattice-ontology.linux-x64-gnu.node` |
| `aarch64-unknown-linux-gnu` | `linux-arm64-gnu` | `npm/linux-arm64-gnu`, `lattice-ontology-linux-arm64-gnu` | `lattice-ontology.linux-arm64-gnu.node` |

The root package, `lattice-ontology`, holds the JavaScript and the `lattice` command, and no native module. Its `optionalDependencies` name the five platform packages, so npm installs only the one that matches the machine. The release writes them (step 5). The root folder and each platform folder carry a copy of the repository's `LICENSE`, byte for byte, because npm packs a licence only from the package's own folder.

Not covered: musl Linux (Alpine), 32-bit Windows, Windows ARM64, the Windows gnu toolchain, FreeBSD, and Android. The loader has branches for some of them, but no package is built for them. On those hosts `require('lattice-ontology')` throws `Cannot find native binding`.

## Guards

One script, `scripts/release-guard.js`, runs in three modes under npm's lifecycle hooks. The root's `prepack` and `prepublishOnly`, and each platform's `prepack` and `prepublishOnly`, must be the scripts that run it. The guard refuses to run if the root or a platform folder lacks them.

- **The root's `prepack`** (`root`) runs when the root is packed or published. It checks that:
  - the root is named `lattice-ontology`, declares no `os`, `cpu`, or `libc`, and has a stable version. A prerelease such as `0.2.0-rc.1` is refused, because npm publishes a prerelease only with `--tag`, which these steps do not pass;
  - its `optionalDependencies` name exactly the platform packages in `napi.targets`, each pinned to the root's version;
  - each platform folder is complete: a manifest for its package at that version, declaring the `os`, `cpu`, and `libc` its part needs (`libc` only for the two Linux parts), the platform's `prepack` script, its module, and a `LICENSE` that is the repository's;
  - the root's `main`, `types`, and `bin.lattice` files exist, and the root and each platform package would pack exactly their expected files.
- **The root's `prepublishOnly`** (`root-publish`) runs first when the root is published. It makes the same checks. Each platform package must already be on the registry at this version, with the same `dist.integrity` that `npm pack` gives its folder. A platform package that differs from its folder is refused, because npm does not replace a published version. The guard asks the registry with `npm view`, so it needs network access.
- **A platform's `prepack`** (`platform`) runs when that folder is packed or published. It checks the same things for its own folder.

Beyond those checks, the guard refuses any field in a manifest that it does not expect. The root's fields are the ones this repository writes, and each platform's are the ones that napi writes. So `exports`, `imports`, `dependencies`, `peerDependencies`, and the bundle fields are refused. The entry points `main`, `types`, and `bin.lattice` must name the expected files, written as `index.js` or as `./index.js`, and each must be a non-empty plain file. Entries in `files` must be plain relative paths without patterns or traversal. Listed paths and the required package files may not contain symbolic links. The guard asks `npm pack --dry-run --json --ignore-scripts` for the file list, then requires the root to pack only its manifest, licence, README, JavaScript, types and command; each platform must pack only its manifest, licence, README and native module. Disabling scripts on this internal dry run prevents the guard calling itself; it does not disable the normal release hooks.

What the guards cannot check:

- They read what is written in the packages. They cannot tell a module built from the release commit from another module that has the right header. A stand-in with a valid header passes, as it did in the rehearsal. Step 2 therefore needs real builds, and the owner checks where each module came from.
- They do not check that a module loads. They read only its header.
- The integrity match shows that the registry holds what the folder holds. It does not show that the folder holds the right thing.
- The integrity depends on the npm, Node, and zlib versions that build the tarball, so publish and check with the same toolchain.
- `npm publish <file>.tgz` runs neither `prepack` nor `prepublishOnly`, and `npm publish --ignore-scripts` skips every guard. Publish from the folders, and do not use that flag for this package.

`napi create-npm-dirs` writes each platform package's manifest fields, including `libc` for the gnu and musl targets. It does not write the scripts or the `LICENSE` copy, and it does not touch the root's scripts. If the folders are regenerated, add back each platform's `prepack` script and its `LICENSE` copy, and the root's `prepack` and `prepublishOnly` scripts. The guards refuse a folder or a root that lacks any of them.

## Steps

Do these in a clean clone of the commit being released, and only after the owner has approved the release.

1. **Install.** Run `npm ci`. It checks that the lock file matches the committed manifest, and it installs the pinned `napi` CLI that the later steps use.
2. **Build the modules, one per target.** On a runner for each target, run `npm run build`. It writes `lattice-ontology.<part>.node` in `bindings/node`. It also rewrites the tracked `index.js` and `index.d.ts`, and step 8 puts them back. Each module must come from a real build of the commit being released; the guards cannot check that. CI does not do this yet: `.github/workflows/ci.yml` builds the host target only and uploads nothing. Collect the five files in `artifacts/`, one subfolder per target if you like.
3. **Copy the modules into the platform folders.** Run `npx napi artifacts --output-dir artifacts --npm-dir npm`. It refuses a file for a target that `napi.targets` does not list. If a target has no file, it first removes that target's module from the root and from its folder, and then it stops with an error. Run it only once all five files are present. The `LICENSE` copies are committed with the folders; if the folders are regenerated, copy the repository `LICENSE` into each one.
4. **Rehearse.** Run `npx napi pre-publish -t npm --dry-run --no-gh-release --skip-optional-publish`. It changes nothing.
5. **Write the manifests.** Run `npx napi pre-publish -t npm --no-gh-release --skip-optional-publish`. It adds the five `optionalDependencies` to the root `package.json`, and it sets each platform `package.json`'s version to the root's version. It publishes nothing. In the rehearsal, the root `package.json` was the only file that changed, because the platform versions already matched. It can also write files under `npm/`, which step 8 deals with.
6. **Publish the platform packages.** First run `node scripts/release-guard.js root` in `bindings/node`. It checks every platform folder, so a folder that changed after step 3 is refused here, before anything is uploaded. Then, one folder at a time, from the folder: `cd npm/<part>`, then `npm publish`. The folder's `prepack` and `prepublishOnly` guards check it again, and refuse it if it is not complete. npm refuses a version that is already on the registry, so publish only the platform packages that are missing. A platform package that is on the registry but wrong cannot be replaced, and the root refuses at step 7. In that case, bump the version in `bindings/node/package.json` and start again from step 1 in a new clone.
7. **Publish the root package.** In `bindings/node`, run `npm publish`. Its `prepublishOnly` refuses until all five platform packages are on the registry at this version, each with the same content as its folder. That confirms the registry holds the folders' packages. It does not confirm where the modules came from (see Guards). Run this step only after step 6, so the root can load.
8. **Restore the tracked files.** In `bindings/node`, run `git checkout -- package.json npm index.js index.d.ts`. Step 5 changed the root manifest and may have changed the platform manifests, and step 2 may have rewritten `index.js` and `index.d.ts`. None of these changes should be committed. Then run `git status --short`. An untracked file under `npm/` was written by step 5: list it with `git clean -n npm`, and once you have checked it, remove it with `git clean -f npm`. Ignored build output, such as the `.node` modules, is not removed. `npm ci` fails against the rewritten root manifest until the lock file is regenerated, which this release does not do. In the rehearsal it failed with `EUSAGE` and `Missing: lattice-ontology-darwin-arm64@ from lock file`.

The steps do not create a GitHub release. Create one by hand if you want one.

## Why these flags

Read in `@napi-rs/cli` 3.11.1, `napi pre-publish` does more than its name says:

- Without `--no-gh-release`, and when `GITHUB_REPOSITORY` is set, it creates a GitHub release and uploads the modules to it. A failed release creation is logged, and publishing carries on.
- With a GitHub release requested, the default tag style, `lerna`, reads the commit's body lines. A line of the form `- name@version` names a package. If no line names this package, the command throws, after it has written the manifest. The subject line is not read.
- Without `--skip-optional-publish`, it runs `npm publish` for each platform package. A version that is already published is skipped.
- It never publishes the root package.
- Without `--no-gh-release`, even a dry run reads the git history, so it fails outside a git checkout.

## Checks that do not publish

- `npm test` in this folder runs the binding tests and the release guard scenarios; those scenarios use temporary packages and stand-in module headers.
- `node scripts/release-guard.js root` refuses until step 5 has run and the modules from step 3 are in place. `npm pack --dry-run` in this folder refuses for the same reasons.
- `node ../../scripts/release-guard.js platform`, run in a platform folder, refuses until that folder is complete.
- `node scripts/release-guard.js root-publish` reads the registry and packs each platform folder, but it publishes nothing. It needs step 6 to have run, and network access.
