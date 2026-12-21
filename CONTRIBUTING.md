# Contributing to GraderCraft

Thank you for helping. Contributions are welcome: bug reports, fixes,
documentation and new features. For anything large, open an issue first so we
can agree on the approach before you spend time on it.

## How to contribute

1. Fork the repository and create a branch from `main`:
   `git checkout -b feat/short-description`
2. Make your change, with a test for it. Read [AGENTS.md](AGENTS.md) first:
   it describes how the code is organized, commented and tested.
3. Check your work for the crates you changed (and the web app, if you touched it):

   ```sh
   cargo test -p gradercraft-core               # and the other crates you changed
   cargo clippy --all-targets                   # no warnings
   cargo fmt --all --check
   npm --prefix web run lint && npm --prefix web run format:check && npm --prefix web run typecheck   # web changes only
   ```

   The web app is formatted with oxfmt, not Prettier.
4. Commit and push your branch: `git push origin feat/short-description`
5. Open a pull request that says what the change does and why. CI then runs
   these checks and the full test suite.

## Branch names

| Prefix | For |
|--------|-----|
| `feat/` | New features |
| `fix/` | Bug fixes |
| `docs/` | Documentation |
| `refactor/` | Code changes that don't change behaviour |

## Commit messages

[Conventional Commits](https://www.conventionalcommits.org) give the most
readable history, and we recommend them:

```text
feat(grading): add partial credit for multiple-choice questions
fix(scan): keep page order when a scan has blank pages
docs(readme): clarify build steps on Windows
```

A short, clear sentence in the imperative is fine too:

```text
Add partial credit for multiple-choice questions
Fix page order when a scan has blank pages
```

## AI-assisted contributions

AI coding assistants (Claude Code, Copilot, Cursor, ChatGPT and others) are
welcome here; GraderCraft itself was built with a lot of help from them. They
help people make good contributions faster, but they also make it easy to
submit code nobody has understood. The rules below keep the first and prevent
the second. A pull request that doesn't follow them will be sent back, however
good the code looks.

- **You are the author.** Whatever tool wrote the code, you answer for every
  line. Read the whole diff before you open the pull request and be ready to
  explain any part of it in review. "The AI did that" is not an answer to a
  review question.
- **No unexplained redesigns.** If an assistant proposes a redesign, you should
  be able to say why it is better: what problem it fixes and what it costs. If
  you can't, leave it out.
- **Keep the diff the size of the change.** Assistants tend to rewrite a whole
  file to change three lines, reorder imports, rename things and tidy code
  nobody asked about. Look for that and undo it. A large diff for a small change
  will be sent back, because it can't be reviewed properly.
- **Respect the existing design.** Don't replace a type, a crate boundary or a
  file format because an assistant prefers another. The current design was
  usually chosen for a reason, and the comment at the top of each file usually
  says what it is. If you still think it is wrong, open an issue to discuss it
  before changing it.
- **Check it yourself.** Run the tests and try the feature by hand. Read the
  tests the assistant wrote, too: generated tests often pass because they test
  nothing (they check a mock, or check what the code already returns). A bug fix
  needs a test that failed before the fix.
- **Say so.** Mention in the pull request when a substantial part was
  AI-generated, and with which tool. One line is enough, for example: "Drafted
  with Claude Code; I rewrote the parser and checked the tests." A
  `Co-Authored-By:` line for the tool in the commit message is fine too.
- **Never give an assistant real student data.** GraderCraft handles student
  work, which is protected by privacy law (FERPA in the US, GDPR in Europe).
  Don't paste real names, student IDs, grades, scans or submissions into an AI
  tool, and don't run one on a real course folder. Use the files in
  [`samples/`](samples) instead. Never put API keys or passwords in a prompt
  either.
- **Mind the license.** GraderCraft is MIT-licensed. Don't submit generated code
  that copies another project's code under an incompatible license. If an
  assistant hands you a large block that looks copied from somewhere, find out
  where it came from first.

If you work with an assistant, point it at [AGENTS.md](AGENTS.md) before it
starts: it holds the project's rules for code, comments and tests.

