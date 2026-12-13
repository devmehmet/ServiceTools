# Contributing to ServiceTools

Thanks for your interest in improving ServiceTools! Bug reports, feature ideas
and pull requests are all welcome.

## Reporting bugs and requesting features

Open an [issue](https://github.com/devmehmet/ServiceTools/issues). For bugs,
include your OS, the ServiceTools version (Help → About) and, if possible, a
WSDL or request that reproduces the problem. Remove passwords, tokens and
internal host names before posting.

Security problems should not be reported in public issues; see
[SECURITY.md](SECURITY.md).

## Development setup

**Prerequisites**

- [Rust](https://rustup.rs) via rustup. The exact version is pinned in
  `rust-toolchain.toml` and installed automatically on first use.
- [Node.js](https://nodejs.org) as given in `.nvmrc` (Node.js 20 or newer
  works). With nvm or fnm: `nvm use` / `fnm use`.
- The [Tauri 2 system dependencies](https://tauri.app/start/prerequisites/)
  for your OS (WebView2 on Windows, WebKitGTK on Linux, Xcode Command Line
  Tools on macOS).

**Run the app**

```sh
npm install      # also installs the UI dependencies in ui/
npm run dev      # starts the app with hot reload
```

## Checks

Run the same checks as CI before opening a pull request:

```sh
npm run check        # UI build + tests, rustfmt, clippy (warnings are errors), cargo test
npm run check:deps   # cargo-deny (licenses, advisories) and npm audit
npm run fmt          # format the Rust code
```

`check:deps` needs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny):
`cargo install cargo-deny --locked`.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/soap-core` | WSDL/XSD loading, sample generation, SOAP envelopes, WS-Security, XML pretty-printing |
| `crates/project-store` | Project format, environments and variables, test-suite evaluation, extraction, SoapUI import/export |
| `src-tauri` | Desktop app backend: Tauri commands, HTTP client, test runner, traffic log |
| `ui` | React + TypeScript user interface; texts in `ui/src/locales/{en,tr}.json`, in-app guide in `ui/src/guide/` |
| `scripts` | Optional local Linux build in Docker |

When you add a user-visible text, add it to both `en.json` and `tr.json`. When
a feature changes, update the in-app guide (`ui/src/guide/en.md` and `tr.md`).

## Commit messages

This project uses [Conventional Commits](https://www.conventionalcommits.org).
Versions and the changelog are generated from them, so the type matters:

| Type | Use for | Release |
| --- | --- | --- |
| `feat:` | a new feature | minor (1.**1**.0) |
| `fix:` | a bug fix | patch (1.0.**1**) |
| `feat!:` / `BREAKING CHANGE:` in the body | an incompatible change | major (**2**.0.0) |
| `docs:` `style:` `refactor:` `perf:` `test:` `build:` `ci:` `chore:` | everything else | none |

Examples:

```
feat: show response cookies in their own tab
fix(soapui): keep request endpoints on import
docs: explain per-environment bodies
```

Pull requests are squash-merged, so the pull request title becomes the commit
message and must follow the same format.

## Pull requests

1. Fork the repository and create a branch from `main`.
2. Keep each pull request focused on one change; add or update tests.
3. Make sure `npm run check` passes.
4. Open the pull request with a Conventional Commits title.

## Releases (maintainers)

Releases are automated with
[release-please](https://github.com/googleapis/release-please) and
[tauri-action](https://github.com/tauri-apps/tauri-action):

1. Every push to `main` updates an open **release pull request** that bumps the
   version in `Cargo.toml`, `src-tauri/tauri.conf.json` and `ui/package.json`
   and adds the new entries to `CHANGELOG.md`.
2. Merging that pull request creates the `vX.Y.Z` tag and a draft GitHub
   Release.
3. The release workflow builds the installers for Windows, Linux and macOS,
   uploads them with SHA-256 checksums, and publishes the release.

Never bump versions or create tags by hand.

### Local Linux packages

Official packages come from CI. To build Linux packages locally from any OS
with Docker:

```sh
bash scripts/build-linux-docker.sh [git-ref]   # output: target/release/bundle/linux/
```

On Ubuntu 22.04+ you can also run `bash scripts/build-linux.sh` directly.

## License

By contributing, you agree that your contributions are licensed under the
[MIT License](LICENSE).
