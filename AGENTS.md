# AGENTS.md

## Task Completion Requirements

- The tests affected by a change must pass. Run those only, not the whole suite: run the full `cargo test` only when explicitly asked to, and then wait for it to finish.
- `cargo clippy --all-targets` has no warnings and `cargo fmt --all --check` is clean for the crates you changed.
- Web changes: oxfmt (single quotes) and oxlint, never prettier.

## Project Overview

GraderCraft grades paper assignments (quizzes, homework, exams) faster, right on the teacher's own computer. Think GradeScope, but local and offline-first. It is written in Rust, with a React web app.

## Core Priorities

1. Performance first.
2. Reliability first.

## Maintainability

Long-term maintainability is a core priority.

- Put rules and data handling in `gradercraft-core`; interfaces stay thin.
- Do not duplicate logic between the server, the command line and the desktop app.
- Don't be afraid to change existing code.

## Code comments

Every agent that writes or edits code also comments it, so that a newcomer to the project, or to programming, can follow it. This covers the files, functions and lines you touch; don't rewrite comments elsewhere.

- **Files:** start each file with a short comment saying what it is for and how it fits with the rest (`//!` in Rust, a `/** ... */` block in TypeScript).
- **Functions and types:** say what it does and, when the signature doesn't make it clear, what goes in, what comes out and when it fails (`///` in Rust, `/** ... */` in TypeScript). One sentence is enough for a simple one.
- **Important single lines:** explain a line whose reason or effect isn't clear from reading it: a rule of grading, a formula, a limit, a safety check, a workaround, an order that matters.
- **Style:** plain, professional, complete sentences. Explain a technical term the first time a file uses it. Say why, not only what, with a small example when it helps.
- **Don't** repeat what the code already says (`// add one to count`), leave commented-out code, or name tasks, decisions, issues, people or local paths.
- **Keep them true:** when the code changes, update its comments in the same edit. A wrong comment is worse than none.

## Building out features

- Every API route must exist in `contract/openapi.json` with the same method, path, response fields and error shape (`{"detail": "..."}`). Add it to `ROUTES` in `gradercraft-server/src/lib.rs`; `tests/contract.rs` checks the rest. `gradercraft api-coverage` shows what is left.
- A change to a file format (course database, registry, course copies) needs a recorded decision and a migration.
- The server home is `~/.gradercraft` (`GRADERCRAFT_SERVER_HOME`) and the port is 8100. Tests and hand checks always use a scratch home and another port.
- After adding, removing or updating a dependency, run `node packaging/third-party-licenses.mjs`; a release stops when `THIRD_PARTY_LICENSES` is out of date.
- No `unsafe` code (`unsafe_code = "forbid"`). Prefer pure-Rust crates; a C library binding needs a note on how it builds on macOS, Windows and Linux.

## Crates and folders

- `crates/gradercraft-core`: course data, files, access rules and grading primitives, shared by every interface.
- `crates/gradercraft-server`: the local HTTP API (`axum`) and the embedded web app.
- `crates/gradercraft-agent`: the commands and MCP tools an AI assistant works with in its own folder; it opens no course.
- `crates/gradercraft-cli`: the `gradercraft` executable (`serve`, `agent`, `api-coverage`, later more).
- `apps/desktop`: the desktop app, a Tauri window around the web app; a Cargo workspace of its own.
- `packaging/`: icons, installer checks and the licence script. `.github/workflows/installers.yml` builds the installers.
- `web/`: the React web app (the only graphical interface).
- `contract/openapi.json`: the API contract the server implements and the web app's types come from.
- `samples/`: the sample course used by tests. `guides/`: Markdown guides for Help and AI assistants. `assets/fonts/`: fonts for generated PDFs.
