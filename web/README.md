# @gradercraft/web

GraderCraft's web app: the only graphical interface, used in a browser and inside the desktop app.

## Develop

```sh
cargo run -p gradercraft-cli -- serve --port 8100   # from gradercraft/, in one terminal
npm ci && npm run dev                               # in web/, in another
```

The Vite dev server sends `/api`, `/auth` and `/assets` calls to `GRADERCRAFT_API_URL` (default `http://127.0.0.1:8100`).

## Build

```sh
npm run build
```

`dist/` is embedded into the `gradercraft` executable when Rust is built, so rebuild Rust after building the web app.

## API types

`src/api/schema.d.ts` is generated from `../contract/openapi.json` (`npm run generate:api`; `npm run check:api` fails when it is stale).

## Checks

`npm run typecheck`, `npx vitest run <files>`, `npm run lint` (oxlint), `npm run format` (oxfmt, single quotes).
