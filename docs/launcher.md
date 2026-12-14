# The Launcher window, for contributors

The Launcher window is a Tauri v2 application in `launcher/`: a Vue 3, TypeScript, Vuetify and
Vite frontend with vue-i18n, and a small Rust crate in `launcher/src-tauri`. It performs no
operation itself: it runs `yal` commands and renders the records they report (ADR 0001). Read
`docs/ui-guidelines.md` before changing it.

## The adapter

The frontend reaches `yal` only through the adapter in `launcher/src/adapter/types.ts`, which has
two operations and no product logic:

- `run(args, onLine)`: run `yal <args>`, call `onLine` for each line of its output as it arrives,
  resolve to the exit status.
- `subscribeStatus(onLine, onEnd)`: run `yal status --watch` and pass its lines until the
  returned function is called; call `onEnd` if the stream ends by itself.

On the Rust side each stream ends with a message carrying the exit status, sent on the same
channel as the lines, so the frontend never sees the end before the last line. Reloading the page
ends the streams the page had started.

Two implementations exist:

- `tauri.ts`, used inside the window. The Rust side (`launcher/src-tauri/src/lib.rs`) spawns the
  `yal` named by `YAL_BIN`, else the one beside the Launcher's own binary, else `yal` on the
  search path.
- `fake.ts`, used in a plain browser. A test sets `window.__yalFakeScenario` before the page loads
  (responses by command line, initial status lines, or `unavailable`) and drives the status stream
  afterwards through `window.__yalFake.pushStatus(line)`.

The frontend parses lines with `launcher/src/adapter/records.ts`. It reads the same test vectors
as the Rust reader, `crates/yal/tests/vectors/records.json`.

## Words

Every visible string comes from `launcher/src/i18n/{en,zh-TW,ja}.json`. A unit test checks that
the three files have the same keys, and a Rust test checks that every error code in the registry
has a message and a remedy in all three. The language follows the `general.language` setting,
and the system's preferred languages when it is `system`.

## Running it

```bash
npm --prefix launcher ci
```

In a browser, against the fake adapter:

```bash
npm --prefix launcher run dev
```

As the real window, with a development build of `yal`:

```bash
cargo build -p yal
```

```bash
cd launcher && YAL_BIN=../target/debug/yal npx tauri dev
```

## Tests

`scripts/check` runs the frontend's formatting, lint, type check, unit tests (Vitest) and browser
tests (Playwright against the fake adapter, in Chromium).

The real window is tested by `launcher/src-tauri/tests/window.rs`, part of the Rust tests. It
opens the built Launcher in a Bench of each kind through `tauri-driver` and `WebKitWebDriver`,
with the real `yal` and a root inside the Bench, and compares what the window shows with what
`yal status` reports there: the loading state first, the state, a change of state, the language
setting, the system's language and a real failure. When it fails it keeps a screenshot and the
page's markup in `target/debug/window-test/`.

A Rust build of the Launcher embeds `launcher/dist` and refuses one older than the frontend's
sources; `tauri dev` turns that off and uses the development server.
