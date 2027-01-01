# GraderCraft

[![CI](https://github.com/TheMarco408/gradercraft/actions/workflows/ci.yml/badge.svg)](https://github.com/TheMarco408/gradercraft/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/TheMarco408/gradercraft)](https://github.com/TheMarco408/gradercraft/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**Create, print and grade paper assignments, right on your own computer.**

GraderCraft takes quizzes, homework and exams from the first question to the
final grade. Write an assignment, print it, scan the finished papers, and grade
them one question at a time with a rubric. It works offline, and student work
stays on your computer unless you choose to use an AI service or Canvas.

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

Looking for an older version or the release notes? See
[all releases](https://github.com/TheMarco408/gradercraft/releases).

To check that a download was built by GitHub from this source and not changed
since, install the [GitHub command line](https://cli.github.com) and run:

```sh
gh attestation verify GraderCraft-Mac.dmg --repo TheMarco408/gradercraft
```

This works for every release after 0.1.0.

### Create assignments

Write questions in a visual editor or in Markdown, and see the printed page as
you work. Add pictures, code, multiple choice and different versions, or start
from a PDF you already have.

![The Create assignment page, with the question editor beside a preview of the printed page](samples/Media/Create%20Assignment.png)

### Grade faster

Upload the scanned stack. GraderCraft splits it by student and cuts out each
answer, so you see the answer, the rubric and the score on one page. Circled
multiple-choice answers are read and scored for you.

![The Grade page, with the question, the rubric and a student's scanned answer](samples/Media/Grading.png)

### Updating

On the **This computer** page, press **Check for updates**, then **Update and
restart**. GraderCraft downloads the new version, checks that it was signed by
this project, installs it and opens again. Your courses and grades are kept.

If you have version 0.3.0 or earlier, update by hand once: download the file
above and install it as you did the first time.

## Build it yourself

You need Rust (1.94 or newer) and Node.js (24.11 or newer). Build the web app first: it is not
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

Run the tests for the part you changed, for example:

```sh
cargo test -p gradercraft-core          # one crate; the others are in crates/
npm --prefix web run typecheck          # the web app
(cd web && npx vitest run src/components/grade-tools.test.tsx)
```

CI runs the full suite on every pull request.

## Contributing

Contributions are welcome: bug reports, fixes, documentation and new features.
See [CONTRIBUTING.md](CONTRIBUTING.md) for how to set up a branch, the checks to
run, and the rules for AI-assisted contributions.

## License

MIT. See [LICENSE](LICENSE) and [AUTHORS](AUTHORS). The software GraderCraft is
built with is listed in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES).
