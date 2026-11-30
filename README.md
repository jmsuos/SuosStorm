# SuosStorm

Een lichtgewicht, native code-IDE voor Windows, geschreven in Rust en geïnspireerd op PhpStorm.
Eén `.exe`: geen Java, geen Electron en geen webview. De app rendert met OpenGL via [egui](https://github.com/emilk/egui).

![icoon](assets/suosstorm.png)

## Functies

| Onderdeel | Wat het doet |
|---|---|
| **Projectboom** | Map openen, bestanden en mappen aanmaken, hernoemen en verwijderen, pad kopiëren, tonen in Verkenner, terminal hier openen. `vendor`, `node_modules` en dergelijke worden gedimd en niet geïndexeerd. |
| **Editor** | Tabbladen, regelnummers, huidige-regelmarkering, bijpassende haakjes, slim inspringen bij Enter, Tab/Shift+Tab, regel dupliceren/verwijderen, commentaar aan/uit, ongedaan maken. Behoudt CRLF/LF en BOM. |
| **Syntax highlighting** | PHP (inclusief gemengd met HTML), JavaScript, TypeScript, HTML/Vue/Twig (met `<script>`/`<style>`), CSS/SCSS, Rust, Python, JSON, SQL, Markdown, YAML, TOML/INI, Shell/Batch/Dockerfile, C-familie (C/C++/Java/C#/Go/Kotlin). Eigen highlighter, geen dependencies. |
| **Structuur** | Klassen, interfaces, traits, enums, functies en methodes (PHP/JS/TS/Rust/Python/C), CSS-selectors en Markdown-koppen. Klik om te springen. |
| **Overal zoeken** | `Shift Shift`: fuzzy bestanden, `>` acties, `@` symbolen, `:regel[:kolom]`. |
| **Zoeken/vervangen** | In bestand (`Ctrl+F` / `Ctrl+R`) met live markering, en in het hele project (`Ctrl+Shift+F` / `Ctrl+Shift+R`). |
| **Aanvullen** | Via de taalserver (methodes, klassen, functies, auto-import) plus woorden uit het document en taal-keywords; automatisch tijdens typen (ook na `->`, `::`, `.`) of met `Ctrl+Spatie`. |
| **Taalservers (LSP)** | Slimme aanvulling, foutcontrole (golflijnen, kantlijn, paneel *Problemen*), documentatie bij hover of `Ctrl+Q` en ga-naar-definitie (`Ctrl+B` / `Ctrl+klik`). PHP (Intelephense), JavaScript/TypeScript, HTML/XHTML, CSS/SCSS/Less, JSON, Python (Pyright), XML (LemMinX) en Rust (rust-analyzer). Installeren en instellen via *Instellingen → Taalservers*. |
| **Foutcontrole zonder server** | Ingebouwde controle voor XML/XHTML/SVG (well-formedness, entiteiten, attributen) en HTML (niet-gesloten of verkeerd geneste tags, dubbele attributen). |
| **Git** | Gewijzigde bestanden gekleurd in de projectboom, wijzigingsmarkeringen in de kantlijn, paneel *Git* met verschillen, commit (en push), pull, push, terugdraaien, branches wisselen en aanmaken (statusbalk). |
| **Debugger (PHP)** | Via Xdebug: breakpoints (klik in de kantlijn of `Ctrl+F8`), *Bestand debuggen* (`Shift+F9`) of *Luisteren* voor verzoeken uit de browser of Docker, stappen (`F7` / `F8` / `Shift+F8`), hervatten (`F9`), call stack, variabelen (uitklapbaar), expressies evalueren en de waarde van een variabele bij hover. Padkoppelingen voor servers en containers. |
| **Terminal** | Ingebouwd (cmd.exe), met geschiedenis (↑/↓), `cd` en stoppen. |
| **Uitvoeren** | `Shift+F10` draait het huidige bestand (php, node, python, cargo, go, bat, ps1, html). Er is ook een *PHP-ontwikkelserver* (`php -S localhost:8000`). |
| **Sessie** | Laatste project, open tabs, venstergrootte en instellingen worden onthouden. Bij afsluiten met niet-opgeslagen werk krijg je eerst een vraag. |
| **Overig** | Slepen en neerzetten van mappen/bestanden, `suosstorm.exe <map>` vanaf de opdrachtregel, Darcula-thema, zoomen met Ctrl+scrollwiel. Gebruikt JetBrains Mono als die geïnstalleerd is, anders Consolas. |

## Bouwen op Windows

1. Installeer Rust via <https://rustup.rs>. Kies de standaard (MSVC) toolchain. De installer biedt de *Visual Studio C++ Build Tools* aan als die ontbreken; die zijn nodig.
2. Open een terminal in deze map en voer uit:

   ```bat
   build.bat
   ```

   of `cargo build --release`.
3. Het programma staat in `target\release\suosstorm.exe` (ongeveer 6 tot 10 MB, zonder verdere afhankelijkheden). Kopieer het waar je wilt.

De eerste build downloadt de dependencies en duurt een paar minuten. Daarna gaat het snel.
Tests draaien met `cargo test`. Integratietests met echte programma's staan op `#[ignore]`: `cargo test -- --ignored` (vereist git; voor de taalservertest ook `SUOS_LSP_CSS` en/of `SUOS_LSP_PHP`, zie `src/lsp.rs`).

### Taalservers installeren

De meeste taalservers draaien op Node.js. Installeer ze in één keer met:

```bat
npm install -g intelephense typescript typescript-language-server vscode-langservers-extracted pyright
```

of per server met de knop *Installeren* in *Instellingen → Taalservers*. Klik daarna op *Herstarten*. Een server die niet geïnstalleerd is, wordt gewoon overgeslagen. Per server kun je ook een eigen opdracht instellen.

### PHP debuggen met Xdebug

Installeer PHP met de Xdebug-extensie (zie <https://xdebug.org/wizard>) en zet in `php.ini`:

```ini
zend_extension=xdebug
xdebug.mode=debug
xdebug.client_port=9003
xdebug.start_with_request=trigger
```

`Shift+F9` debugt het huidige script direct. Voor webpagina's klik je *Luisteren* in het Debug-paneel en open je de pagina met `?XDEBUG_TRIGGER=1`. Controleer de installatie met `SUOS_PHP=php cargo test real_xdebug -- --ignored`.

### Automatisch bouwen via GitHub

Zet de map in een GitHub-repository. De workflow `.github/workflows/build-windows.yml` bouwt bij elke push een `suosstorm.exe` en zet die als download klaar bij de workflow-run (*Actions → run → Artifacts*).

## Sneltoetsen (PhpStorm-stijl)

| Actie | Toets |
|---|---|
| Overal zoeken | `Shift Shift`, `Ctrl+N` |
| Actie zoeken | `Ctrl+Shift+A` |
| Bestandsstructuur | `Ctrl+F12` |
| Recente bestanden | `Ctrl+E` |
| Ga naar regel | `Ctrl+G` |
| Zoeken / vervangen | `Ctrl+F` / `Ctrl+R` |
| Zoeken / vervangen in project | `Ctrl+Shift+F` / `Ctrl+Shift+R` |
| Opslaan / alles opslaan | `Ctrl+S` / `Ctrl+Shift+S` |
| Regel dupliceren / verwijderen | `Ctrl+D` / `Ctrl+Y` |
| Commentaar | `Ctrl+/` |
| Aanvullen | `Ctrl+Spatie` |
| Ga naar definitie | `Ctrl+B`, `Ctrl+klik` |
| Snelle documentatie | `Ctrl+Q` |
| Volgend / vorig probleem | `F2` / `Shift+F2` |
| Problemen / Git | `Alt+6` / `Alt+0` |
| Commit / push / pull | `Ctrl+K` / `Ctrl+Shift+K` / `Ctrl+T` |
| Debuggen / breakpoint | `Shift+F9` / `Ctrl+F8` |
| Stap in / over / uit | `F7` / `F8` / `Shift+F8` |
| Hervatten / stoppen | `F9` / `Ctrl+F2` |
| Debugpaneel | `Alt+5` |
| Tab sluiten | `Ctrl+F4`, `Ctrl+W` |
| Volgende / vorige tab | `Alt+→` / `Alt+←`, `Ctrl+Tab` |
| Project / structuur / terminal | `Alt+1` / `Alt+7` / `Alt+F12` |
| Uitvoeren / stoppen | `Shift+F10` / `Ctrl+F2` |
| Instellingen | `Ctrl+Alt+S` |
| Alle sneltoetsen | `F1` |

## Code-opbouw

```
src/
  main.rs       UI: panelen, tabs, editor, palette, dialogen, sneltoetsen
  highlight.rs  tokenizer voor alle talen (zonder dependencies)
  structure.rs  structuur/outline per taal
  edit.rs       editorbewerkingen (dupliceren, commentaar, inspringen, aanvullen, zoeken)
  project.rs    mappen lezen, indexeren, fuzzy zoeken, zoeken/vervangen in bestanden
  terminal.rs   processen starten en uitvoer streamen
  lsp.rs        LSP-client: taalservers starten, documenten synchroniseren, antwoorden ontleden
  markup.rs     ingebouwde XML/HTML-foutcontrole
  git.rs        git-opdrachten, status ontleden, regel-diff voor de kantlijn
  debug.rs      PHP-debugger: DBGp-protocol (Xdebug), XML/base64, padkoppelingen
```

## Wat (nog) niet

SuosStorm is een lichte editor en geen volledige PhpStorm. Er is nog geen refactoring (hernoemen), code folding of automatische opmaak. De debugger ondersteunt alleen PHP (Xdebug); debuggen van JavaScript/Node of Python zit er nog niet in.
