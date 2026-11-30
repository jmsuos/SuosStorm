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
```

- Release builds use `windows_subsystem = "windows"`, so they have no console and `println!` output is not visible. Use a debug build when you need stdout.
- `build.rs` embeds `assets/suosstorm.ico` via `winresource`, on Windows only. If that fails it only prints a warning.
- CI (`.github/workflows/build-windows.yml`) runs on `windows-latest` and uploads `suosstorm.exe` as an artifact.

## Architecture

The pure logic lives in separate modules that do not depend on egui and have their own unit tests. `main.rs` (~3700 lines) holds all UI and app state.

- **`main.rs`**: one big `SuosStorm` struct that implements `eframe::App`. Each frame, `update()` does the following in order: `poll()` (drains background channels), handles drag-and-drop and close requests, `handle_keys()`, the `*_ui()` panel functions, and finally runs the deferred `pending: Vec<Action>`.
  - **Actions**: every command is a variant of `enum Action`, with `label()`, `shortcut()` and a place in `ALL_ACTIONS`, which feeds the `>` palette and the F1 shortcut list. Execution goes through `run_action()`. A new command needs all of these, plus a key binding in `handle_keys()` and/or a menu entry in `menu_ui()`. UI code that cannot call `run_action` directly pushes the action to `self.pending`.
  - **Editor**: an egui `TextEdit` with a custom `layouter`. Its `LayoutJob` comes from `build_job()` (highlight spans merged with find-match marks through `highlight::segments`) and is cached by `hash_of((text, lang, query, font))`. Selections are read and written through egui's `TextEditState` (`get_sel`/`set_sel`) with the per-tab `editor_id()`. Text operations (`enum Op`) go through `editor_op()` into `edit.rs`.
  - **Files**: `load_file()` strips the BOM and normalizes CRLF to LF in memory. The `Tab` records `crlf`/`bom`, and saving restores them. Invalid UTF-8 opens read-only.
  - **Persistence**: `Persist` (serde, `#[serde(default)]`, so new fields must have defaults) is stored through eframe storage under `APP_KEY`, with auto-save every 20s.
  - **Background work**: indexing, find-in-files and terminal processes run on threads and report back through `mpsc` channels plus a repaint callback (`terminal::Repaint`). `poll()` collects the results each frame. The UI never blocks on IO.
- **`highlight.rs`**: a hand-written tokenizer with no dependencies. `Lang::from_path` picks the language. `highlight()` returns contiguous byte spans `(start, end, Kind)` that **must cover the entire text with no gaps and fall on char boundaries**; the `check_cover` test helper and the fuzz test enforce this. C-like languages share `lex_clike`, configured through `clike_for(lang)`. PHP, HTML and CSS nest (`php_regions`, `<script>`/`<style>` inside HTML).
- **`structure.rs`**: a heuristic outline (`outline()` → `Vec<Symbol>`). It first blanks strings and comments with `code_only`, then scans lines and braces.
- **`edit.rs`**: editor operations. **All public positions are char indices** (egui convention) and are converted to byte offsets internally (`byte_at`/`char_at`). Keep this convention.
- **`project.rs`**: directory listing, `is_ignored` (vendor/node_modules etc. are dimmed and not indexed), file indexing, `fuzzy_score`, search and replace across files.
- **`terminal.rs`**: runs commands through `cmd /D /S /C` with `CREATE_NO_WINDOW` (`sh -c` on other platforms), streams stdout and stderr line by line as `Msg`, and `Job::kill()` stops the process.

## Scope

There is deliberately no LSP, debugger, git integration, code folding or formatter (see "Wat (nog) niet" in the README). LSP is the planned next step.
