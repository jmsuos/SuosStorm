# SuosStorm

Een lichtgewicht, native code-IDE voor Windows, geschreven in Rust en geïnspireerd op PhpStorm.
Eén `.exe`: geen Java, geen Electron en geen webview. De app rendert met OpenGL via [egui](https://github.com/emilk/egui).

<p align="center"><img src="assets/SuosStorm_full.png" alt="SuosStorm" width="480"></p>

## Functies

| Onderdeel | Wat het doet |
|---|---|
| **Projectboom** | Map openen, bestanden en mappen aanmaken, hernoemen en verwijderen, pad kopiëren, tonen in Verkenner, terminal hier openen. `vendor`, `node_modules` en dergelijke, plus alles wat `.gitignore` uitsluit (ook geneste `.gitignore`-bestanden en `.git/info/exclude`), worden gedimd en niet geïndexeerd of doorzocht. |
| **Editor** | Tabbladen, regelnummers, huidige-regelmarkering, bijpassende haakjes, haakjes en quotes automatisch sluiten (ook om een selectie heen), slim inspringen bij Enter, Tab/Shift+Tab, regel dupliceren/verwijderen/verplaatsen, selectie stapsgewijs uitbreiden (`Ctrl+W`), commentaar aan/uit, ongedaan maken. Behoudt CRLF/LF en BOM. Bestanden die geen geldige UTF-8 zijn, opent SuosStorm als Windows-1252 en slaat ze ook zo op; via de codering in de statusbalk zet je een bestand om naar UTF-8 (met of zonder BOM) of Windows-1252. Bestanden die buiten SuosStorm wijzigen worden automatisch herladen; heb je zelf niet-opgeslagen wijzigingen, dan krijg je eerst een vraag. |
| **Hernoemen** | `Shift+F6`: via de taalserver in alle bestanden (open tabs in de editor, de rest op schijf). Zonder taalserver binnen het huidige bestand, buiten strings en commentaar. Voor PHP is hernoemen een functie van Intelephense Premium (licentiesleutel in *Instellingen*). |
| **Code opmaken** | `Ctrl+Alt+L` via de taalserver, voor het hele bestand of alleen de selectie. Optioneel *opmaken bij opslaan*. Zonder formatter wordt alleen witruimte opgeschoond. |
| **Code folding** | Pijltjes in de kantlijn (klik om in of uit te klappen), `Ctrl+Shift+-` / `Ctrl+Shift+=` voor het blok bij de cursor, `Ctrl+Alt+-` / `Ctrl+Alt+=` voor alles. Werkt op accolades, HTML-tags, commentaar, inspringing (Python/YAML) en Markdown-koppen. |
| **Syntax highlighting** | PHP (inclusief gemengd met HTML), JavaScript, TypeScript, HTML/Vue/Twig (met `<script>`/`<style>`), CSS/SCSS, Rust, Python, JSON, SQL, Markdown, YAML, TOML/INI, Shell/Batch/Dockerfile, C-familie (C/C++/Java/C#/Go/Kotlin). Eigen highlighter, geen dependencies. |
| **Structuur** | Klassen, interfaces, traits, enums, functies en methodes (PHP/JS/TS/Rust/Python/C), CSS-selectors en Markdown-koppen. Klik om te springen. |
| **Overal zoeken** | `Shift Shift`: fuzzy bestanden, `>` acties, `@` symbolen in het bestand, `#` symbolen in het project (via de taalserver), `:regel[:kolom]`. |
| **Zoeken/vervangen** | In bestand (`Ctrl+F` / `Ctrl+R`) met live markering, en in het hele project (`Ctrl+Shift+F` / `Ctrl+Shift+R`). Opties: hoofdlettergevoelig (`Aa`), hele woorden (`W`) en reguliere expressies (`.*`, met `$1` in de vervangtekst). |
| **Aanvullen** | Via de taalserver (methodes, klassen, functies, auto-import) plus woorden uit het document en taal-keywords; automatisch tijdens typen (ook na `->`, `::`, `.`) of met `Ctrl+Spatie`. |
| **Taalservers (LSP)** | Slimme aanvulling, foutcontrole (golflijnen, kantlijn, paneel *Problemen*), documentatie bij hover of `Ctrl+Q`, ga-naar-definitie (`Ctrl+B` / `Ctrl+klik`), ga naar implementatie (`Ctrl+Alt+B`), gebruik zoeken (`Alt+F7`, zonder server tekstueel op heel woord), parameterinfo tijdens typen of met `Ctrl+P`, quick fixes en refactorings (`Alt+Enter`), markeren van het symbool onder de cursor en symbolen in het hele project (`#` in *Overal zoeken*, `Ctrl+Alt+Shift+N`). PHP (Intelephense), JavaScript/TypeScript, HTML/XHTML, CSS/SCSS/Less, JSON, Python (Pyright), XML (LemMinX) en Rust (rust-analyzer). Installeren en instellen via *Instellingen → Taalservers*. |
| **Foutcontrole zonder server** | Ingebouwde controle voor XML/XHTML/SVG (well-formedness, entiteiten, attributen) en HTML (niet-gesloten of verkeerd geneste tags, dubbele attributen). |
| **Git** | Gewijzigde bestanden gekleurd in de projectboom, wijzigingsmarkeringen in de kantlijn, paneel *Git* met verschillen, commit (en push), pull, push, terugdraaien, branches wisselen en aanmaken (statusbalk). *Git → Annotaties* zet `git blame` in de kantlijn (ook voor nog niet opgeslagen regels; klik toont de commit). Het tabblad *Log* toont de geschiedenis van het project of van één bestand met de wijzigingen per commit; *Stash* zet wijzigingen opzij en terug. Bij merge-conflicten toont de editor een balk om per conflict de eigen, de binnenkomende of beide versies te houden, en kun je een lopende merge of rebase afbreken. |
| **Debugger (PHP en Node.js)** | PHP via Xdebug, JavaScript en TypeScript via de Node.js-inspector (TypeScript zonder bronkaarten: Node 22.18+ haalt de types zelf weg). Breakpoints (klik in de kantlijn of `Ctrl+F8`), *Bestand debuggen* (`Shift+F9`, voor .php, .js en .ts), *Luisteren* voor PHP-verzoeken uit de browser of Docker, *Node koppelen* voor een proces dat met `node --inspect` draait, stappen (`F7` / `F8` / `Shift+F8`), hervatten (`F9`), call stack, variabelen (uitklapbaar), expressies evalueren, watches (worden bij elke pauze opnieuw berekend) en de waarde van een variabele bij hover. Voorwaardelijke breakpoints en *pauzeren vanaf de n-de keer* via `Ctrl+Shift+F8` of rechtsklik in de kantlijn; *Breakpoints bekijken* toont ze allemaal. Padkoppelingen voor servers en containers. |
| **Terminal** | Ingebouwd, met meerdere tabbladen (`+`) en per tabblad cmd, Windows PowerShell of PowerShell 7 (standaard in *Instellingen*). Geschiedenis (↑/↓), `cd`, stoppen, kopiëren en ANSI-kleuren. Draait er een proces, dan gaat wat je typt naar dat proces, zodat vragen als die van `npm init` werken; vragen zonder regeleinde en voortgangsbalken worden meteen getoond. Het is geen echte console: programma's die rechtstreeks van de console lezen (wachtwoordvragen, volledige-schermprogramma's) werken niet. |
| **Uitvoeren** | `Shift+F10` draait het huidige bestand (php, node, python, cargo, go, bat, ps1, html). Er is ook een *PHP-ontwikkelserver* (`php -S localhost:8000`). |
| **Instellingen per project** | `.editorconfig` wordt gelezen (`indent_style`, `indent_size`/`tab_width`, `end_of_line` voor nieuwe bestanden, `insert_final_newline`, `trim_trailing_whitespace`). Daarnaast kun je in *Instellingen* per taal inspringen instellen; `.editorconfig` gaat daar voor. |
| **Lokale geschiedenis** | Bij elk opslaan wordt een versie bewaard (maximaal 50 per bestand, tot 2 MB). *Bestand → Lokale geschiedenis…* toont per versie het verschil met de huidige tekst en kan een versie terugzetten. |
| **HTTP-client** | In een `.http`-bestand voert `Ctrl+Enter` (of *▶ Uitvoeren* boven de editor) het verzoek onder de cursor uit via `curl`: verzoeken gescheiden door `###`, headers, body, variabelen (`@basis = https://…`, `{{basis}}`). Het paneel *HTTP* toont status, tijd, headers en de body (JSON netjes ingesprongen). |
| **Tests** | *Uitvoeren → Tests uitvoeren* (`Ctrl+Shift+F10`) herkent PHPUnit, pytest, Vitest, `cargo test` en `npm test`, draait ze in de terminal en toont de resultaten in het paneel *Tests* (mislukte eerst, melding, dubbelklik opent de test, één test opnieuw draaien). |
| **Naast elkaar** | *Beeld → Editor naast elkaar* of *Naast elkaar openen* in het tabmenu toont twee bestanden naast elkaar; klik in het andere vak om daar verder te werken. |
| **Refactoren** | *Bewerken → Refactoren*: hernoemen (`Shift+F6`), *Variabele extraheren* (`Ctrl+Alt+V`: de selectie wordt een variabele op de regel erboven en je kiest meteen de naam; PHP, JavaScript, TypeScript, Python en Rust) en de refactorings van de taalserver voor de selectie (`Ctrl+Alt+Shift+T`, bijv. functie extraheren bij TypeScript). |
| **Vergelijken** | Twee teksten naast elkaar met de wijzigingen gemarkeerd: *Naast elkaar vergelijken* in het git-paneel (HEAD ↔ huidige versie), *Naast elkaar* in de lokale geschiedenis en *Bestand → Vergelijken met bestand…*. |
| **Bladwijzers en TODO** | `F11` zet een bladwijzer op de regel (balkje in de kantlijn), `Shift+F11` of `*` in *Overal zoeken* toont ze. Het paneel *TODO* toont alle `TODO`, `FIXME` en `XXX` in het project. |
| **Sessie** | Laatste project, open tabs, venstergrootte en instellingen worden onthouden. Bij afsluiten met niet-opgeslagen werk krijg je eerst een vraag. |
| **Thema's** | *Vice City* (standaard, Miami Vice / GTA VI: neonroze, zonsondergang, synthwave-welkomstscherm met palmbomen), *Neon Nacht* (cyberpunk), *Ocean Drive* (licht) en *Darcula* (klassiek). Kiezen via *Instellingen*, *Beeld → Thema*, `Ctrl+Alt+T` of `suosstorm.exe --thema neon`. |
| **Overig** | Slepen en neerzetten van mappen/bestanden, `suosstorm.exe <map>` vanaf de opdrachtregel, zoomen met Ctrl+scrollwiel. Gebruikt JetBrains Mono als die geïnstalleerd is, anders Consolas. |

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

### JavaScript debuggen met Node.js

`Shift+F9` in een `.js`-, `.mjs`- of `.cjs`-bestand start Node met `--inspect-brk` en koppelt de debugger. Voor een server of ander proces dat al draait: start het met `node --inspect app.js` en klik *Node koppelen* in het Debug-paneel (poort 9229, instelbaar). TypeScript wordt nog niet direct ondersteund; debug de gecompileerde JavaScript.

### Huisstijl

Het logo (`assets/SuosStorm_full.png`) staat op het welkomstscherm en in *Over SuosStorm*, het icoon (`assets/SuosStorm_icon.png`) als icoon van de `.exe`. Op kleine formaten (taakbalk, titelbalk, menubalk, ≤ 40 px) wordt een uitsnede van het gezicht gebruikt, omdat het volledige logo daar onleesbaar is. Toont Windows na het bijwerken nog het oude icoon, ververs dan de icooncache met `ie4uinit.exe -show` of maak een vastgezette taakbalk-snelkoppeling opnieuw aan. `build.rs` schaalt beide afbeeldingen bij het bouwen; vervang de bestanden en bouw opnieuw om de huisstijl aan te passen.

### Automatisch bouwen via GitHub

Zet de map in een GitHub-repository. De workflow `.github/workflows/build-windows.yml` bouwt bij elke push een `suosstorm.exe` en zet die als download klaar bij de workflow-run (*Actions → run → Artifacts*).

## Sneltoetsen (PhpStorm-stijl)

| Actie | Toets |
|---|---|
| Overal zoeken | `Shift Shift`, `Ctrl+N` |
| Actie zoeken | `Ctrl+Shift+A` |
| Bestandsstructuur | `Ctrl+F12` |
| Recente bestanden | `Ctrl+E` |
| Symbool in project | `Ctrl+Alt+Shift+N` |
| Ga naar regel | `Ctrl+G` |
| Zoeken / vervangen | `Ctrl+F` / `Ctrl+R` |
| Zoeken / vervangen in project | `Ctrl+Shift+F` / `Ctrl+Shift+R` |
| Opslaan / alles opslaan | `Ctrl+S` / `Ctrl+Shift+S` |
| Regel dupliceren / verwijderen | `Ctrl+D` / `Ctrl+Y` |
| Regel omhoog / omlaag | `Alt+Shift+↑` / `Alt+Shift+↓` |
| Selectie uitbreiden / verkleinen | `Ctrl+W` / `Ctrl+Shift+W` |
| Commentaar | `Ctrl+/` |
| Aanvullen | `Ctrl+Spatie` |
| Ga naar definitie | `Ctrl+B`, `Ctrl+klik` |
| Ga naar implementatie | `Ctrl+Alt+B` |
| Gebruik zoeken | `Alt+F7` |
| Parameterinfo | `Ctrl+P` |
| Quick fixes en acties | `Alt+Enter` |
| Snelle documentatie | `Ctrl+Q` |
| Volgend / vorig probleem | `F2` / `Shift+F2` |
| Bladwijzer / bladwijzers tonen | `F11` / `Shift+F11` |
| Problemen / Git | `Alt+6` / `Alt+0` |
| Commit / push / pull | `Ctrl+K` / `Ctrl+Shift+K` / `Ctrl+T` |
| Debuggen / breakpoint | `Shift+F9` / `Ctrl+F8` |
| Breakpoint-voorwaarde | `Ctrl+Shift+F8` |
| Stap in / over / uit | `F7` / `F8` / `Shift+F8` |
| Hervatten / stoppen | `F9` / `Ctrl+F2` |
| Debugpaneel | `Alt+5` |
| Hernoemen / code opmaken | `Shift+F6` / `Ctrl+Alt+L` |
| Variabele extraheren / refactorings | `Ctrl+Alt+V` / `Ctrl+Alt+Shift+T` |
| Blok in- / uitklappen | `Ctrl+Shift+-` / `Ctrl+Shift+=` |
| Alles in- / uitklappen | `Ctrl+Alt+-` / `Ctrl+Alt+=` |
| Tab sluiten | `Ctrl+F4` |
| Volgende / vorige tab | `Alt+→` / `Alt+←`, `Ctrl+Tab` |
| Project / structuur / terminal | `Alt+1` / `Alt+7` / `Alt+F12` |
| Uitvoeren / stoppen | `Shift+F10` / `Ctrl+F2` |
| Tests uitvoeren | `Ctrl+Shift+F10` |
| HTTP-verzoek uitvoeren (in .http) | `Ctrl+Enter` |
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
  cdp.rs        Node.js-debugger: Chrome DevTools Protocol via WebSocket
  fold.rs       code folding: inklapbare blokken per taal
  editorconfig.rs  .editorconfig lezen (inspringing, regeleinden, witruimte)
  history.rs    lokale geschiedenis en regel-diff (ook naast elkaar)
  http.rs       .http-bestanden lezen en verzoeken uitvoeren via curl
  testrun.rs    testframework herkennen, JUnit-XML en cargo-uitvoer lezen
  theme.rs      thema's (alle kleuren) en contrastcontrole
  deco.rs       decoratie: kleurverlopen, synthwave-zonsondergang, neonlijnen
build.rs        huisstijl: schaalt assets/SuosStorm_icon.png en _full.png en maakt het .ico
```

## Wat (nog) niet

SuosStorm is een lichte editor en geen volledige PhpStorm. Refactorings zoals verplaatsen of methode extraheren komen alleen van de taalserver (*Refactorings van de taalserver…*); zelf kent SuosStorm alleen hernoemen en variabele extraheren. Er is geen databasevenster. De debugger ondersteunt PHP (Xdebug) en JavaScript/TypeScript (Node.js); bronkaarten (bijv. gebundelde code of TypeScript met `enum`), browser-JavaScript en Python zitten er nog niet in.
