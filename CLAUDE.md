# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

SuosStorm is a lightweight native code IDE for Windows (inspired by PhpStorm), written in Rust on `eframe`/`egui` 0.29.1 (pinned with `=`, since egui APIs change between minor versions). It ships as a single `.exe`. The README, UI strings, comments and test messages are all in **Dutch**; keep new user-facing text and comments in Dutch.

## Commands

```bat
cargo build --release          :: or build.bat → target\release\suosstorm.exe
cargo run                      :: debug build (deps are built at opt-level 2)
cargo run -- <folder>          :: open a folder as the project
cargo test                     :: all unit tests (CI runs: cargo test --release)
cargo test highlight::tests::php_basic   :: single test
cargo test edit::                        :: one module's tests
cargo test -- --ignored                  :: integration tests that spawn real git / language servers
```

- The LSP integration test (`lsp::tests::real_servers`) only runs servers whose command is set in `SUOS_LSP_CSS` / `SUOS_LSP_PHP`, e.g. `SUOS_LSP_PHP="intelephense --stdio"`. The Xdebug test (`debug::tests::real_xdebug`) needs `SUOS_PHP` pointing to a PHP with Xdebug loaded. `debug::tests::fake_xdebug_session` covers the protocol without PHP. `cdp::tests::real_node` runs a real Node.js debug session (needs `node` in PATH).
- Release builds use `windows_subsystem = "windows"`, so they have no console and `println!` output is not visible. Use a debug build when you need stdout.
- **Branding:** `build.rs` (build dependency `image`) resizes `assets/SuosStorm_icon.png` and `assets/SuosStorm_full.png` into `OUT_DIR`: a multi-size `suosstorm.ico` (embedded in the .exe via `winresource` on Windows), `icon256.png`/`icon64.png` (window, taskbar and menu bar icon) and `logo.png` (welcome screen, About). `main.rs` embeds them with `include_bytes!(concat!(env!("OUT_DIR"), …))` and decodes them with the `png` crate (`decode_png`, `Brand`). To change the branding, replace the two source images.
- CI (`.github/workflows/build-windows.yml`) runs on `windows-latest` and uploads `suosstorm.exe` as an artifact.

## Architecture

The pure logic lives in separate modules that do not depend on egui and have their own unit tests. `main.rs` (~5000 lines) holds all UI and app state.

- **`main.rs`**: one big `SuosStorm` struct that implements `eframe::App`. Each frame, `update()` does the following in order: `poll()` (drains background channels), handles drag-and-drop and close requests, `handle_keys()`, the `*_ui()` panel functions, and finally runs the deferred `pending: Vec<Action>`.
  - **Actions**: every command is a variant of `enum Action`, with `label()`, `shortcut()` and a place in `ALL_ACTIONS`, which feeds the `>` palette and the F1 shortcut list. Execution goes through `run_action()`. A new command needs all of these, plus a key binding in `handle_keys()` and/or a menu entry in `menu_ui()`. UI code that cannot call `run_action` directly pushes the action to `self.pending`.
  - **Editor**: an egui `TextEdit` with a custom `layouter`. Its `LayoutJob` comes from `build_job()` (highlight spans merged with find-match marks through `highlight::segments`) and is cached by `hash_of((text, lang, query, font))`. Selections are read and written through egui's `TextEditState` (`get_sel`/`set_sel`) with the per-tab `editor_id()`. Text operations (`enum Op`) go through `editor_op()` into `edit.rs`.
  - **Files**: `load_file()` strips the BOM and normalizes CRLF to LF in memory. The `Tab` records `crlf`/`bom`, and saving restores them. Invalid UTF-8 opens read-only.
  - **Persistence**: `Persist` (serde, `#[serde(default)]`, so new fields must have defaults) is stored through eframe storage under `APP_KEY`, with auto-save every 20s.
  - **Background work**: indexing, find-in-files and terminal processes run on threads and report back through `mpsc` channels plus a repaint callback (`terminal::Repaint`). `poll()` collects the results each frame. The UI never blocks on IO.
  - **LSP wiring**: `lsp_sync()` (called every frame and before each request) opens, changes and closes documents per tab, tracked by `Tab::lsp_path` / `lsp_rev`. Full-text sync is throttled to ~150ms. `handle_lsp()` turns `lsp::Reply` into UI state. Completion replies are matched against `comp_wanted` (tab uid + sequence number) so stale replies are dropped, and are merged with document words in `rebuild_completion()`. Diagnostics shown for a tab = `lsp.diags_for(path)` + the tab's built-in `markup` result (`tab_diags()`).
  - **Debugger wiring**: `handle_debug()` polls `debug::Debugger` each frame and passes `Persist::breakpoints` (1-based lines), which are sent on every new Xdebug connection. Breakpoints toggle via a gutter click (`toggle_bp`) or `toggle_breakpoint()`. The paused line and the selected stack frame are painted through the `exec_idx` shape slot in `editor_ui()`.
  - **Git wiring**: `GitState` holds the last `git::Status`. It is refreshed on a thread every ~5s, after saves and after every `git_op()` (which runs a list of git commands sequentially on a thread). HEAD contents for gutter marks are loaded on demand and cached per path + HEAD oid.
- **`highlight.rs`**: a hand-written tokenizer with no dependencies. `Lang::from_path` picks the language. `highlight()` returns contiguous byte spans `(start, end, Kind)` that **must cover the entire text with no gaps and fall on char boundaries**; the `check_cover` test helper and the fuzz test enforce this. C-like languages share `lex_clike`, configured through `clike_for(lang)`. PHP, HTML and CSS nest (`php_regions`, `<script>`/`<style>` inside HTML).
- **`structure.rs`**: a heuristic outline (`outline()` → `Vec<Symbol>`). It first blanks strings and comments with `code_only`, then scans lines and braces.
- **`edit.rs`**: editor operations. **All public positions are char indices** (egui convention) and are converted to byte offsets internally (`byte_at`/`char_at`). Keep this convention.
- **`project.rs`**: directory listing, `is_ignored` (vendor/node_modules etc. are dimmed and not indexed), file indexing, `fuzzy_score`, search and replace across files.
- **`terminal.rs`**: runs commands through `cmd /D /S /C` with `CREATE_NO_WINDOW` (`sh -c` on other platforms), streams stdout and stderr line by line as `Msg`, and `Job::kill()` stops the process.
- **`lsp.rs`**: a dependency-light LSP client (`serde_json` only). `SERVERS` lists the supported servers. `server_for(path)` maps a file to a server key and language id. Servers are started lazily per key, found via `find_program` (PATH + PATHEXT, plus `%APPDATA%\npm`), and queue messages until `initialize` has been answered. Server→client requests (e.g. `workspace/configuration`) always get an answer, or servers like Pyright stall. **LSP positions are (line, UTF-16 column)**; convert with `to_lsp_pos` / `from_lsp_pos`, never with char or byte columns. URIs are normalized with a lowercase drive letter (`path_to_uri` / `norm_uri`).
- **`markup.rs`**: built-in diagnostics without a server: strict XML well-formedness (xml/xhtml/svg/…, severity error) and a deliberately lenient HTML tag check (html/htm only, severity warning; void, raw-text and optional-end elements are handled). It returns `lsp::Diag`. It is skipped for XML when LemMinX has the document open.
- **`git.rs`**: thin wrapper around the `git` CLI (`GIT_TERMINAL_PROMPT=0`, no console window). `parse_status` parses `status --porcelain=v2 --branch -z`. `line_marks` computes per-line gutter marks (LCS diff after trimming the common prefix and suffix). Compare paths with `path_key` (case-insensitive on Windows).

- **`debug.rs`**: PHP debugger over DBGp. It listens on TCP (default 9003, `127.0.0.1` unless `allow_remote`), and Xdebug connects to it. Packets are `len\0xml\0` and are parsed with a small built-in XML parser (`parse_xml`). Commands are `name -i <tid> args\0`, and responses are routed by transaction id through `pending: HashMap<tid, Cmd>`. Values can be base64 encoded (`b64_decode`). Only one session at a time; extra connections are dropped. `to_local` / `to_remote` apply `PathMap`s (e.g. Docker `/var/www/html` ↔ local folder). Without a mapping, URIs use an uppercase drive letter, as Xdebug reports them.

- **`cdp.rs`**: Node.js debugger over the Chrome DevTools Protocol, plugged into the same `debug::Debugger` (`node: Option<NodeConn>`). When it is set, every public `Debugger` method delegates to a `node_*` method, so the UI is shared with PHP. A background thread finds the WebSocket URL via `GET /json/list`, connects with `tungstenite` and pumps JSON in both directions. Node runs with `--inspect-brk`; the first "Break on start" pause is resumed automatically unless `stop_at_first_line` is set. Breakpoints use `setBreakpointByUrl` with `url_regex()`, which matches both `file:///C:/…` and `C:\…`. A JS `Var.fullname` holds the CDP `objectId` (used for expanding), and responses carry a pause generation (`gen`) so stale replies are dropped. The session ends on `Runtime.executionContextDestroyed`, which lets Node exit.

- **`fold.rs`**: code folding ranges `(start, last_hidden_line)`. Brackets (skipping string/comment spans; a lone `{` on its own line folds from the declaration above it, PSR style), HTML tags, block comments, indentation (Python/YAML) and Markdown headings. Folding in the editor works by giving hidden lines `TextFormat::line_height = Some(0.0)` and a transparent colour in `build_job`, so the text buffer is never changed. Galley rows still map 1:1 to lines, but hidden rows have zero height and must be skipped when painting. The hidden byte ranges are recomputed inside the layouter from the text egui passes in, because it may be one edit ahead of `tab.text`. When the caret lands in a hidden block, that block unfolds automatically. The test `tests::folded_rows_have_zero_height` in `main.rs` covers the egui behaviour.
- **Rename/format** (`main.rs` + `lsp.rs`): `textDocument/rename` returns a WorkspaceEdit (`parse_workspace_edit`). Open tabs are edited in memory; other files are rewritten on disk with their original CRLF/BOM (`write_text`). Without a server, `local_rename` renames in the current file only, outside strings and comments. Formatting uses `formatting`/`rangeFormatting`; edits are converted with `lsp::PosMap` and dropped if the tab's `rev` changed meanwhile. Format-on-save uses the blocking `Lsp::format_sync` (≤1.5 s); other replies received meanwhile are stashed for the next `poll`. Intelephense only offers rename with a Premium licence (`intelephense_key`). For typescript-language-server, `find_tsserver` passes the `tsserver.path` it finds next to the server.

## Scope

Larger refactorings (move, extract method, …) are not implemented (see "Wat (nog) niet" in the README). The debugger supports PHP (Xdebug) and plain JavaScript on Node.js. TypeScript source maps, browser JavaScript and Python are not supported.
