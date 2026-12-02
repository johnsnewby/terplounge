# AGENTS.md

Guidance for AI agents and developers working in this repository.

## What this is

TerpLounge is a tool for practising simultaneous interpretation alone. A user
speaks into a microphone while listening to audio/video in one language; the
server transcribes what they say (via Whisper) and, optionally, compares the
transcript against an "official" reference translation. It does **not** judge
correctness — it only produces the transcript and a word-level diff.

The project is a demonstration/prototype funded by the German Prototype Fund.
There is intentionally **no authentication or security layer**; the UUID is the
only access control.

## Architecture at a glance

Two parts:

1. **`server/`** — Rust. Exposes a REST + websocket API via Warp. The client
   frontend is embedded into the binary with `rust-embed`, so the whole app is a
   single downloadable server binary.
2. **`client/`** — HTML5 + CSS + **vanilla JavaScript** (ES modules, no build
   step, no framework, no external libraries). Serves both as the real UI and as
   a usage example for the API.

### Request flow (important for understanding the code)

- Audio (mono, 32-bit float WAV samples) streams to `/chat` over a websocket.
- Segments are pushed onto a central multi-producer/multi-consumer
  `TranslationQueue` (`queue.rs`).
- Queue consumers implement the `Translator` trait (`translate.rs`). Two exist:
  - `WhisperCpp` (`whispercpp.rs`) — local `whisper.cpp` via `whisper-rs` (default).
  - `WhisperX` (`whisperx.rs`) — remote server, enabled when `WHISPER_SERVER` is set.
- Each session is keyed by a UUID and a monotonic `sequence_number`.
- When the user stops, the session is marked for closure, remaining buffer is
  flushed, and the session is finalized (transcript + WAV recorded).

## Repository layout

```
server/                Rust backend (cargo package "terplounge")
  src/
    main.rs            Minimal entry point; wiring only
    api.rs             Warp routes, websocket, CORS
    session.rs         Session state, websocket lifecycle, persistence
    queue.rs           TranslationQueue (crossbeam-channel)
    translate.rs       Translator trait, request/response types, resample, silence detection
    whispercpp.rs      Local whisper.cpp consumer
    whisperx.rs        Remote whisper server consumer
    metadata.rs        Resource-bundle metadata parsing
    compare.rs         Diff of user vs reference transcript (similar crate)
    error.rs           E<T> result alias and Er error type
    dotfiles.rs        UNUSED — do not rely on it
  templates/           Askama HTML templates (index, practice, compare)
  .env.sample          Documented env vars
  variables.el         Emacs-local env config (dev only)
  rustfmt.toml
client/                Frontend, embedded into the binary
  js/                  ES modules (see below)
  css/main.css
  fonts/               Bundled web fonts
  *.html               Pages: practice, transcribe, choose, etc.
  img/b_files/         Stray rustdoc scrape artifacts — ignore/leave alone
scripts/               Model download, raw-audio send, flask static dev server
test/                  Raw audio fixture (jfk.raw)
doc/, docs/            Architecture diagram, GIMP source
```

### Client JS modules

- `js/websocket.js` — shared `state` object, mic capture, websocket handling, progress.
- `js/transcription.js` — `Transcription` class (buffer segments by sequence).
- `js/transcribe.js` — microphone enumeration/population.
- `js/practise.js` — resource bundle + language selection helpers.
- `js/choose.js` — source/target language chooser.
- `js/diff.js` — **vendored third-party** jsdiff build. Do not edit.

## Building, running, testing

Requires Rust and a whisper model (default `medium`):

```bash
cd server
../scripts/download-ggml-model.sh medium   # downloads ggml-medium.bin to <repo-root>/models/
cargo run                                   # run from server/
```

The server listens on `127.0.0.1:3030` by default.

### Environment variables

From `server/.env.sample` / `variables.el`:

| Variable          | Purpose                                       | Default         |
|-------------------|-----------------------------------------------|-----------------|
| `WHISPER_MODEL`   | Model name (e.g. `medium`)                    | `medium`        |
| `WHISPER_PROCESSES`| Number of whisper worker threads             | `num_cpus / 4`  |
| `WHISPER_THREADS` | Threads used per whisper inference call      | unset (whisper default) |
| `WHISPER_SERVER`  | If set, enable the remote WhisperX consumer   | unset           |
| `LISTEN`          | Listen address/port                           | `127.0.0.1:3030`|
| `ASSETS_DIR`      | Directory containing resource bundles         | `../assets`     |
| `RECORDINGS_DIR`  | Where WAVs/transcripts/metadata are written   | unset (off)     |
| `RUST_LOG` / `RUST_BACKTRACE` | Standard Rust logging            | —               |

### Testing / manual checks

- Open `client/websocket.html` in a browser and hit record — you should get a
  couple of seconds of transcription. This is the documented smoke test.
- `scripts/local-server.py` — Flask static server for iterating on the client
  without the Rust server (serves `client/` only).
- `scripts/send-raw.bash <file> <lang> <resource>` — send a raw audio file to
  `/chat` via `websocat` (expects `test/jfk.raw` style input).
- `test/jfk.raw` — raw mono audio fixture.

## Conventions

### Rust (`server/src/`)

- Edition 2024; run `cargo fmt` (config is `server/rustfmt.toml`).
- **Error handling**: return `E<T> = Result<T, Box<dyn Error>>` (from
  `error.rs`). For typed errors use `Er::new(String)` and `Er`'s `Display`.
- **Logging**: use the `log` crate macros (`log::debug!`, `log::info!`,
  `log::warn!`, `log::error!`) with `RUST_LOG` controlling verbosity.
  Heavy `debug!` logging of state is the norm here — keep it.
- **Global state**: `lazy_static!` for singletons (e.g. `SESSIONS`,
  `QUEUE`); `OnceLock` in `whispercpp.rs`. Session map is `RwLock<Sessions>`.
- **Concurrency**: `crossbeam-channel` for the translation queue; `tokio` for
  the websocket/session side; `rayon` for the whisper thread pool. Two dedicated
  tokio runtimes exist in `session.rs` (websocket send, sync bridge).
- `main.rs` should stay thin — add behavior in modules.
- Prefer `log::` over `println!`/`dbg!`.
- Static content (client pages, CSS, JS, fonts) is embedded with `rust-embed`
  and served by a manual `StaticContent` filter in `api.rs`; media files under
  `ASSETS_DIR` are served by `serve_file()`, which implements HTTP Range
  requests (needed for media seeking). These replace the former
  `warp-embed`/`warp-range` crates, which were dropped when warp was upgraded
  to 0.4 (they only support warp 0.3).

### JavaScript (`client/js/`)

- **Vanilla JS only.** No frameworks, no bundler, no npm dependencies.
- ES modules with `export`/`import`; pages use top-level `await` (module
  scripts). Keep this — it's a deliberate design constraint.
- Lint with the included ESLint config: `client/js/.eslintrc.json`
  (`eslint:recommended`, `es2021`, `browser`, `sourceType: module`).
- Shared mutable state lives in the `state` object exported from
  `websocket.js`.
- `console.log` debugging is widely used and accepted.

## Domain concepts you'll need

### Resource bundles

A practice source is a directory containing `metadata.json` and media/text
files, located under `ASSETS_DIR`. `metadata.json` fields:

```json
{
  "name": "…", "url": "…", "license": "…",
  "audio": "main.mp4", "native": "en",
  "transcript": "en.txt",
  "translations": { "de": "de.txt" }
}
```

- `audio` may be video; must be browser-playable.
- `native` = source language of the media.
- `translations` = map of lang code → reference translation file.
- `skip` (optional) = seconds into the media to start playback.

### API endpoints (all in `api.rs`)

| Endpoint | Description |
|----------|-------------|
| `GET /` | Index of sessions |
| `WS /chat?lang=&rate=&resource=` | Streaming transcription |
| `POST /close/:uuid` | Mark session for closure |
| `GET /serve_resource/:path` | Stream resource media (range support) |
| `GET /status/:uuid` | Session progress JSON |
| `GET /compare/:resource/:uuid/:lang` | Comparison HTML page |
| `GET /changes/:resource/:uuid/:lang` | Diff JSON (`change_type`/`content`) |
| `GET /recording/:uuid` | Download the session WAV |
| `GET /transcript/:uuid` | Session transcript text |
| `GET /practice/:dir/:lang` | Practice page |

### Session lifecycle

Audio arrives → silence detection splits the buffer (`find_silence`) → chunks
are enqueued with an increasing `sequence_number` → consumers transcribe and
push `TranslationResponse`s back via `process_transcription`. On closure, the
remaining buffer is flushed, the session is finalized, and files are written to
`RECORDINGS_DIR/<uuid>/`. `restore_sessions` reloads prior sessions at startup.

## Known quirks / tech debt

- `dotfiles.rs` is dead code; `translate.rs` is arguably misnamed (`transcribe.rs`).
- `client/img/b_files/` holds leftover scraped rustdoc files — leave them.
- `client/js/diff.js` and `client/js/microphone.js` are vendored/duplicate;
  don't edit `diff.js`.
- No tests beyond the manual smoke test; no CI config present.
