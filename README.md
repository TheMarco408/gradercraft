# GraderCraft

[![CI](https://github.com/TheMarco408/gradercraft/actions/workflows/ci.yml/badge.svg)](https://github.com/TheMarco408/gradercraft/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/TheMarco408/gradercraft)](https://github.com/TheMarco408/gradercraft/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/TheMarco408/gradercraft/total)](https://github.com/TheMarco408/gradercraft/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Grade paper assignments faster, right on your own computer.

It prints an assignment from its answer key, splits the scanned class into
papers, finds each answer, and gives you a fast page to grade on. Grades go out
as feedback PDFs, a spreadsheet or to Canvas. Everything stays on your computer
unless you choose an AI service or Canvas.

## Download

[![Download for Mac](https://img.shields.io/badge/Download-Mac-black?style=for-the-badge&logo=apple)](https://github.com/TheMarco408/gradercraft/releases/latest/download/GraderCraft-Mac.dmg)
[![Download for Windows](https://img.shields.io/badge/Download-Windows-0078D4?style=for-the-badge)](https://github.com/TheMarco408/gradercraft/releases/latest/download/GraderCraft-Windows-Setup.exe)

- **Mac** (macOS 11 or newer, Apple Silicon or Intel): open the file and drag
  GraderCraft to Applications.
- **Windows** (10 or 11, 64-bit): open the file and follow the steps. No administrator
  password is needed.

GraderCraft is early and its installers are not signed yet, so your computer
warns you the first time:

- **Mac:** close the warning, open **System Settings → Privacy & Security**,
  and click **Open Anyway**.
- **Windows:** click **More info**, then **Run anyway**.

No button working? There may be no release yet: see
[all releases](https://github.com/TheMarco408/gradercraft/releases).

To check that a download was built by GitHub from this source and not changed
since, install the [GitHub command line](https://cli.github.com) and run:

```sh
gh attestation verify GraderCraft-Mac.dmg --repo TheMarco408/gradercraft
```

This works for every release after 0.1.0.

### Updating

On the **This computer** page, press **Check for updates**, then **Update and
restart**. GraderCraft downloads the new version, checks that it was signed by
this project, installs it and opens again. Your courses and grades are kept.

If you have version 0.3.0 or earlier, update by hand once: download the file
above and install it as you did the first time.

## Build it yourself

You need Rust (1.94 or newer) and Node.js. Build the web app first: it is not
part of the source download, and Rust puts it inside the executable.

```sh
npm --prefix web ci && npm --prefix web run build   # once, then when the web app changes
cargo run -p gradercraft-cli -- serve                # http://127.0.0.1:8100
```

The server keeps its course list in `~/.gradercraft` (set
`GRADERCRAFT_SERVER_HOME` to use another folder). New courses go in
`~/GraderCraft`, or in `courses` inside that other folder. It listens on this
computer only.

On a Mac, this builds the desktop app and puts it in Applications. Run it again
after the code changes; quit GraderCraft first.

```sh
sh apps/desktop/make-app.sh --install
```

## Tests

```sh
cargo test -p gradercraft-core
cargo test -p gradercraft-server
```

## Contributing

Contributions are welcome: bug reports, fixes, documentation and new features.
See [CONTRIBUTING.md](CONTRIBUTING.md) for how to set up a branch, the checks to
run, and the rules for AI-assisted contributions.

## License

MIT. See [LICENSE](LICENSE) and [AUTHORS](AUTHORS). The software GraderCraft is
built with is listed in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES).
