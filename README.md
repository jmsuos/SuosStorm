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
| **Aanvullen** | Woorden uit het document plus taal-keywords, automatisch tijdens typen of met `Ctrl+Spatie`. |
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
Tests draaien met `cargo test`.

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
```

## Wat (nog) niet

SuosStorm is een lichte editor en geen volledige PhpStorm. Er is geen taalserver (LSP), dus geen semantische aanvulling, refactoring of foutcontrole. Er is ook geen debugger, git-integratie, code folding of automatische opmaak. LSP-ondersteuning (bijv. Intelephense voor PHP) is de logische volgende stap.
