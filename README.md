# SuosStorm

Een lichtgewicht, native code-IDE voor Windows, macOS en Linux (Ubuntu/Mint), geschreven in Rust en geïnspireerd op PhpStorm.
Eén programma: geen Java, geen Electron en geen webview. De app rendert met OpenGL via [egui](https://github.com/emilk/egui).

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
| **Debugger (PHP, JavaScript, Python)** | PHP via Xdebug, JavaScript en TypeScript via de Node.js-inspector of in de browser (Chrome, Edge, Chromium, Brave), Python via debugpy. Source maps worden gevolgd: breakpoints en de stack staan in je originele bestanden (TypeScript, gebundelde code van Vite/webpack/esbuild, Vue). Breakpoints (klik in de kantlijn of `Ctrl+F8`), *Bestand debuggen* (`Shift+F9`, voor .php, .js, .ts en .py), *Browser* (start de browser met de debugger op het adres van je dev-server), *Luisteren* voor PHP-verzoeken uit de browser of Docker, *Node koppelen* voor een proces dat met `node --inspect` draait, stappen (`F7` / `F8` / `Shift+F8`), hervatten (`F9`), call stack, variabelen (uitklapbaar), expressies evalueren, watches (worden bij elke pauze opnieuw berekend) en de waarde van een variabele bij hover. Voorwaardelijke breakpoints en *pauzeren vanaf de n-de keer* via `Ctrl+Shift+F8` of rechtsklik in de kantlijn; *Breakpoints bekijken* toont ze allemaal. Padkoppelingen voor servers en containers. |
| **Terminal** | Ingebouwd, met meerdere tabbladen (`+`) en per tabblad cmd, Windows PowerShell of PowerShell 7 (standaard in *Instellingen*). Geschiedenis (↑/↓), `cd`, stoppen, kopiëren en ANSI-kleuren. Draait er een proces, dan gaat wat je typt naar dat proces, zodat vragen als die van `npm init` werken; vragen zonder regeleinde en voortgangsbalken worden meteen getoond. Het is geen echte console: programma's die rechtstreeks van de console lezen (wachtwoordvragen, volledige-schermprogramma's) werken niet. |
| **Uitvoeren** | `Shift+F10` draait het huidige bestand (php, node, python, cargo, go, bat, ps1, html). Er is ook een *PHP-ontwikkelserver* (`php -S localhost:8000`). |
| **Instellingen per project** | `.editorconfig` wordt gelezen (`indent_style`, `indent_size`/`tab_width`, `end_of_line` voor nieuwe bestanden, `insert_final_newline`, `trim_trailing_whitespace`). Daarnaast kun je in *Instellingen* per taal inspringen instellen; `.editorconfig` gaat daar voor. |
| **Lokale geschiedenis** | Bij elk opslaan wordt een versie bewaard (maximaal 50 per bestand, tot 2 MB). *Bestand → Lokale geschiedenis…* toont per versie het verschil met de huidige tekst en kan een versie terugzetten. |
| **HTTP-client** | In een `.http`-bestand voert `Ctrl+Enter` (of *▶ Uitvoeren* boven de editor) het verzoek onder de cursor uit via `curl`: verzoeken gescheiden door `###`, headers, body, variabelen (`@basis = https://…`, `{{basis}}`). Het paneel *HTTP* toont status, tijd, headers en de body (JSON netjes ingesprongen). |
| **Tests** | *Uitvoeren → Tests uitvoeren* (`Ctrl+Shift+F10`) herkent PHPUnit, pytest, Vitest, `cargo test` en `npm test`, draait ze in de terminal en toont de resultaten in het paneel *Tests* (mislukte eerst, melding, dubbelklik opent de test, één test opnieuw draaien). |
| **Naast elkaar** | *Beeld → Editor naast elkaar* of *Naast elkaar openen* in het tabmenu toont twee bestanden naast elkaar; klik in het andere vak om daar verder te werken. |
| **Refactoren** | *Bewerken → Refactoren*: hernoemen (`Shift+F6`), *Variabele extraheren* (`Ctrl+Alt+V`: de selectie wordt een variabele op de regel erboven en je kiest meteen de naam; PHP, JavaScript, TypeScript, Python en Rust) en de refactorings van de taalserver voor de selectie (`Ctrl+Alt+Shift+T`, bijv. functie extraheren bij TypeScript). |
| **Vergelijken** | Twee teksten naast elkaar met de wijzigingen gemarkeerd: *Naast elkaar vergelijken* in het git-paneel (HEAD ↔ huidige versie), *Naast elkaar* in de lokale geschiedenis en *Bestand → Vergelijken met bestand…*. |
| **Afbeeldingen** | Een afbeelding uit de projectboom (PNG, JPG, GIF, WebP, BMP, ICO) opent in een eigen tab, zoals in PhpStorm: op een ruitjesachtergrond (voor doorzichtige delen), passend in het venster of op ware grootte (`1:1`), zoomen met `+`/`−`, `Ctrl+=`/`Ctrl+-`/`Ctrl+0` of `Ctrl+scrollwiel`. Afmetingen, formaat en bestandsgrootte staan in de werkbalk en de statusbalk. Wijzigt het bestand buiten SuosStorm, dan wordt het opnieuw geladen. |
| **Voorbeeld (Markdown en SVG)** | `.md`- en `.svg`-bestanden openen met de editor links en een voorbeeld rechts dat meeloopt terwijl je typt; boven de editor kies je *Editor*, *Editor en voorbeeld* of *Voorbeeld*. Markdown: koppen, opmaak, lijsten en taaklijsten, citaten, codeblokken met kleuren, tabellen, lokale afbeeldingen en links (web in de browser, andere bestanden in de editor). SVG: getekend op schermresolutie, met zoomen; bij een fout blijft het laatste goede beeld staan met de melding erboven. |
| **Meerdere cursors** | `Alt+klik` zet een extra cursor, `Alt+slepen` maakt een kolomselectie. `Alt+J` selecteert het woord onder de cursor en daarna steeds het volgende voorkomen, `Alt+Shift+J` haalt het laatste weer weg, `Ctrl+Alt+Shift+J` selecteert alle voorkomens. Typen, Backspace/Delete, Enter, Tab, pijltjes, Home/End, knippen, kopiëren en plakken werken bij alle cursors (plak je evenveel regels als er cursors zijn, dan krijgt elke cursor één regel). `Esc` of een gewone klik gaat terug naar één cursor. |
| **Live templates en Emmet** | Typ een afkorting en druk op `Tab`: `fore`, `forek`, `pubf`, `con`, `try` (PHP), `log`, `fn`, `for`, `fof` (JavaScript/TypeScript), `def`, `main` (Python), `test`, `pln` (Rust). `Tab` springt daarna langs de invulplekken; een plek die vaker voorkomt (zoals `i` in `for`) vul je in één keer in. `Ctrl+J` toont de templates voor de taal; ze staan ook in de aanvullijst. Eigen templates maak je in *Bestand → Live templates…*. In HTML (en in PHP-bestanden buiten `<?php ?>`) klapt `Tab` Emmet-afkortingen uit, zoals `!`, `ul>li.item$*3`, `a[href=/]{Home}` of `(dt+dd)*2`; in CSS onder meer `m10-20`, `w100p`, `df`, `posa`, `jcsb` en `c#f`. |
| **Sneltoetsen aanpassen** | *Bestand → Sneltoetsen aanpassen…* (of de knop in *Instellingen*): per actie een andere toets kiezen, weghalen of terugzetten. Dubbel gebruikte toetsen worden gemeld; de oude toets van een aangepaste actie doet niets meer. Menu's, *Overal zoeken* en `F1` tonen de eigen toetsen. |
| **Database** | Paneel *Database* (`Alt+8`): verbindingen met MySQL/MariaDB (optioneel via TLS), PostgreSQL en SQLite, met hun tabellen, views en kolommen (type, `not null`, primaire sleutel). In een `.sql`-bestand kies je de verbinding in de balk boven de editor; `Ctrl+Enter` voert de opdracht onder de cursor uit, of alle opdrachten in de selectie na elkaar. Het resultaat staat als tabel in het paneel (eerste 1000 rijen, `NULL` apart gemarkeerd): cel aanklikken en `Ctrl+C`, kopiëren als tab-gescheiden tekst of opslaan als CSV. Dubbelklik op een tabel toont de inhoud. Aanvullen kent de tabel- en kolomnamen. Wachtwoorden worden niet opgeslagen: SuosStorm vraagt ze één keer per sessie. PostgreSQL werkt (nog) zonder TLS. |
| **Deployment** | Paneel *Deployment* (`Alt+9`). **Servers**: uploaden via SFTP (OpenSSH `sftp`, inloggen met je SSH-sleutel of ssh-agent), FTP/FTPS (via `curl`; wachtwoord alleen in het geheugen) of naar een lokale/gedeelde map. Per server stel je de map op de server, de map in het project en uitsluitpatronen in (standaard `.git`, `node_modules`, `.env`). Upload het hele project, een map of bestand via het rechtsklikmenu in de projectboom (*Uploaden naar …* / *Downloaden van …*), het actieve bestand met `Ctrl+Alt+Shift+U`, of automatisch bij opslaan. **Scripts**: de scripts uit `package.json` (npm, pnpm, yarn of bun, aan de hand van het lockbestand) en `composer.json`, plus `install`/`update`, starten in de terminal. **Docker**: containers (ook per compose-project) met starten, stoppen, herstarten, logs en `docker exec`, en `docker compose up/down/build/logs` als er een compose-bestand is. |
| **Claude Code** | Paneel *Claude Code* (`Ctrl+Shift+I`, of *Beeld → Claude Code*): chat met [Claude Code](https://claude.com/claude-code) over het open project. Claude leest en zoekt zelf in het project; antwoorden komen live binnen (Markdown met codekleuring) en elke tool die Claude gebruikt staat in het gesprek, uitklapbaar met de invoer, de uitvoer of een diff van de bewerking. Kies wat Claude zonder te vragen mag: *Plannen*, *Vragen*, *Bestanden bewerken* (standaard) of *Alles toestaan* (ook opdrachten uitvoeren). Wat in de gekozen modus niet mocht, wordt gemeld met een knop om ruimer door te gaan. Gewijzigde bestanden worden in de editor herladen en staan onder het gesprek; daarna worden projectboom en Git bijgewerkt. Selecteer code en kies *Vraag Claude over selectie* (rechtermuisknop) om die mee te sturen; anders gaan het actieve bestand en de cursorregel mee (uit te zetten). Het gesprek loopt door, ook na een herstart (per project), tot *Nieuw gesprek*. Model kiezen (Standaard, Sonnet, Opus, Haiku) en stoppen kan in het paneel. Vereist dat `claude` geïnstalleerd is en dat je één keer bent ingelogd; SuosStorm gebruikt die login. |
| **Spellingcontrole** | Typfouten in commentaar, strings en tekstbestanden (Markdown, platte tekst) krijgen een groene golflijn, zoals in PhpStorm. Woorden in code (`getUserName`) worden in delen nagekeken; URL's, paden, e-mailadressen, afkortingen in hoofdletters en woorden met cijfers worden overgeslagen. `Alt+Enter` op een typfout geeft suggesties en *Toevoegen aan het woordenboek*. Gebruikt de spellingcontrole van het systeem: op Windows de ingebouwde controle (Nederlands en Engels, als die talen geïnstalleerd zijn), op macOS die van macOS, op Linux `hunspell` (`sudo apt install hunspell hunspell-nl hunspell-en-us`). Aan/uit en je eigen woorden staan in *Instellingen*. |
| **Bladwijzers en TODO** | `F11` zet een bladwijzer op de regel (balkje in de kantlijn), `Shift+F11` of `*` in *Overal zoeken* toont ze. Het paneel *TODO* toont alle `TODO`, `FIXME` en `XXX` in het project. |
| **Sessie** | Laatste project, open tabs, venstergrootte en instellingen worden onthouden. Bij afsluiten met niet-opgeslagen werk krijg je eerst een vraag. |
| **Thema's** | *Vice City* (standaard, Miami Vice / GTA VI: neonroze, zonsondergang, synthwave-welkomstscherm met palmbomen), *Neon Nacht* (cyberpunk), *Ocean Drive* (licht) en *Darcula* (klassiek). Kiezen via *Instellingen*, *Beeld → Thema*, `Ctrl+Alt+T` of `suosstorm.exe --thema neon`. |
| **Overig** | Slepen en neerzetten van mappen/bestanden, `suosstorm.exe <map>` vanaf de opdrachtregel, `--version`, zoomen met Ctrl+scrollwiel. Gebruikt JetBrains Mono als die geïnstalleerd is, anders Consolas (Windows), Menlo (macOS) of Ubuntu Mono/DejaVu Sans Mono (Linux). |

## Installeren

Download de nieuwste versie bij [Releases](https://github.com/jmsuos/SuosStorm/releases):

| Systeem | Bestand |
|---|---|
| Windows (installatie) | `SuosStorm-Setup-<versie>.exe`: installeert per gebruiker zonder beheerdersrechten, met Startmenu, optioneel een bureaubladicoon en *Openen met SuosStorm* in de Verkenner |
| Windows (portable) | `SuosStorm-<versie>-portable.exe`: één bestand, overal te starten |
| macOS 11+ (Apple silicon en Intel) | `SuosStorm-<versie>-macos.dmg`: open hem en sleep SuosStorm naar *Programma's*. De app is niet door Apple genotariseerd: open hem de eerste keer met rechtsklik → *Open* |
| Ubuntu 22.04+ / Linux Mint 21+ | `suosstorm_<versie>_amd64.deb` (of `_arm64.deb`): `sudo apt install ./suosstorm_<versie>_amd64.deb` |
| Linux zonder pakket | `suosstorm-<versie>-linux.tar.gz`: uitpakken en `./install.sh` (in `~/.local/bin`, zonder root) |

**Bijwerken** gaat vanuit de app: SuosStorm kijkt eens per dag of er een nieuwe versie is (uit te zetten in *Instellingen*) en toont dan rechtsonder in de statusbalk ⬆. Via *Help → Controleren op updates…* kan het ook direct. De update wordt gedownload, gecontroleerd tegen `SHA256SUMS` (en, als de release ondertekend is, tegen `SHA256SUMS.sig`), op dezelfde manier geïnstalleerd als de huidige versie (setup, portable, .deb via `pkexec`, programma of app) en SuosStorm start opnieuw met hetzelfde project.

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

`Shift+F9` in een `.js`-, `.mjs`-, `.cjs`- of `.ts`-bestand start Node met `--inspect-brk` en koppelt de debugger. Voor een server of ander proces dat al draait: start het met `node --inspect app.js` en klik *Node koppelen* in het Debug-paneel (poort 9229, instelbaar). Gecompileerde code met een source map (`tsc --sourceMap`, esbuild, webpack, …) debug je in de originele bestanden: zet de breakpoints gewoon in je `.ts`-bestand.

### JavaScript debuggen in de browser

*Debug → JavaScript debuggen in de browser…* (of *Browser* in het Debug-paneel) vraagt het adres van je site (bijv. de Vite-server op `http://localhost:5173`) en de *webmap*: de map in het project die de server op `/` serveert (bijv. `public`; alleen nodig voor scripts zonder source map). SuosStorm start Chrome, Edge, Chromium of Brave met een eigen profiel en de debugpoort open. Breakpoints, stappen, variabelen, watches en de console werken zoals bij Node; de sessie blijft staan bij het herladen van de pagina en stopt als je het tabblad of de browser sluit.

### Python debuggen

Installeer eenmalig debugpy: `pip install debugpy`. Daarna start `Shift+F9` in een `.py`-bestand het script met `python -m debugpy --listen … --wait-for-client` in de terminal en koppelt de debugger. Alleen je eigen code wordt doorlopen (*just my code*); bij een onafgevangen exception pauzeert de debugger op die plek.

### Huisstijl

Het logo (`assets/SuosStorm_full.png`) staat op het welkomstscherm en in *Over SuosStorm*, het icoon (`assets/SuosStorm_icon.png`) als icoon van de `.exe`. Op kleine formaten (taakbalk, titelbalk, menubalk, ≤ 40 px) wordt een uitsnede van het gezicht gebruikt, omdat het volledige logo daar onleesbaar is. Toont Windows na het bijwerken nog het oude icoon, ververs dan de icooncache met `ie4uinit.exe -show` of maak een vastgezette taakbalk-snelkoppeling opnieuw aan. `build.rs` schaalt beide afbeeldingen bij het bouwen; vervang de bestanden en bouw opnieuw om de huisstijl aan te passen.

### Bouwen op macOS en Linux

Met Rust geïnstalleerd werkt `cargo build --release` ook op macOS en Linux. De pakketten maak je met `installer/macos/build-app.sh` (universele `.app`, `.dmg` en `.zip`) en `installer/linux/build-linux.sh` (programma's voor amd64 en arm64 en `.deb`-pakketten; voor arm64 is `gcc-aarch64-linux-gnu` nodig).

### Releases via de pipeline

De workflow `.github/workflows/build.yml` draait bij elke push naar `main`, bij elke pull request en bij versietags:

1. **version**: de versie komt uit het bestand `VERSION` (`1.0.0-dev.<run>`), of uit de tag (`v1.0.1` → `1.0.1`).
2. **linux**, **windows**, **macos**: tests en builds per systeem, met een rooktest: het .deb-pakket installeren, starten en verwijderen; de Windows-setup stil installeren, herinstalleren en verwijderen; de macOS-app starten en de `.dmg` koppelen.
3. **release**: verzamelt alle bestanden, maakt `SHA256SUMS` en ondertekent die met het geheim `UPDATE_SIGNING_KEY` (Ed25519) als dat er is. Bij een tag `v*` maakt hij de GitHub-release met alle downloads.

Een release maken:

```bat
git tag v1.0.0
git push origin v1.0.0
```

of maak op GitHub een release aan met een nieuwe tag `v…`. Bij elke andere run staan de builds als download bij de run (*Actions → run → Artifacts*).

**Ondertekenen:** releases worden ondertekend met een Ed25519-sleutel. De privésleutel staat alleen in het repositorygeheim `UPDATE_SIGNING_KEY`; de publieke sleutel staat in `installer/signing-keys.pem` en is ingebouwd in SuosStorm, dat daarom alleen nog ondertekende updates installeert. Een release op een tag zonder dat geheim faalt. Nieuwe sleutel (bijv. als het geheim kwijt is): maak een paar met `openssl genpkey -algorithm ed25519 -out release.pem` en `openssl pkey -in release.pem -pubout`, *voeg* de publieke sleutel toe aan `installer/signing-keys.pem` (de oude laten staan, zodat bestaande installaties de eerste release met de nieuwe sleutel nog vertrouwen — die moet dan nog met de oude sleutel ondertekend zijn, of gebruikers updaten één keer handmatig) en vervang het geheim.

**Let op:** de updater haalt releases op zonder in te loggen. Bij een privérepository ziet hij daarom geen releases; bijwerken vanuit de app werkt dan pas als de repository (of een aparte repository voor de releases) openbaar is.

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
| Extra cursor / kolomselectie | `Alt+klik` / `Alt+slepen` |
| Volgend voorkomen erbij / weg / alle | `Alt+J` / `Alt+Shift+J` / `Ctrl+Alt+Shift+J` |
| Live template of Emmet uitklappen / volgende plek | `Tab` |
| Live template invoegen | `Ctrl+J` |
| Afbeelding zoomen | `Ctrl+=` / `Ctrl+-` / `Ctrl+0`, `Ctrl+scrollwiel` |
| Blok in- / uitklappen | `Ctrl+Shift+-` / `Ctrl+Shift+=` |
| Alles in- / uitklappen | `Ctrl+Alt+-` / `Ctrl+Alt+=` |
| Tab sluiten | `Ctrl+F4` |
| Volgende / vorige tab | `Alt+→` / `Alt+←`, `Ctrl+Tab` |
| Project / structuur / terminal | `Alt+1` / `Alt+7` / `Alt+F12` |
| Uitvoeren / stoppen | `Shift+F10` / `Ctrl+F2` |
| Tests uitvoeren | `Ctrl+Shift+F10` |
| HTTP-verzoek uitvoeren (in .http) | `Ctrl+Enter` |
| SQL uitvoeren (in .sql) / databasepaneel | `Ctrl+Enter` / `Alt+8` |
| Deployment-paneel / bestand uploaden | `Alt+9` / `Ctrl+Alt+Shift+U` |
| Claude Code-paneel | `Ctrl+Shift+I` |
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
  cdp.rs        JavaScript-debugger (Node.js en browser): Chrome DevTools Protocol via WebSocket
  sourcemap.rs  source maps (VLQ), URL's en paden naar lokale bestanden
  dap.rs        Python-debugger: Debug Adapter Protocol (debugpy)
  jsdebug.rs    UI: browser starten, Python debuggen
  fold.rs       code folding: inklapbare blokken per taal
  editorconfig.rs  .editorconfig lezen (inspringing, regeleinden, witruimte)
  history.rs    lokale geschiedenis en regel-diff (ook naast elkaar)
  http.rs       .http-bestanden lezen en verzoeken uitvoeren via curl
  testrun.rs    testframework herkennen, JUnit-XML en cargo-uitvoer lezen
  theme.rs      thema's (alle kleuren) en contrastcontrole
  deco.rs       decoratie: kleurverlopen, synthwave-zonsondergang, neonlijnen
  db.rs         databaseverbindingen (SQLite, MySQL/MariaDB, PostgreSQL) op een eigen draad, SQL splitsen, CSV
  dbui.rs       UI: paneel Database, verbindingsvenster, balk boven .sql-bestanden
  deploy.rs     deployment: SFTP/FTP/map-uploads, npm/Composer-scripts, docker ps
  deployui.rs   UI: paneel Deployment (servers, scripts, Docker), servervenster
  spell.rs      spellingcontrole: woorden uit commentaar/strings, systeemcontrole per platform
  spellui.rs    UI: typfouten zoeken, golflijn, Alt+Enter-suggesties
  update.rs     bijwerken via GitHub Releases: controleren, downloaden, SHA256SUMS en handtekening, vervangen
  updates.rs    UI: venster *Bijwerken* en de ⬆ in de statusbalk
  claude.rs     Claude Code: `claude -p` met stream-json starten, uitvoer ontleden, gesprek bijhouden
  claudeui.rs   UI: paneel Claude Code (gesprek, tools en diffs, modus, model)
  media.rs      afbeeldingen decoderen en SVG tekenen (image, resvg)
  markdown.rs   Markdown-parser voor het voorbeeld
  viewer.rs     UI: afbeeldingsviewer en voorbeeld naast de editor
  multi.rs      meerdere cursors: bewerken, verplaatsen, Alt+J, kolomselectie
  cursors.rs    UI: toetsen en muis voor meerdere cursors
  snippet.rs    live templates: syntaxis, standaardtemplates, invulplekken
  emmet.rs      Emmet-afkortingen voor HTML en CSS
  templates.rs  UI: uitklappen met Tab, invulplekken, venster *Live templates*
  keymap.rs     eigen sneltoetsen en het venster *Sneltoetsen aanpassen*
installer/      Windows-setup (Inno Setup), macOS-app, Linux-pakketten, ondertekensleutels
build.rs        versie (VERSION / SUOS_VERSION) en huisstijl: schaalt assets/SuosStorm_icon.png en _full.png en maakt het .ico
```

## Wat (nog) niet

SuosStorm is een lichte editor en geen volledige PhpStorm. Refactorings zoals verplaatsen of methode extraheren komen alleen van de taalserver (*Refactorings van de taalserver…*); zelf kent SuosStorm alleen hernoemen en variabele extraheren. Het databasevenster toont en bevraagt gegevens, maar heeft (nog) geen bewerkbare tabellen, schema-ontwerper of SSH-tunnel. De debugger ondersteunt PHP (Xdebug), JavaScript/TypeScript (Node.js en Chromium-browsers, met source maps) en Python (debugpy); Firefox, Safari en source maps met secties (`sections`) worden niet ondersteund.
