# Third-party notices

ServiceTools is licensed under the MIT License (see `LICENSE`). It includes
or is built from the third-party components below, each under its own
license.

## Trademarks

SoapUI and ReadyAPI are trademarks of SmartBear Software. IntelliJ IDEA and
JetBrains are trademarks of JetBrains s.r.o. They are mentioned only to
describe file-format compatibility and design inspiration. This project is
not affiliated with, endorsed by, or sponsored by SmartBear Software or
JetBrains s.r.o.

## Bundled assets

| Component | License | Source |
| --- | --- | --- |
| JetBrains Mono (font, via `@fontsource-variable/jetbrains-mono`) | SIL Open Font License 1.1 | https://github.com/JetBrains/JetBrainsMono |
| Inter (font, via `@fontsource-variable/inter`) | SIL Open Font License 1.1 | https://github.com/rsms/inter |
| Lucide gear icon (`ui/src/components/icons.tsx`) | ISC | https://lucide.dev |
| Lucide help-circle icon, derived from Feather (`ui/src/components/icons.tsx`) | MIT | https://github.com/feathericons/feather |

### Lucide — ISC License (gear icon)

```
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

### Feather (via Lucide) — MIT License (help-circle icon)

```
The MIT License (MIT)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The full text of the SIL Open Font License 1.1 ships inside each font
package (`node_modules/@fontsource-variable/*/LICENSE`) and is available at
https://openfontlicense.org.

## Libraries

Rust crates (see `Cargo.lock`) and npm packages (see `ui/package-lock.json`)
are used under their respective licenses, which are all permissive:
MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, BSL-1.0,
Unicode-3.0, CDLA-Permissive-2.0, Unlicense, CC0-1.0, OFL-1.1, and
MPL-2.0 (`cssparser`, `selectors`, `dtoa-short`, `option-ext`, used
unmodified). Where a crate offers a choice, it is used under MIT or
Apache-2.0.

To regenerate the list:

```sh
cargo metadata --format-version 1 | jq -r '.packages[] | "\(.name) \(.version) \(.license)"'
npx license-checker --production --summary   # in ui/
```
