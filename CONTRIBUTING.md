# Contributing to Rusty-Launcher

Thanks for helping. Contributions are welcome: bug reports, fixes, features, translations, docs, design.

## License of your contribution
Your contribution is licensed under the project license, **GPL-3.0-or-later with the Additional Terms in `LICENSE`**.
You keep your own copyright. There is no CLA.

## Sign your commits (DCO)
Every commit needs a sign-off line, which says you have the right to submit it under this license:

    git commit -s -m "Fix instance list scrolling"

This adds `Signed-off-by: Your Name <you@example.com>`. By signing off you agree to the Developer Certificate of
Origin 1.1 (https://developercertificate.org). Pull requests with unsigned commits cannot be merged.

## What you must not submit
- Code copied from **Horizon** after commit `59dff1a36b` (LGPL-3.0) or from **Starling** after commit `97dd365553`
  (PolyForm Shield). Older MIT code is fine if you keep its notice and list it in `THIRD_PARTY_LICENSES.md`.
- Code from other projects with licenses that are not compatible with GPL-3.0, or whose license you have not checked.
- Decompiled or deobfuscated Minecraft code, Mojang assets, or game files.
- Passwords, tokens, API keys or client secrets.
- Code that adds microtransactions, ads or telemetry that is on by default.

## Pull requests
- Keep each pull request to one change, and make sure it builds for the platforms it touches.
- Match the existing style (`cargo fmt`, `cargo clippy`).
- The launcher UI must stay light on resources. Mention any change that adds a background thread or constant redraws.
- Explain what you changed and why, and add tests where reasonable.

## Credit
Contributors are listed in the project's contributors page and in the About screen's credits.
