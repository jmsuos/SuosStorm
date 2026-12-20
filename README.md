<div align="center">

<img src="docs/readme/logo.png" alt="SuosStorm" width="200">

# SuosStorm

**A lightweight, native code IDE in the spirit of PhpStorm.**
<br>
One program of a few megabytes: no Java, no Electron, no webview. Just a storm of features.

[![Latest release](https://img.shields.io/github/v/release/jmsuos/SuosStorm?label=release&color=ff3d7f&style=for-the-badge)](https://github.com/jmsuos/SuosStorm/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/jmsuos/SuosStorm/total?label=downloads&color=9b6bff&style=for-the-badge)](https://github.com/jmsuos/SuosStorm/releases)
[![License](https://img.shields.io/badge/license-MIT-3cd7ff?style=for-the-badge)](LICENSE)
<br>
![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-121331?style=flat-square&logo=windows11&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-11%2B-121331?style=flat-square&logo=apple&logoColor=white)
![Ubuntu](https://img.shields.io/badge/Ubuntu-22.04%2B-121331?style=flat-square&logo=ubuntu&logoColor=white)
![Linux Mint](https://img.shields.io/badge/Linux%20Mint-21%2B-121331?style=flat-square&logo=linuxmint&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-egui%200.29-121331?style=flat-square&logo=rust&logoColor=white)
[![Build](https://img.shields.io/github/actions/workflow/status/jmsuos/SuosStorm/build.yml?branch=main&label=build&style=flat-square&logo=githubactions&logoColor=white)](https://github.com/jmsuos/SuosStorm/actions/workflows/build.yml)

### [⬇️ Download the latest version](https://github.com/jmsuos/SuosStorm/releases/latest)

[Download](#-download) ·
[Getting started](#-getting-started) ·
[Features](#-features) ·
[What's new](#-whats-new) ·
[Building](#-building-from-source) ·
[🇳🇱 Nederlands](#-nederlands)

</div>

---

## ✨ At a glance

<table>
<tr>
<td width="33%" valign="top">

### ⚡ Fast and small
Starts instantly, renders with OpenGL through [egui](https://github.com/emilk/egui) and is a single file of 6 to 10 MB. Indexing, search, Git and language servers run in the background: the interface never waits.

</td>
<td width="33%" valign="top">

### 🧠 Smart where it counts
Language servers for PHP, JS/TS, HTML, CSS, JSON, Python, XML, Rust, C#, Java and C/C++: completion, error checking, go to definition, rename, quick fixes and refactorings.

</td>
<td width="33%" valign="top">

### 🐞 Built-in debugging
PHP (Xdebug), JavaScript and TypeScript (Node.js and Chrome/Edge, with source maps) and Python (debugpy), with breakpoints, conditions, watches and hover values.

</td>
</tr>
<tr>
<td valign="top">

### 🌿 Git without the hassle
Gutter markers, commit, push and pull, branches, blame, log, stash and a bar to resolve merge conflicts.

</td>
<td valign="top">

### 🧰 Everything at hand
Terminal, HTTP client, test runner, database, deployment (SFTP/FTP/Docker), spell checking, live templates, Emmet and multiple cursors.

</td>
<td valign="top">

### 🤖 Claude Code
Chat with Claude Code about your project in its own panel, with live answers, diffs of every edit and four permission levels.

</td>
</tr>
</table>

<p align="center">
  <img src="docs/readme/screenshot.png" alt="SuosStorm: editor, project tree and Git panel" width="100%">
</p>

## 📦 Download

| Platform | File | How to install |
|---|---|---|
| 🪟 **Windows** (installer) | `SuosStorm-Setup-<version>.exe` | Double-click. Installs per user without administrator rights, with a Start menu entry, an optional desktop icon and *Open with SuosStorm* in Explorer. |
| 🪟 **Windows** (portable) | `SuosStorm-<version>-portable.exe` | One file that runs anywhere (also from a USB stick). |
| 🍎 **macOS 11+** (Apple silicon and Intel) | `SuosStorm-<version>-macos.dmg` | Open the `.dmg` and drag SuosStorm to *Applications*. |
| 🐧 **Ubuntu 22.04+ / Linux Mint 21+** | `suosstorm_<version>_amd64.deb` (or `_arm64.deb`) | `sudo apt install ./suosstorm_<version>_amd64.deb` |
| 🐧 **Linux** without a package | `suosstorm-<version>-linux.tar.gz` | Unpack and run `./install.sh` (installs to `~/.local/bin`, no root needed). |

All files are on the [Releases](https://github.com/jmsuos/SuosStorm/releases) page, together with a signed `SHA256SUMS`.

> [!NOTE]
> The macOS app isn't notarized by Apple yet: open it the first time with right-click → *Open*.

> [!TIP]
> **Updates install themselves.** SuosStorm checks once a day for a new version and then shows **⬆** at the bottom right of the status bar. *Help → Check for updates…* (*Controleren op updates…*) does it right away. The update is downloaded, checked against `SHA256SUMS` and its signature, installed the same way as your current version (setup, portable, `.deb` through `pkexec`, binary or app), and SuosStorm restarts with the same project. You can switch it off in *Settings*.

## 🚀 Getting started

> [!NOTE]
> The SuosStorm interface is in Dutch. Menu paths below are translated, with the Dutch label in brackets where it helps you find it.

1. **Open a project.** Choose *File → Open folder…* (*Bestand → Map openen…*, `Ctrl+Shift+O`), drop a folder on the window, or start from the command line with `suosstorm <folder>`. Recent projects are on the welcome screen and under *File → Recent projects*.
2. **Find a file.** Press `Shift` twice and type a few letters of the name. Fuzzy search: `uctrl` finds `UserController.php`.
3. **Install the language servers** for smart completion and error checking: *Settings* (`Ctrl+Alt+S`) → *Language servers* (*Taalservers*) → *Install* per server, or all at once:
   ```bat
   npm install -g intelephense typescript typescript-language-server vscode-langservers-extracted pyright
   ```
   Then click *Restart* (*Herstarten*). A server that isn't installed is simply skipped.
4. **Find an action.** Don't know where something is? `Ctrl+Shift+A` searches all actions, and `F1` shows all shortcuts.
5. **Pick your theme.** `Ctrl+Alt+T` switches between the four themes.

Your last project, open tabs, window size and settings are remembered (and saved automatically every 20 seconds). If you quit with unsaved work, SuosStorm asks what to do first.

## 🧭 Features

<p align="center">
  <img src="docs/readme/banner-wide.jpg" alt="" width="100%">
</p>

<details open>
<summary><b>Contents of this section</b></summary>

- [Project tree](#-project-tree)
- [Editor](#%EF%B8%8F-editor)
- [Multiple cursors](#%EF%B8%8F-multiple-cursors)
- [Live templates and Emmet](#-live-templates-and-emmet)
- [Code folding](#-code-folding)
- [Navigation and Search Everywhere](#-navigation-and-search-everywhere)
- [Find and replace](#-find-and-replace)
- [Language servers (LSP)](#-language-servers-lsp)
- [Rename, format and refactor](#%EF%B8%8F-rename-format-and-refactor)
- [Error checking and spelling](#-error-checking-and-spelling)
- [Git](#-git)
- [Debugger](#-debugger)
- [Terminal and running code](#-terminal-and-running-code)
- [Tests](#-tests)
- [HTTP client](#-http-client)
- [Database](#%EF%B8%8F-database)
- [Deployment, scripts and Docker](#-deployment-scripts-and-docker)
- [Claude Code](#-claude-code)
- [Images and previews](#%EF%B8%8F-images-and-previews)
- [Side by side and compare](#-side-by-side-and-compare)
- [Local history, bookmarks and TODO](#-local-history-bookmarks-and-todo)
- [Per-project settings](#%EF%B8%8F-per-project-settings)
- [Custom shortcuts](#%EF%B8%8F-custom-shortcuts)
- [Themes](#-themes)
- [Keyboard shortcuts](#%EF%B8%8F-keyboard-shortcuts)

</details>

### 📁 Project tree

The tree on the left (`Alt+1`) shows your project. Changed files get their Git color.

- **Right-click** a file or folder for: new file or folder, rename, delete, copy path, show in Explorer/Finder, *Open terminal here*, and (if you've set up servers) *Upload to …* / *Download from …*.
- **Drag and drop**: drop files or folders from Explorer on the window to open them.
- **Dimmed** are `vendor`, `node_modules` and the like, plus everything `.gitignore` excludes (nested `.gitignore` files and `.git/info/exclude` included). Those files are not indexed or searched, so search stays fast.
- *View → Refresh project* (*Beeld → Project vernieuwen*) rereads the tree when a lot changed outside SuosStorm.

### ✏️ Editor

Everything you expect from a modern editor, with PhpStorm shortcuts:

| What | How |
|---|---|
| Duplicate / delete line | `Ctrl+D` / `Ctrl+Y` |
| Move line up / down | `Alt+Shift+↑` / `Alt+Shift+↓` |
| Extend / shrink selection step by step | `Ctrl+W` / `Ctrl+Shift+W` (word → string → brackets → block → …) |
| Toggle comment | `Ctrl+/` |
| Indent / outdent | `Tab` / `Shift+Tab` (also on a selection) |
| Font size | `Ctrl+=` / `Ctrl+-` / `Ctrl+0`, or `Ctrl+scroll wheel` |

- **Brackets and quotes** close automatically. Type `(` or `"` with a selection and it gets wrapped.
- **Enter** indents smartly, matching the line above and open brackets.
- **Line endings and BOM** stay as they were: a CRLF file stays CRLF.
- **Encoding**: files that aren't valid UTF-8 open as Windows-1252 and are saved that way too. Click the encoding in the status bar to convert a file to UTF-8 (with or without BOM) or Windows-1252.
- **Changed outside SuosStorm?** The file reloads automatically. If you have unsaved changes yourself, you're asked first.
- **Font**: JetBrains Mono when installed, otherwise Consolas (Windows), Menlo (macOS) or Ubuntu Mono/DejaVu Sans Mono (Linux).

**Syntax highlighting** (its own highlighter, without dependencies) for PHP (also mixed with HTML), JavaScript, TypeScript, HTML/Vue/Twig (with `<script>`/`<style>`), CSS/SCSS, Rust, Python, JSON, SQL, Markdown, YAML, TOML/INI, Shell/Batch/Dockerfile and the C family (C/C++/Java/C#/Go/Kotlin).

### 🖱️ Multiple cursors

Edit several places at once:

1. **`Alt+click`** adds a cursor; **`Alt+drag`** makes a column selection.
2. **`Alt+J`** selects the word under the cursor; press again for the next occurrence. **`Alt+Shift+J`** removes the last one, **`Ctrl+Alt+Shift+J`** takes them all.
3. Just type: typing, Backspace/Delete, Enter, Tab, arrows, Home/End, cut, copy and paste work at every cursor.
4. **`Esc`** or a normal click goes back to one cursor.

> [!TIP]
> Paste as many lines as there are cursors, and each cursor gets its own line. Handy for spreading a list of values over several lines.

### 🧩 Live templates and Emmet

Type an abbreviation and press **`Tab`**:

| Language | Abbreviations |
|---|---|
| PHP | `fore`, `forek`, `pubf`, `con`, `try` |
| JavaScript / TypeScript | `log`, `fn`, `for`, `fof` |
| Python | `def`, `main` |
| Rust | `test`, `pln` |

After expanding, `Tab` jumps between the placeholders. A placeholder that appears more than once (like `i` in `for`) is filled in once, because every occurrence gets a cursor.

- `Ctrl+J` shows the templates for the current language; they're also in the completion list.
- **Your own templates**: *File → Live templates…*. In the text, use `${name}` or `${name:default}` for a placeholder, `${END}` for where the cursor ends, and a tab at the start of a line for one indent.

**Emmet** works in HTML (and in PHP files outside `<?php ?>`) and CSS:

```text
!                    → full HTML5 skeleton
ul>li.item$*3        → <ul> with three numbered <li class="item1..3">
a[href=/]{Home}      → <a href="/">Home</a>
(dt+dd)*2            → two dt/dd pairs
m10-20  w100p  df  posa  jcsb  c#f      (CSS)
```

### 📂 Code folding

- Click the **arrows in the gutter** to fold or unfold a block.
- `Ctrl+Shift+-` / `Ctrl+Shift+=` folds or unfolds the block at the cursor; `Ctrl+Alt+-` / `Ctrl+Alt+=` does it for the whole file.
- Works on braces, HTML tags, comment blocks, indentation (Python/YAML) and Markdown headings. Put the cursor in a folded block and it unfolds by itself.

### 🔎 Navigation and Search Everywhere

**`Shift Shift`** (or `Ctrl+N`) opens *Search Everywhere*. A leading character picks what you search:

| Type | Searches |
|---|---|
| `name` | Files in the project (fuzzy) |
| `>action` | Actions and commands (also `Ctrl+Shift+A`) |
| `@name` | Symbols in the current file |
| `#name` | Symbols in the whole project, through the language server (also `Ctrl+Alt+Shift+N`) |
| `*` | Bookmarks |
| `:12` or `:12:5` | Go to line (and column) |

Also:

- **`Ctrl+E`**: recent files. **`Ctrl+G`**: go to line. **`Alt+→` / `Alt+←`** or `Ctrl+Tab`: next/previous tab.
- **Structure** (`Alt+7` as a panel, `Ctrl+F12` as a popup): classes, interfaces, traits, enums, functions and methods (PHP/JS/TS/Rust/Python/C), CSS selectors and Markdown headings. Click to jump.

### 🔍 Find and replace

| Where | Find | Replace |
|---|---|---|
| In the file | `Ctrl+F` | `Ctrl+R` |
| In the whole project | `Ctrl+Shift+F` | `Ctrl+Shift+R` |

Switch options on with the buttons in the search bar:

- **`Aa`** match case
- **`W`** whole words only
- **`.*`** regular expression: use `$1`, `$2` in the replacement for captured groups

Matches are highlighted live. Project results appear in the bottom panel; click to go to the line.

### 🧠 Language servers (LSP)

A language server makes the editor smart. Supported: **PHP** (Intelephense), **JavaScript/TypeScript**, **HTML/XHTML**, **CSS/SCSS/Less**, **JSON**, **Python** (Pyright), **XML** (LemMinX), **Rust** (rust-analyzer), **C#** (csharp-ls), **Java** (Eclipse JDT LS) and **C/C++** (clangd). Install and configure them in *Settings → Language servers*; you can also set your own command per server.

Like in PhpStorm, `Ctrl+click` also works on library code: PHP built-ins open Intelephense's stubs, JS/TS the `.d.ts` files, Python the typeshed stubs, Rust the standard library source, C/C++ the system headers, and .NET and JDK classes open as decompiled source.

| Language | Install | Notes |
|---|---|---|
| C# | `dotnet tool install --global csharp-ls` | Needs the .NET SDK. Open the folder with your `.sln` or `.csproj`. |
| Java | `brew install jdtls`, or download [jdtls](https://download.eclipse.org/jdtls/milestones/) and put its `bin` folder in PATH | Needs Java 21+ and Python 3. Maven, Gradle and plain `.java` files. |
| C / C++ | Windows `winget install --id LLVM.LLVM -e` · macOS `brew install llvm` · Linux `sudo apt install clangd` | For projects with their own include paths, generate a `compile_commands.json` (CMake: `-DCMAKE_EXPORT_COMPILE_COMMANDS=ON`) or add a `compile_flags.txt`. |
| Rust | `rustup component add rust-analyzer rust-src` | `rust-src` is needed to jump into the standard library. |
| JS / TS | `npm install -g typescript typescript-language-server` | With TypeScript 7+ SuosStorm uses its built-in server (`tsc --lsp --stdio`) automatically. |

| Feature | How |
|---|---|
| Completion | Automatically while typing (also after `->`, `::` and `.`) or with `Ctrl+Space`. Methods, classes, functions and auto-import, plus words from the document and language keywords. |
| Error checking | Squiggles in the text, markers in the gutter and the *Problems* panel (`Alt+6`). `F2` / `Shift+F2` jumps to the next/previous problem. |
| Documentation | Hover over a symbol, or `Ctrl+Q`. |
| Go to definition | `Ctrl+B` or `Ctrl+click`. |
| Go to implementation | `Ctrl+Alt+B`. |
| Find usages | `Alt+F7`. Without a server, SuosStorm searches the whole word as text. |
| Parameter info | Appears after `(` and `,`, or with `Ctrl+P`. |
| Quick fixes | `Alt+Enter` on an error or symbol. |
| Highlighting | The symbol under the cursor is highlighted everywhere in the file. |

> [!NOTE]
> Renaming in PHP is an Intelephense Premium feature; enter your license key in *Settings*. If a server misbehaves, choose *View → Restart language servers*.

### 🛠️ Rename, format and refactor

- **Rename**: `Shift+F6` on a symbol. Through the language server across all files (open tabs in the editor, the rest on disk, keeping line endings). Without a language server, within the current file, outside strings and comments.
- **Format code**: `Ctrl+Alt+L` for the whole file, or just the selection. Switch on *format on save* in *Settings*. Without a formatter, only whitespace is cleaned up.
- **Extract variable**: select an expression and press `Ctrl+Alt+V`. The selection becomes a variable on the line above and you type the name right away (PHP, JavaScript, TypeScript, Python and Rust).
- **Language server refactorings**: `Ctrl+Alt+Shift+T` on a selection, for example *extract function* in TypeScript.

Everything is also under *Edit → Refactor*.

### 🩺 Error checking and spelling

**Without a server**, SuosStorm checks by itself:

- **XML/XHTML/SVG**: well-formedness, entities and attributes (errors).
- **HTML**: unclosed or wrongly nested tags and duplicate attributes (warnings, deliberately mild: void elements and optional end tags are fine).

**Spell checking**: typos in comments, strings and text files (Markdown, plain text) get a green squiggle.

1. Put the cursor on a word with a squiggle and press **`Alt+Enter`**.
2. Pick a suggestion, or *Add to dictionary*.

Words in code (`getUserName`) are checked in parts; URLs, paths, email addresses, all-caps abbreviations and words with digits are skipped. SuosStorm uses the system's spell checker:

| System | Checker |
|---|---|
| Windows | Built in (English and Dutch, if those languages are installed) |
| macOS | The macOS spell checker |
| Linux | `hunspell`: `sudo apt install hunspell hunspell-nl hunspell-en-us` |

On/off and your own word list are in *Settings*.

### 🌿 Git

Open the Git panel with **`Alt+0`**. If the project has no repository yet, choose *Git → Create repository*.

| Task | How |
|---|---|
| See changes | Colored files in the tree and markers in the gutter (added, changed, deleted). The panel shows the differences per file. |
| Commit | `Ctrl+K`: tick files, type a message and choose *Commit* or *Commit and push*. |
| Push / pull | `Ctrl+Shift+K` / `Ctrl+T`. |
| Revert | Right-click a file in the Git panel. |
| Branches | Click the branch name in the status bar to switch or create one. |
| Blame | *Git → Annotate* (*Annotaties*) puts `git blame` in the gutter, also for unsaved lines. Click a line to see the commit. |
| History | The *Log* tab in the Git panel: the project's history, or one file's through *Git → History of this file*, with the changes per commit. |
| Stash | The *Stash* tab: set changes aside and bring them back later. |
| Merge conflicts | A bar above the editor lets you keep *yours*, *theirs* or *both* per conflict. You can also abort a running merge or rebase there. |

### 🐞 Debugger

One debug panel (`Alt+5`) for PHP, JavaScript/TypeScript and Python.

**The basics**

1. Set a **breakpoint**: click in the gutter or press `Ctrl+F8`.
2. Start with **`Shift+F9`** (*Debug current file*) in a `.php`, `.js`, `.ts` or `.py` file.
3. When paused you see the **call stack**, the **variables** (expandable) and your **watches**. Hover over a variable in the code to see its value; you can also evaluate expressions in the panel.
4. Step on:

| Action | Key |
|---|---|
| Step into / over / out | `F7` / `F8` / `Shift+F8` |
| Resume | `F9` |
| Stop | `Ctrl+F2` |

**Conditional breakpoints**: `Ctrl+Shift+F8` or right-click a breakpoint to set a condition (e.g. `$id == 42`) or to pause only *from the nth hit*. *Run → View breakpoints…* lists them all.

<details>
<summary><b>🐘 PHP with Xdebug</b></summary>

Install PHP with the Xdebug extension (see the [Xdebug wizard](https://xdebug.org/wizard)) and set in `php.ini`:

```ini
zend_extension=xdebug
xdebug.mode=debug
xdebug.client_port=9003
xdebug.start_with_request=trigger
```

- **A script**: `Shift+F9` debugs the current file directly.
- **A web page**: click *Listen* in the Debug panel and open the page with `?XDEBUG_TRIGGER=1`.
- **Docker or a VM**: set `xdebug.client_host=host.docker.internal` in `php.ini`, tick **Also from outside** in *Settings → Debugger* (by default SuosStorm only listens on `127.0.0.1`, port 9003) and set up a **path mapping** there, for example `/var/www/html` ↔ your project folder.

Check the setup with `SUOS_PHP=php cargo test real_xdebug -- --ignored`.

</details>

<details>
<summary><b>🟩 JavaScript and TypeScript with Node.js</b></summary>

- `Shift+F9` in a `.js`, `.mjs`, `.cjs` or `.ts` file starts Node with `--inspect-brk` and attaches the debugger. TypeScript runs with Node's own type stripping (Node 22.18+).
- **Process already running?** Start it with `node --inspect app.js` and click *Attach Node* in the Debug panel (port 9229, configurable).
- **Compiled code** with a source map (`tsc --sourceMap`, esbuild, webpack, …) is debugged in the original files: just set breakpoints in your `.ts` file.

</details>

<details>
<summary><b>🌐 JavaScript in the browser (Chrome, Edge, Chromium, Brave)</b></summary>

1. Choose *Run → Debug JavaScript in the browser…* (or *Browser* in the Debug panel).
2. Enter your site's address, for example the Vite server at `http://localhost:5173`.
3. Optionally enter the **web folder**: the project folder the server serves at `/` (e.g. `public`). Only needed for scripts without a source map.

SuosStorm starts the browser with its own profile and the debug port open. Breakpoints, stepping, variables, watches and the console work as with Node. Source maps are followed, so breakpoints and the stack are in your original files (TypeScript, bundled code from Vite/webpack/esbuild, Vue). The session survives a page reload and stops when you close the tab or the browser.

</details>

<details>
<summary><b>🐍 Python with debugpy</b></summary>

Install debugpy once:

```bat
pip install debugpy
```

Then `Shift+F9` in a `.py` file starts the script with `python -m debugpy --listen … --wait-for-client` in the terminal and attaches the debugger. Only your own code is stepped through (*just my code*); on an uncaught exception the debugger pauses at that spot.

</details>

### 💻 Terminal and running code

**Terminal** (`Alt+F12`):

- Several tabs through **`+`**, each with **cmd**, **Windows PowerShell** or **PowerShell 7** (pick the default in *Settings*).
- History with `↑`/`↓`, `cd`, stop, copy and ANSI colors.
- While a process runs, what you type goes to that process. Prompts like `npm init` just work, and progress bars update live.

> [!WARNING]
> It isn't a real console: programs that read straight from the console (password prompts, full-screen programs like `vim`) don't work.

**Run** (`Shift+F10` or **▶ Run** at the top right) runs the current file with the right program: `php`, `node`, `python`, `cargo`, `go`, `.bat`, `.ps1` or an `.html` in the browser. `Ctrl+F2` stops it. *Run → Start PHP development server* starts `php -S localhost:8000` in your project.

### 🧪 Tests

1. Press **`Ctrl+Shift+F10`** (*Run → Run tests*).
2. SuosStorm detects **PHPUnit**, **pytest**, **Vitest**, **`cargo test`** and **`npm test`** by itself and runs them in the terminal.
3. The *Tests* panel shows the results, with failed tests and their message on top. Double-click to open the test, or run a single test again.

### 📡 HTTP client

Create a file with the `.http` extension and write your requests:

```http
@base = https://api.example.com
@token = secret

### All users
GET {{base}}/users
Authorization: Bearer {{token}}

### New user
POST {{base}}/users
Content-Type: application/json

{ "name": "Ada" }
```

Put the cursor in a request and press **`Ctrl+Enter`** (or click **▶ Run** above the editor). The request goes through `curl`; the *HTTP* panel shows the status, time, headers and body (JSON neatly indented).

### 🗄️ Database

Open the panel with **`Alt+8`**.

1. **Add a connection**: choose **MySQL/MariaDB**, **PostgreSQL**, **SQL Server** (all three optionally with TLS), **SQLite** or **DuckDB** (a `.duckdb` file, or empty for an in-memory database; handy for `SELECT * FROM 'data.csv'`) and fill in the details. The password isn't stored; SuosStorm asks for it once per session.
2. **Browse**: the panel shows tables, views and columns (type, `not null`, primary key). **Double-click** a table to see its contents.
3. **Run SQL**: in a `.sql` file, pick the connection in the bar above the editor and press **`Ctrl+Enter`**. Without a selection the statement under the cursor runs; with a selection, all statements in it, one after another (stopping at an error).
4. **Results**: a table with the first 1000 rows, `NULL` marked separately. Click a cell and `Ctrl+C`, copy as tab-separated text or save as CSV.

Completion in `.sql` files knows the table and column names of the active connection.

> [!NOTE]
> **Drivers, like in PhpStorm.** SQLite is built in. The drivers for MySQL/MariaDB, PostgreSQL, SQL Server and DuckDB are separate programs, so SuosStorm itself stays small. The first time you make such a connection, click **⬇ Download driver** (*Driver downloaden*). SuosStorm fetches the driver from GitHub (release `drivers-v1`), checks it like an update (SHA256SUMS and signature) and uses it right away, without a restart.
>
> Offline, you can put the driver next to `SuosStorm.exe` yourself (e.g. `suosstorm-db-mysql.exe`). To build them: `cargo build --release -p suosstorm-db-mysql -p suosstorm-db-postgres -p suosstorm-db-mssql -p suosstorm-db-duckdb`.

### 🚚 Deployment, scripts and Docker

Open the panel with **`Alt+9`**. It has three tabs.

**Servers**

1. Add a server: **SFTP** (through OpenSSH `sftp`; sign in with your SSH key or ssh-agent), **FTP/FTPS** (through `curl`; the password only stays in memory) or a **local/shared folder**.
2. Set the folder on the server, the folder in the project and exclude patterns (by default `.git`, `node_modules`, `.env`).
3. Upload:
   - the whole project, a folder or a file through **right-click in the project tree** → *Upload to …* (or *Download from …*);
   - the active file with **`Ctrl+Alt+Shift+U`**;
   - or **automatically on save** (a checkbox per server).

**Scripts**: the scripts from `package.json` (npm, pnpm, yarn or bun, picked from the lock file) and `composer.json`, plus `install`/`update`. One click runs them in the terminal.

**Docker**: your containers (also grouped per compose project) with start, stop, restart, logs and `docker exec`. With a compose file, also `docker compose up/down/build/logs`.

### 🤖 Claude Code

Chat with [Claude Code](https://claude.com/claude-code) about your project, in its own panel on the right.

1. Install `claude` and sign in once from a terminal; SuosStorm uses that login.
2. Open the panel with **`Ctrl+Shift+I`** (or *View → Claude Code*).
3. Ask your question. Claude reads and searches the project by itself. Answers stream in live (Markdown with code highlighting) and every tool Claude uses is shown in the conversation, expandable with its input, output or a diff of the edit.

**Permissions**: choose what Claude may do without asking:

| Mode | Claude may |
|---|---|
| *Plan* | Only read and make a plan, change nothing |
| *Ask* | Read; changes are refused and reported |
| *Edit files* (default) | Read and edit files |
| *Allow everything* | Also run commands |

Whatever the chosen mode didn't allow is reported, with a button to continue in a broader mode.

- **Send code along**: select code, right-click and choose *Ask Claude about selection*. Without a selection, the active file and cursor line go along (can be switched off).
- **Changes**: files Claude edits are reloaded in the editor and listed below the conversation; the project tree and Git are refreshed afterwards.
- **`/buddy`**: type `/buddy` and a small ASCII companion hatches from an egg, like Claude Code's companion. Species, rarity, hat and stats follow from your Claude account (so the same buddy as in Claude Code); a model makes up its name and personality. It sits next to the input, sometimes reacts in a speech bubble after a turn and answers when you call it by name. `/buddy pet` pets it (or click it), `/buddy off` / `/buddy on` silences it or brings it back.
- **Conversation**: continues, also after a restart (per project), until you choose *New conversation*. Pick the model (Default, Sonnet, Opus, Haiku) and stop from the panel.

### 🖼️ Images and previews

**Images** (PNG, JPG, GIF, WebP, BMP, ICO) open in their own tab on a checkerboard background:

- Fit to the window or at actual size (**`1:1`**).
- Zoom with `+`/`−`, `Ctrl+=` / `Ctrl+-` / `Ctrl+0` or `Ctrl+scroll wheel`.
- Dimensions, format and file size are in the toolbar and status bar.

**Markdown and SVG** open with the editor on the left and a **live preview** on the right. Above the editor choose *Editor*, *Editor and preview* or *Preview*.

- **Markdown**: headings, formatting, lists and task lists, quotes, highlighted code blocks, tables, local images and links (web addresses in the browser, other files in the editor).
- **SVG**: drawn at screen resolution, with zoom. On an error the last good image stays, with the message above it.

### 🪟 Side by side and compare

- **Split editor**: *View → Split editor*, or *Open side by side* in a tab's right-click menu. Click in the other pane to work there.
- **Compare** (two texts side by side, changes highlighted):
  - *Compare side by side* in the Git panel: HEAD ↔ current version;
  - *Side by side* in the local history;
  - *File → Compare with file…* for any two files.

### 🕓 Local history, bookmarks and TODO

- **Local history**: on every save SuosStorm keeps a version (up to 50 per file, up to 2 MB), separate from Git. *File → Local history…* shows each version's difference with the current text; one click restores a version.
- **Bookmarks**: `F11` bookmarks the line (a bar in the gutter). `Shift+F11`, or `*` in *Search Everywhere*, shows them all.
- **TODO**: *View → TODO* shows every `TODO`, `FIXME` and `XXX` in the project. Click to jump there.

### ⚙️ Per-project settings

SuosStorm reads **`.editorconfig`**: `indent_style`, `indent_size`/`tab_width`, `end_of_line` (for new files), `insert_final_newline` and `trim_trailing_whitespace`. In *Settings* you also set indentation per language. The order is: `.editorconfig` → per-language setting → general setting.

### ⌨️ Custom shortcuts

1. Open *File → Customize shortcuts…* (or the button in *Settings*).
2. Click an action's key and press the new combination, or remove the key or reset it.
3. Keys used twice are reported. The old key of a changed action does nothing afterwards.

Menus, *Search Everywhere* and `F1` always show your own keys.

### 🎨 Themes

| Theme | Mood |
|---|---|
| 🌴 **Vice City** (default) | Miami Vice in the storm: storm indigo, neon pink, lightning cyan and a synthwave welcome screen with sunset, palm trees, thunderclouds and lightning |
| 🌃 **Neon Nacht** | Cyberpunk |
| ☀️ **Ocean Drive** | Light |
| 🌑 **Darcula** | Classic dark |

Choose in *Settings*, *View → Theme*, with `Ctrl+Alt+T` (next theme), or start with `suosstorm --thema neon`.

### ⌨️ Keyboard shortcuts

PhpStorm style. `F1` shows them in the app too, including your own changes.

<details>
<summary><b>Files and navigation</b></summary>

| Action | Key |
|---|---|
| New file / open file / open folder | `Ctrl+Alt+N` / `Ctrl+O` / `Ctrl+Shift+O` |
| Save / save all | `Ctrl+S` / `Ctrl+Shift+S` |
| Close tab | `Ctrl+F4` |
| Next / previous tab | `Alt+→` / `Alt+←`, `Ctrl+Tab` |
| Search Everywhere | `Shift Shift`, `Ctrl+N` |
| Find action | `Ctrl+Shift+A` |
| File structure | `Ctrl+F12` |
| Recent files | `Ctrl+E` |
| Symbol in project | `Ctrl+Alt+Shift+N` |
| Go to line | `Ctrl+G` |
| Bookmark / show bookmarks | `F11` / `Shift+F11` |

</details>

<details>
<summary><b>Editing</b></summary>

| Action | Key |
|---|---|
| Find / replace | `Ctrl+F` / `Ctrl+R` |
| Find / replace in project | `Ctrl+Shift+F` / `Ctrl+Shift+R` |
| Duplicate / delete line | `Ctrl+D` / `Ctrl+Y` |
| Move line up / down | `Alt+Shift+↑` / `Alt+Shift+↓` |
| Extend / shrink selection | `Ctrl+W` / `Ctrl+Shift+W` |
| Comment | `Ctrl+/` |
| Completion | `Ctrl+Space` |
| Extra cursor / column selection | `Alt+click` / `Alt+drag` |
| Add next occurrence / remove / all | `Alt+J` / `Alt+Shift+J` / `Ctrl+Alt+Shift+J` |
| Expand live template or Emmet / next placeholder | `Tab` |
| Insert live template | `Ctrl+J` |
| Fold / unfold block | `Ctrl+Shift+-` / `Ctrl+Shift+=` |
| Fold / unfold all | `Ctrl+Alt+-` / `Ctrl+Alt+=` |
| Font larger / smaller / reset | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |

</details>

<details>
<summary><b>Code intelligence and refactoring</b></summary>

| Action | Key |
|---|---|
| Go to definition | `Ctrl+B`, `Ctrl+click` |
| Go to implementation | `Ctrl+Alt+B` |
| Find usages | `Alt+F7` |
| Parameter info | `Ctrl+P` |
| Quick fixes and actions | `Alt+Enter` |
| Quick documentation | `Ctrl+Q` |
| Next / previous problem | `F2` / `Shift+F2` |
| Rename / format code | `Shift+F6` / `Ctrl+Alt+L` |
| Extract variable / refactorings | `Ctrl+Alt+V` / `Ctrl+Alt+Shift+T` |

</details>

<details>
<summary><b>Run, debug and tools</b></summary>

| Action | Key |
|---|---|
| Run / stop | `Shift+F10` / `Ctrl+F2` |
| Run tests | `Ctrl+Shift+F10` |
| Debug / breakpoint | `Shift+F9` / `Ctrl+F8` |
| Breakpoint condition | `Ctrl+Shift+F8` |
| Step into / over / out | `F7` / `F8` / `Shift+F8` |
| Resume / stop | `F9` / `Ctrl+F2` |
| HTTP request (in `.http`) / SQL (in `.sql`) | `Ctrl+Enter` |
| Commit / push / pull | `Ctrl+K` / `Ctrl+Shift+K` / `Ctrl+T` |
| Upload file to server | `Ctrl+Alt+Shift+U` |
| Zoom image | `Ctrl+=` / `Ctrl+-` / `Ctrl+0`, `Ctrl+scroll wheel` |

</details>

<details>
<summary><b>Panels and windows</b></summary>

| Panel | Key |
|---|---|
| Project / structure / terminal | `Alt+1` / `Alt+7` / `Alt+F12` |
| Debug / problems / Git | `Alt+5` / `Alt+6` / `Alt+0` |
| Database / deployment | `Alt+8` / `Alt+9` |
| Claude Code | `Ctrl+Shift+I` |
| Next theme | `Ctrl+Alt+T` |
| Settings | `Ctrl+Alt+S` |
| All shortcuts | `F1` |

</details>

## 🆕 What's new

### 1.5.0
- 🧠 **New languages:** **C#** (csharp-ls), **Java** (Eclipse JDT LS) and **C/C++** (clangd), with completion, error checking and go to definition.
- 🔎 **`Ctrl+click` into library code, like in PhpStorm:** PHP stubs, `.d.ts` files, Python typeshed, the Rust standard library, C/C++ system headers, and decompiled .NET and JDK classes.
- 🛠️ **TypeScript 7** works out of the box (its built-in language server is used automatically); a global npm install of TypeScript is now also found on Linux and macOS.

<details>
<summary><b>Earlier versions (1.0.0 – 1.4.0)</b></summary>

### 1.4.0
- 🗄️ **Database drivers like in PhpStorm:** MySQL/MariaDB, PostgreSQL and, new, **SQL Server** and **DuckDB** download with one click (*Download driver*), verified and without a restart. SuosStorm itself gets smaller as a result.

### 1.3.0
- ⚡ **New look:** a new logo and icon, the Vice City theme in storm tints (storm indigo, bandana pink, lightning cyan) and a welcome screen with thunderclouds and lightning over the sunset.
- 🥚 **`/buddy`** in the Claude panel: your own ASCII companion next to the input.

### 1.2.0
- 🛡️ **Restricted mode** for unknown projects, and security improvements.
- Update status in *About SuosStorm*; the bottom panel remembers its height.

### 1.1.0
- 🤖 **Claude Code panel** and a right-click menu in the editor.

### 1.0.0
- 🎉 First release for Windows, macOS and Linux.

</details>

All details are on the [Releases](https://github.com/jmsuos/SuosStorm/releases) page.

## 🔐 Security and privacy

| What | How |
|---|---|
| Updates | Downloaded from GitHub Releases and only installed when `SHA256SUMS` carries a valid Ed25519 signature by a key built into SuosStorm. |
| Database drivers | Checked the same way as updates (SHA256SUMS and signature) before they're used. |
| Unknown projects | Open in restricted mode. |
| Passwords | Database passwords aren't stored (asked once per session); FTP passwords only stay in memory. SFTP uses your SSH key or ssh-agent. |
| Debugger | Listens only on `127.0.0.1` unless you tick *Also from outside*. |
| Claude Code | Four permission levels; whatever the chosen level doesn't allow is refused and reported. |

## 🚧 Known limitations

SuosStorm is a light editor, not a full PhpStorm.

- **Interface language:** the app is in Dutch only for now.
- **Refactorings** such as move or extract method only come from the language server (*Language server refactorings…*); SuosStorm itself only knows rename and extract variable.
- **Database:** view and query, but no editable tables, schema designer or SSH tunnel (yet).
- **Debugger:** PHP (Xdebug), JavaScript/TypeScript (Node.js and Chromium browsers, with source maps) and Python (debugpy). Firefox, Safari and source maps with sections (`sections`) aren't supported.
- **Terminal:** not a real console, so password prompts and full-screen programs like `vim` don't work.
- **macOS:** the app isn't notarized yet (see [Download](#-download)).

## 🔨 Building from source

### On Windows

1. Install Rust from <https://rustup.rs> and pick the default (MSVC) toolchain. The installer offers the *Visual Studio C++ Build Tools* if they're missing; they're needed.
2. Build in this folder:
   ```bat
   build.bat
   ```
   or `cargo build --release`.
3. The program is in `target\release\suosstorm.exe` (6 to 10 MB, with no further dependencies). Copy it wherever you like.

The first build downloads the dependencies and takes a few minutes; after that it's fast.

### On macOS and Linux

With Rust installed, `cargo build --release` works there too. Make the packages with:

- `installer/macos/build-app.sh`: a universal `.app`, `.dmg` and `.zip`;
- `installer/linux/build-linux.sh`: binaries for amd64 and arm64 and `.deb` packages (arm64 needs `gcc-aarch64-linux-gnu`).

### Command line

```bat
suosstorm <folder>           :: open a folder as a project
suosstorm --thema neon       :: start with a theme (vice, neon, ocean, darcula)
suosstorm --version          :: show the version
```

### Tests

```bat
cargo test                   :: all unit tests
cargo test -- --ignored      :: integration tests with real git, language servers and debuggers
```

For the language server test set `SUOS_LSP_CSS` and/or `SUOS_LSP_PHP` (see `src/lsp.rs`), for Xdebug `SUOS_PHP` and for debugpy `SUOS_PYTHON`.

<details>
<summary><b>🔁 Releases through the pipeline</b></summary>

<br>

The `.github/workflows/build.yml` workflow runs on every push to `main`, every pull request and every version tag:

1. **version**: the version comes from the `VERSION` file (`1.1.0-dev.<run>`), or from the tag (`v1.1.1` → `1.1.1`).
2. **linux**, **windows**, **macos**: tests and builds per system, with a smoke test: install, start and remove the `.deb` package; silently install, reinstall and uninstall the Windows setup; start the macOS app and mount the `.dmg`.
3. **release**: collects all files, makes `SHA256SUMS` and signs it with the `UPDATE_SIGNING_KEY` secret (Ed25519). On a `v*` tag it creates the GitHub release with all downloads.

To publish a release:

```bat
git tag v1.4.1
git push origin v1.4.1
```

or create a release with a new `v…` tag on GitHub. Every other run keeps its builds as downloads with the run (*Actions → run → Artifacts*).

**Signing:** the private key is only in the `UPDATE_SIGNING_KEY` repository secret; the public key is in `installer/signing-keys.pem` and built into SuosStorm, which therefore only installs signed updates. A release on a tag without that secret fails. New key (e.g. if the secret is lost): make a pair with `openssl genpkey -algorithm ed25519 -out release.pem` and `openssl pkey -in release.pem -pubout`, *add* the public key to `installer/signing-keys.pem` (keep the old one, so existing installs still trust the first release with the new key — that release must then still be signed with the old key, or users update once by hand) and replace the secret.

> [!IMPORTANT]
> The updater fetches releases without signing in. With a private repository it sees no releases, so updating from the app only works when the repository (or a separate repository for the releases) is public.

</details>

<details>
<summary><b>🎨 Branding</b></summary>

<br>

The logo (`assets/SuosStorm_full.png`) is on the welcome screen and in *About SuosStorm*; the icon (`assets/SuosStorm_icon.png`) is the `.exe` icon. At small sizes (taskbar, title bar, menu bar, ≤ 40 px) a crop of the face is used, because the full logo is unreadable there. `build.rs` scales both images at build time; replace the files and rebuild to change the branding.

If Windows still shows the old icon after updating, refresh the icon cache with `ie4uinit.exe -show` or recreate a pinned taskbar shortcut.

</details>

<details>
<summary><b>🗂️ Code layout</b></summary>

<br>

```
src/
  main.rs          UI: panels, tabs, editor, palette, dialogs, shortcuts
  highlight.rs     tokenizer for all languages (no dependencies)
  structure.rs     structure/outline per language
  edit.rs          editor operations (duplicate, comment, indent, complete, find)
  project.rs       reading folders, indexing, fuzzy search, find/replace in files
  terminal.rs      starting processes and streaming output
  lsp.rs           LSP client: start language servers, sync documents, parse replies
  markup.rs        built-in XML/HTML error checking
  git.rs           git commands, status parsing, line diff for the gutter
  debug.rs         PHP debugger: DBGp protocol (Xdebug), XML/base64, path mappings
  cdp.rs           JavaScript debugger (Node.js and browser): Chrome DevTools Protocol over WebSocket
  sourcemap.rs     source maps (VLQ), URLs and paths to local files
  dap.rs           Python debugger: Debug Adapter Protocol (debugpy)
  jsdebug.rs       UI: start the browser, debug Python
  fold.rs          code folding: foldable blocks per language
  editorconfig.rs  reading .editorconfig (indentation, line endings, whitespace)
  history.rs       local history and line diff (also side by side)
  http.rs          reading .http files and running requests through curl
  testrun.rs       detecting test frameworks, reading JUnit XML and cargo output
  theme.rs         themes (all colors) and contrast checks
  deco.rs          decoration: gradients, synthwave sunset, neon lines
  db.rs            database connections (SQLite built in, MySQL/PostgreSQL/SQL Server/DuckDB through driver programs), SQL splitting, CSV
  drivers.rs       downloading and checking database drivers (release drivers-v1)
  dbui.rs          UI: Database panel, connection dialog, bar above .sql files
  deploy.rs        deployment: SFTP/FTP/folder uploads, npm/Composer scripts, docker ps
  deployui.rs      UI: Deployment panel (servers, scripts, Docker), server dialog
  spell.rs         spell checking: words from comments/strings, system checker per platform
  spellui.rs       UI: finding typos, squiggles, Alt+Enter suggestions
  update.rs        updating through GitHub Releases: check, download, SHA256SUMS and signature
  updates.rs       UI: Update dialog and the ⬆ in the status bar
  claude.rs        Claude Code: start `claude -p` with stream-json, parse output, keep the conversation
  claudeui.rs      UI: Claude Code panel (conversation, tools and diffs, mode, model)
  buddy.rs         /buddy: derive the companion from your account (wyhash/FNV + mulberry32), sprites, prompts
  buddyui.rs       UI: companion next to the input, speech bubble, petting, card
  media.rs         decoding images and drawing SVG (image, resvg)
  markdown.rs      Markdown parser for the preview
  viewer.rs        UI: image viewer and preview next to the editor
  multi.rs         multiple cursors: editing, moving, Alt+J, column selection
  cursors.rs       UI: keys and mouse for multiple cursors
  snippet.rs       live templates: syntax, default templates, placeholders
  emmet.rs         Emmet abbreviations for HTML and CSS
  templates.rs     UI: expanding with Tab, placeholders, Live templates dialog
  keymap.rs        custom shortcuts and the Customize shortcuts dialog
dbproto/           shared types and the stdin/stdout protocol between SuosStorm and the database drivers
drivers/mysql/     driver program suosstorm-db-mysql (MySQL/MariaDB)
drivers/postgres/  driver program suosstorm-db-postgres (PostgreSQL)
drivers/mssql/     driver program suosstorm-db-mssql (Microsoft SQL Server, Azure SQL)
drivers/duckdb/    driver program suosstorm-db-duckdb (DuckDB, built from C++)
installer/         Windows setup (Inno Setup), macOS app, Linux packages, signing keys
build.rs           version (VERSION / SUOS_VERSION) and branding: scales the assets and makes the .ico
```

</details>

## 📜 License

SuosStorm is released under the **MIT license**. See [`LICENSE`](LICENSE) for the full text.

---

## 🇳🇱 Nederlands

<p align="center">
  <img src="docs/readme/banner.jpg" alt="" width="100%">
</p>

**SuosStorm** is een lichtgewicht, native code-IDE in de geest van PhpStorm, voor Windows, macOS en Linux. Eén programma van een paar megabyte: geen Java, geen Electron, geen webview. Met taalservers, een debugger voor PHP, JavaScript/TypeScript en Python, Git, terminal, HTTP-client, testrunner, database, deployment en een Claude Code-paneel. De interface is in het Nederlands.

### 📦 Downloaden
Download de nieuwste versie bij [Releases](https://github.com/jmsuos/SuosStorm/releases/latest):
- **Windows:** `SuosStorm-Setup-<versie>.exe` (installeert per gebruiker, zonder beheerdersrechten) of `SuosStorm-<versie>-portable.exe`.
- **macOS 11+:** `SuosStorm-<versie>-macos.dmg`. Open de app de eerste keer met rechtsklik → *Open*.
- **Ubuntu 22.04+ / Linux Mint 21+:** `sudo apt install ./suosstorm_<versie>_amd64.deb`, of `suosstorm-<versie>-linux.tar.gz` uitpakken en `./install.sh` draaien.

SuosStorm werkt zichzelf bij en installeert alleen ondertekende updates.

### 🚀 Aan de slag
1. **Project openen:** *Bestand → Map openen…* (`Ctrl+Shift+O`), een map in het venster slepen, of `suosstorm <map>`.
2. **Bestand zoeken:** twee keer `Shift` en een paar letters van de naam.
3. **Taalservers installeren:** *Instellingen* (`Ctrl+Alt+S`) → *Taalservers* → *Installeren*, of in één keer met `npm install -g intelephense typescript typescript-language-server vscode-langservers-extracted pyright`. C#: `dotnet tool install --global csharp-ls` (.NET SDK nodig). Java: jdtls (Java 21+). C/C++: clangd (LLVM). Ctrl+klik werkt ook op bibliotheekcode: stubs, headers, de Rust-standaardbibliotheek en gedecompileerde .NET- en JDK-klassen.
4. **Actie zoeken:** `Ctrl+Shift+A`. `F1` toont alle sneltoetsen (PhpStorm-stijl).
5. **Thema kiezen:** `Ctrl+Alt+T` wisselt tussen Vice City, Neon Nacht, Ocean Drive en Darcula.

Zelf bouwen: installeer Rust via <https://rustup.rs> en draai `build.bat` of `cargo build --release`.

### 📜 Licentie
[MIT](LICENSE).

<div align="center">

<br>

<img src="docs/readme/logo.png" alt="" width="64">

<sub>Copyright © 2026 J.M. Suos · [MIT license](LICENSE)</sub>

</div>
