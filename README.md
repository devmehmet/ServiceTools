# ServiceTools

**A fast, Git-friendly desktop client for calling and testing SOAP/WSDL services.**

ServiceTools is a lightweight alternative for everyday SOAP work: load a WSDL,
send requests, switch environments, extract values from responses and run test
suites, all from a native desktop app. Every project is a plain folder of
YAML and XML files, so it lives happily in Git and diffs cleanly in code review.

Built with Rust and [Tauri 2](https://tauri.app) and a React/TypeScript UI.
Available in English and Turkish.

[![CI](https://github.com/devmehmet/ServiceTools/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/devmehmet/ServiceTools/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/devmehmet/ServiceTools)](https://github.com/devmehmet/ServiceTools/releases/latest)
[![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)](#download)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

![ServiceTools: a request in the PROD environment, its response and the values taken from it](docs/images/main.png)

---

## Features

- **WSDL import:** loads WSDL 1.1 from a URL or file, resolves every `import`/`include`
  and stores the schemas in the project so it works offline. SOAP 1.1 and 1.2.
- **Sample requests:** generates a request body for every operation, with
  optional elements and choice/optional comments if you want them.
- **Environments and variables:** per-environment endpoints and `${variables}`,
  plus machine-local secret values that never end up in Git.
- **Per-environment bodies:** a request can have a different body for one
  environment (for example PROD) and the default body for all others.
- **Authentication:** Basic, Bearer and WS-Security (UsernameToken
  PasswordText/PasswordDigest, Timestamp), per service or per request, with
  reusable auth profiles.
- **Extract values from responses:** element path, XPath 1.0, regex, header or
  HTTP status, saved to session variables. Useful for login tokens.
- **Test suites:** test cases call stored requests and check responses with nested
  AND/OR conditions (status, element value, SOAP Fault, response time, body
  text, header). Conditions can also be written as
  [Hurl](https://hurl.dev)-style text.
- **Traffic log:** every HTTP exchange with headers and bodies, filterable by
  environment and failures, with optional masked log files.
- **Copy as curl / PowerShell**, request/response **screenshot as PNG**,
  response **cookies** view, XML formatting.
- **Definition refresh:** re-import a changed WSDL and get a per-operation report
  of added and removed elements, without touching your saved requests.
- **SoapUI interoperability:** imports SoapUI projects and exports to a SoapUI
  project (requests per environment, optional test suites as TestSuites with
  assertions).
- **IDE-like UI:** compact layout, tabs that can be pinned and reordered,
  back/forward navigation, favorites, light and dark themes, keyboard shortcuts.

![A test suite: every case passed, with its conditions and the values they got](docs/images/tests.png)

## Download

Installers are published on the
[Releases](https://github.com/devmehmet/ServiceTools/releases) page:

| OS | Files |
| --- | --- |
| Windows 10/11 | `*_x64-setup.exe` (recommended), `*.msi` |
| macOS (Intel and Apple Silicon) | `*_universal.dmg` |
| Linux (glibc 2.35+, e.g. Ubuntu 22.04+) | `.deb`, `.rpm`, `.AppImage` |

The builds are not code-signed yet, so the first launch shows a warning:

- **Windows:** in the SmartScreen dialog click **More info → Run anyway**.
- **macOS:** right-click the app in Applications and choose **Open**, then
  confirm. If macOS says the app is damaged, run
  `xattr -dr com.apple.quarantine /Applications/ServiceTools.app`.

Every release includes a `SHA256SUMS` file to verify the downloads.

## Quick start

1. **New project** → pick a folder.
2. **+ Add WSDL** → paste a WSDL URL or choose a file.
3. Open **Request 1** under an operation, fill in the `?` placeholders and
   press **Send** (`Ctrl+Enter`).
4. **Save** (`Ctrl+S`), then commit the project folder to Git.

The in-app guide (`F1`) covers every feature in detail.

### Try the demo project

[`examples/demo-project`](examples/demo-project) is a ready-made project for two
public SOAP services: country information and a calculator. Download or clone
the repository, choose **Open project** and select that folder. It shows:

- two environments, **TEST** and **PROD**, with different `${countryCode}` values
- values taken from one response and used in the next request
  (`Country details` → `Currency of the country`, `Add a and b` → `Double the sum`)
- a request with a different body for PROD (`Capital city`)
- a **Smoke tests** suite with AND/OR conditions, an expected SOAP Fault and a
  case that always runs in PROD

The services belong to third parties and may sometimes be slow or unavailable.

## Project format

A project is an ordinary folder. Everything except local secrets and UI state
is meant to be committed:

```
my-project/
├── project.yaml                     # settings, environments, variables, auth profiles
├── project.local.yaml               # machine-local secrets (git-ignored)
├── wsdl/                            # stored copies of WSDLs and schemas
├── services/<service>/service.yaml  # service settings
├── services/<service>/<operation>/<request>.xml
├── tests/<suite>.yaml               # test suites
└── .servicetools/                   # open tabs and other UI state (git-ignored)
```

A whole project can also be exported to a single `.stproj.yaml` file (without
secrets) and imported again elsewhere.

## Building from source

**Prerequisites:** [Rust](https://rustup.rs) (the version in `rust-toolchain.toml`
is installed automatically), [Node.js](https://nodejs.org) 20+ (`.nvmrc`), and
the [Tauri 2 system dependencies](https://tauri.app/start/prerequisites/) for
your OS.

```sh
git clone https://github.com/devmehmet/ServiceTools.git
cd ServiceTools
npm install          # also installs the UI dependencies in ui/
npm run dev          # run the app with hot reload
npm run check        # all checks CI runs: build, tests, rustfmt, clippy
npm run build        # build installers into target/release/bundle/
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development workflow, commit
conventions and how releases are made.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/soap-core` | WSDL/XSD loading, sample generation, SOAP envelopes, WS-Security, XML pretty-printing |
| `crates/project-store` | Project format, environments and variables, test-suite evaluation, extraction, SoapUI import/export |
| `src-tauri` | Desktop app backend: commands, HTTP client, test runner, traffic log |
| `ui` | React + TypeScript user interface |
| `scripts` | Optional local Linux build in Docker |

## Contributing

Issues and pull requests are welcome. For larger changes, please open an issue
first to discuss what you would like to change. See
[CONTRIBUTING.md](CONTRIBUTING.md) for setup, checks and commit conventions.

## License

[MIT](LICENSE) © 2026 Mehmet AYDIN

Third-party components and their licenses are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

SoapUI is a trademark of SmartBear Software, and IntelliJ IDEA is a trademark of
JetBrains s.r.o. ServiceTools is an independent project and is not affiliated
with either company.
