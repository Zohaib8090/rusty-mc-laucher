# Third-party licenses

This file keeps the notices that the licenses of included third-party code require. Add an entry whenever code
is copied or adapted from another project. Do not add code that is not under a GPL-3.0-compatible license.

## Horizon and Starling (MIT snapshots)
Parts of the engine come from Horizon and from Starling (which is built on Horizon), taken only from the last
commits released under the MIT license: Horizon `59dff1a36b`, Starling `97dd365553`.

Adopted crates currently in `engine/` (`943` `.rs` files, `337,600` lines):
- `engine/horizon-core` (`96` files, `31,147` lines)
- `engine/horizon-assets` (`37` files, `12,712` lines)
- `engine/horizon-protocol` (`128` files, `60,175` lines)
- `engine/horizon-world` (`633` files, `218,624` lines, transitive dependency of `horizon-protocol`)
- `engine/horizon-mod-runtime` (`18` files, `6,223` lines, transitive dependency of `horizon-protocol`)
- `engine/horizon-threads` (`29` files, `8,434` lines, transitive dependency of `horizon-world`)
- `engine/horizon-prepare` (`8,405` lines in `src/`, from Starling `97dd365553`; builds the prepared game resources from the player's own Minecraft jar. One test that read the non-adopted `horizon-client` source was removed.)
- `engine/horizon-guest-stack` (`2` files, `285` lines, transitive dependency of `horizon-threads`)

    MIT License

    Copyright (c) 2026 Ludovic Marie and the Horizon contributors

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

Files adapted from other projects keep the notes in their headers (for example the account code adapted from
`Vasysik/horizon-android`).

## Other dependencies
Fill in from the snapshot's `THIRD_PARTY_NOTICES.md` and from `cargo about` / `cargo deny` output for the crates we use.

| Component | License | Source |
|---|---|---|
| Slint (UI) | GPL-3.0 option (check which option is used) | https://slint.dev |
| Fonts (Schibsted Grotesk, Commissioner, Spline Sans Mono) | check each (usually OFL-1.1) | Google Fonts |
| Minecraft | Not included. Minecraft belongs to Mojang and Microsoft (EULA). | |
