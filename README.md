<div align="center">

<img src="assets/banner.jpg" alt="SuosStorm: een lichtgewicht, native code-IDE" width="100%">

<br>

# SuosStorm

**Een lichtgewicht, native code-IDE in de geest van PhpStorm.**
<br>
Eén programma van een paar megabyte: geen Java, geen Electron, geen webview. Wel een storm aan functies.

[![Nieuwste release](https://img.shields.io/github/v/release/jmsuos/SuosStorm?label=release&color=ff3d7f&style=for-the-badge)](https://github.com/jmsuos/SuosStorm/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/jmsuos/SuosStorm/total?label=downloads&color=9b6bff&style=for-the-badge)](https://github.com/jmsuos/SuosStorm/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/jmsuos/SuosStorm/build.yml?branch=main&label=build&style=for-the-badge)](https://github.com/jmsuos/SuosStorm/actions/workflows/build.yml)
[![Licentie](https://img.shields.io/badge/licentie-MIT-3cd7ff?style=for-the-badge)](LICENSE)
<br>
![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-121331?style=flat-square&logo=windows11&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-11%2B-121331?style=flat-square&logo=apple&logoColor=white)
![Ubuntu](https://img.shields.io/badge/Ubuntu-22.04%2B-121331?style=flat-square&logo=ubuntu&logoColor=white)
![Linux Mint](https://img.shields.io/badge/Linux%20Mint-21%2B-121331?style=flat-square&logo=linuxmint&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-egui%200.29-121331?style=flat-square&logo=rust&logoColor=white)

### [⬇️ Download de nieuwste versie](https://github.com/jmsuos/SuosStorm/releases/latest)

[Installeren](#-installeren) ·
[Eerste stappen](#-eerste-stappen) ·
[Functies](#-functies) ·
[Wat is er nieuw](#-wat-is-er-nieuw) ·
[Sneltoetsen](#%EF%B8%8F-sneltoetsen) ·
[Zelf bouwen](#%EF%B8%8F-zelf-bouwen)

</div>

---

## ✨ In het kort

<table>
<tr>
<td width="33%" valign="top">

### ⚡ Snel en klein
Start direct, rendert met OpenGL via [egui](https://github.com/emilk/egui) en is één bestand van 6 tot 10 MB. Indexeren, zoeken, Git en taalservers draaien op de achtergrond: de interface wacht nooit.

</td>
<td width="33%" valign="top">

### 🧠 Slim waar het telt
Taalservers voor PHP, JS/TS, HTML, CSS, JSON, Python, XML en Rust: aanvullen, foutcontrole, ga-naar-definitie, hernoemen, quick fixes en refactorings.

</td>
<td width="33%" valign="top">

### 🐞 Debuggen ingebouwd
PHP (Xdebug), JavaScript en TypeScript (Node.js en Chrome/Edge, met source maps) en Python (debugpy), met breakpoints, voorwaarden, watches en hover-waarden.

</td>
</tr>
<tr>
<td valign="top">

### 🌿 Git zonder gedoe
Kantlijnmarkeringen, commit, push en pull, branches, blame, log, stash en een balk om merge-conflicten op te lossen.

</td>
<td valign="top">

### 🧰 Alles bij de hand
Terminal, HTTP-client, testrunner, database, deployment (SFTP/FTP/Docker), spellingcontrole, live templates, Emmet en meerdere cursors.

</td>
<td valign="top">

### 🤖 Claude Code
Chat met Claude Code over je project in een eigen paneel, met live antwoorden, diffs van elke bewerking en vier niveaus van toestemming.

</td>
</tr>
</table>

<p align="center">
  <img src="assets/banner-ide.jpg" alt="SuosStorm: editor, debugger, Git en terminal in één venster" width="100%">
</p>

---

## 🆕 Wat is er nieuw

| Versie | Hoogtepunten |
|---|---|
| **1.4.0** | 🗄️ Databasedrivers zoals in PhpStorm: MySQL/MariaDB, PostgreSQL en nieuw **SQL Server** en **DuckDB** download je met één klik (*Driver downloaden*), gecontroleerd en zonder herstart. SuosStorm zelf wordt daardoor kleiner. |
| **1.3.0** | ⚡ Nieuwe huisstijl: nieuw logo en icoon, het Vice City-thema in stormtinten (storm-indigo, bandana-roze, bliksemcyaan) en een welkomstscherm met onweerswolken en bliksem boven de zonsondergang. 🥚 `/buddy` in het Claude-paneel: je eigen ASCII-maatje naast de invoer. |
| **1.2.0** | 🛡️ Beperkte modus voor onbekende projecten en beveiligingsverbeteringen, updatestatus in *Over SuosStorm*, onderpaneel onthoudt zijn hoogte. |
| **1.1.0** | 🤖 Claude Code-paneel en een rechtermuisknopmenu in de editor. |
| **1.0.0** | 🎉 Eerste release voor Windows, macOS en Linux. |

Alle details staan bij de [releases](https://github.com/jmsuos/SuosStorm/releases).

---

## 📦 Installeren

Download de nieuwste versie bij [**Releases**](https://github.com/jmsuos/SuosStorm/releases):

| Systeem | Bestand | Zo installeer je het |
|---|---|---|
| 🪟 **Windows** (installatie) | `SuosStorm-Setup-<versie>.exe` | Dubbelklik. Installeert per gebruiker zonder beheerdersrechten, met Startmenu, optioneel een bureaubladicoon en *Openen met SuosStorm* in de Verkenner. |
| 🪟 **Windows** (portable) | `SuosStorm-<versie>-portable.exe` | Eén bestand, overal te starten (ook vanaf een USB-stick). |
| 🍎 **macOS 11+** (Apple silicon en Intel) | `SuosStorm-<versie>-macos.dmg` | Open de `.dmg` en sleep SuosStorm naar *Programma's*. De app is niet door Apple genotariseerd: open hem de eerste keer met rechtsklik → *Open*. |
| 🐧 **Ubuntu 22.04+ / Linux Mint 21+** | `suosstorm_<versie>_amd64.deb` (of `_arm64.deb`) | `sudo apt install ./suosstorm_<versie>_amd64.deb` |
| 🐧 **Linux** zonder pakket | `suosstorm-<versie>-linux.tar.gz` | Uitpakken en `./install.sh` (installeert in `~/.local/bin`, zonder root). |

> [!TIP]
> **Bijwerken gaat vanzelf.** SuosStorm kijkt eens per dag of er een nieuwe versie is en toont dan **⬆** rechtsonder in de statusbalk. Via *Help → Controleren op updates…* kan het ook direct. De update wordt gedownload, gecontroleerd tegen `SHA256SUMS` en de handtekening, op dezelfde manier geïnstalleerd als je huidige versie (setup, portable, `.deb` via `pkexec`, programma of app) en SuosStorm start opnieuw met hetzelfde project. Uitzetten kan in *Instellingen*.

---

## 🚀 Eerste stappen

1. **Open een project.** Kies *Bestand → Map openen…* (`Ctrl+Shift+O`), sleep een map in het venster of start vanaf de opdrachtregel met `suosstorm <map>`. Recente projecten staan op het welkomstscherm en onder *Bestand → Recente projecten*.
2. **Zoek een bestand.** Druk twee keer op `Shift` en typ een paar letters van de naam. Fuzzy zoeken: `uctrl` vindt `UserController.php`.
3. **Installeer de taalservers** voor slim aanvullen en foutcontrole: *Instellingen* (`Ctrl+Alt+S`) → *Taalservers* → *Installeren* per server, of in één keer:
   ```bat
   npm install -g intelephense typescript typescript-language-server vscode-langservers-extracted pyright
   ```
   Klik daarna op *Herstarten*. Een server die niet geïnstalleerd is wordt gewoon overgeslagen.
4. **Zoek een actie.** Weet je niet waar iets zit? `Ctrl+Shift+A` doorzoekt alle acties, en `F1` toont alle sneltoetsen.
5. **Kies je thema.** `Ctrl+Alt+T` wisselt tussen de vier thema's.

> [!NOTE]
> Je laatste project, open tabbladen, venstergrootte en instellingen worden onthouden (en elke 20 seconden automatisch bewaard). Sluit je af met niet-opgeslagen werk, dan vraagt SuosStorm eerst wat er moet gebeuren.

---

## 🧭 Functies

<details open>
<summary><b>Inhoud van dit hoofdstuk</b></summary>

- [Projectboom](#-projectboom)
- [Editor](#%EF%B8%8F-editor)
- [Meerdere cursors](#-meerdere-cursors)
- [Live templates en Emmet](#-live-templates-en-emmet)
- [Code folding](#-code-folding)
- [Navigeren en Overal zoeken](#-navigeren-en-overal-zoeken)
- [Zoeken en vervangen](#-zoeken-en-vervangen)
- [Taalservers (LSP)](#-taalservers-lsp)
- [Hernoemen, opmaken en refactoren](#%EF%B8%8F-hernoemen-opmaken-en-refactoren)
- [Foutcontrole en spelling](#-foutcontrole-en-spelling)
- [Git](#-git)
- [Debugger](#-debugger)
- [Terminal en uitvoeren](#-terminal-en-uitvoeren)
- [Tests](#-tests)
- [HTTP-client](#-http-client)
- [Database](#%EF%B8%8F-database)
- [Deployment, scripts en Docker](#-deployment-scripts-en-docker)
- [Claude Code](#-claude-code)
- [Afbeeldingen en voorbeelden](#%EF%B8%8F-afbeeldingen-en-voorbeelden)
- [Naast elkaar en vergelijken](#-naast-elkaar-en-vergelijken)
- [Lokale geschiedenis, bladwijzers en TODO](#-lokale-geschiedenis-bladwijzers-en-todo)
- [Instellingen per project](#%EF%B8%8F-instellingen-per-project)
- [Sneltoetsen aanpassen](#%EF%B8%8F-sneltoetsen-aanpassen)
- [Thema's](#-themas)

</details>

### 📁 Projectboom

De boom links (`Alt+1`) toont je project. Gewijzigde bestanden krijgen hun Git-kleur.

- **Rechtsklik** op een bestand of map voor: nieuw bestand of nieuwe map, hernoemen, verwijderen, pad kopiëren, tonen in de Verkenner/Finder, *Terminal hier openen*, en (als je servers hebt ingesteld) *Uploaden naar …* / *Downloaden van …*.
- **Slepen en neerzetten**: sleep bestanden of mappen vanuit de Verkenner op het venster om ze te openen.
- **Gedimd** zijn `vendor`, `node_modules` en dergelijke, plus alles wat `.gitignore` uitsluit (ook geneste `.gitignore`-bestanden en `.git/info/exclude`). Die bestanden worden niet geïndexeerd en niet doorzocht, zodat zoeken snel blijft.
- *Beeld → Project vernieuwen* leest de boom opnieuw in als er buiten SuosStorm veel veranderd is.

### ✏️ Editor

Alles wat je van een moderne editor verwacht, met PhpStorm-sneltoetsen:

| Wat | Hoe |
|---|---|
| Regel dupliceren / verwijderen | `Ctrl+D` / `Ctrl+Y` |
| Regel omhoog / omlaag verplaatsen | `Alt+Shift+↑` / `Alt+Shift+↓` |
| Selectie stapsgewijs uitbreiden / verkleinen | `Ctrl+W` / `Ctrl+Shift+W` (woord → string → haakjes → blok → …) |
| Commentaar aan/uit | `Ctrl+/` |
| Inspringen / terug | `Tab` / `Shift+Tab` (ook op een selectie) |
| Lettergrootte | `Ctrl+=` / `Ctrl+-` / `Ctrl+0`, of `Ctrl+scrollwiel` |

- **Haakjes en quotes** sluiten automatisch. Typ je `(` of `"` met een selectie, dan komt die er netjes tussen.
- **Enter** springt slim in, passend bij de regel erboven en openstaande haakjes.
- **Regeleinden en BOM** blijven zoals ze waren: een CRLF-bestand blijft CRLF.
- **Codering**: bestanden die geen geldige UTF-8 zijn, opent SuosStorm als Windows-1252 en slaat ze ook zo op. Klik op de codering in de statusbalk om een bestand om te zetten naar UTF-8 (met of zonder BOM) of Windows-1252.
- **Gewijzigd buiten SuosStorm?** Dan wordt het bestand automatisch herladen. Heb je zelf nog niet-opgeslagen wijzigingen, dan krijg je eerst een vraag.
- **Lettertype**: JetBrains Mono als die geïnstalleerd is, anders Consolas (Windows), Menlo (macOS) of Ubuntu Mono/DejaVu Sans Mono (Linux).

**Syntax highlighting** (eigen highlighter, zonder dependencies) voor PHP (ook gemengd met HTML), JavaScript, TypeScript, HTML/Vue/Twig (met `<script>`/`<style>`), CSS/SCSS, Rust, Python, JSON, SQL, Markdown, YAML, TOML/INI, Shell/Batch/Dockerfile en de C-familie (C/C++/Java/C#/Go/Kotlin).

### 🖱️ Meerdere cursors

Bewerk meerdere plekken tegelijk:

1. **`Alt+klik`** zet een extra cursor; **`Alt+slepen`** maakt een kolomselectie.
2. **`Alt+J`** selecteert het woord onder de cursor; druk nog eens voor het volgende voorkomen. **`Alt+Shift+J`** haalt het laatste weer weg, **`Ctrl+Alt+Shift+J`** pakt ze allemaal.
3. Typ gewoon: typen, Backspace/Delete, Enter, Tab, pijltjes, Home/End, knippen, kopiëren en plakken werken bij elke cursor.
4. **`Esc`** of een gewone klik gaat terug naar één cursor.

> [!TIP]
> Plak je evenveel regels als er cursors zijn, dan krijgt elke cursor zijn eigen regel. Handig om een lijstje waarden over meerdere regels te verdelen.

### 🧩 Live templates en Emmet

Typ een afkorting en druk op **`Tab`**:

| Taal | Afkortingen |
|---|---|
| PHP | `fore`, `forek`, `pubf`, `con`, `try` |
| JavaScript / TypeScript | `log`, `fn`, `for`, `fof` |
| Python | `def`, `main` |
| Rust | `test`, `pln` |

Na het uitklappen springt `Tab` langs de invulplekken. Een plek die vaker voorkomt (zoals `i` in `for`) vul je in één keer in, want alle voorkomens krijgen een cursor.

- `Ctrl+J` toont de templates voor de huidige taal; ze staan ook in de aanvullijst.
- **Eigen templates** maak je in *Bestand → Live templates…*. In de tekst gebruik je `${naam}` of `${naam:standaard}` voor een invulplek, `${END}` voor de plek waar de cursor eindigt, en een tab aan het begin van een regel voor één inspringing.

**Emmet** werkt in HTML (en in PHP-bestanden buiten `<?php ?>`) en CSS:

```text
!                    → volledig HTML5-skelet
ul>li.item$*3        → <ul> met drie genummerde <li class="item1..3">
a[href=/]{Home}      → <a href="/">Home</a>
(dt+dd)*2            → twee dt/dd-paren
m10-20  w100p  df  posa  jcsb  c#f      (CSS)
```

### 📂 Code folding

- Klik op de **pijltjes in de kantlijn** om een blok in of uit te klappen.
- `Ctrl+Shift+-` / `Ctrl+Shift+=` klapt het blok bij de cursor in of uit; `Ctrl+Alt+-` / `Ctrl+Alt+=` doet dat voor het hele bestand.
- Werkt op accolades, HTML-tags, commentaarblokken, inspringing (Python/YAML) en Markdown-koppen. Zet je de cursor in een ingeklapt blok, dan klapt het vanzelf uit.

### 🔎 Navigeren en Overal zoeken

**`Shift Shift`** (of `Ctrl+N`) opent *Overal zoeken*. Met een teken vooraan kies je wat je zoekt:

| Typ | Zoekt |
|---|---|
| `naam` | Bestanden in het project (fuzzy) |
| `>actie` | Acties en commando's (ook via `Ctrl+Shift+A`) |
| `@naam` | Symbolen in het huidige bestand |
| `#naam` | Symbolen in het hele project, via de taalserver (ook `Ctrl+Alt+Shift+N`) |
| `*` | Bladwijzers |
| `:12` of `:12:5` | Ga naar regel (en kolom) |

Verder:

- **`Ctrl+E`** — recente bestanden. **`Ctrl+G`** — ga naar regel. **`Alt+→` / `Alt+←`** of `Ctrl+Tab` — volgend/vorig tabblad.
- **Structuur** (`Alt+7` als paneel, `Ctrl+F12` als popup): klassen, interfaces, traits, enums, functies en methodes (PHP/JS/TS/Rust/Python/C), CSS-selectors en Markdown-koppen. Klik om te springen.

### 🔍 Zoeken en vervangen

| Waar | Zoeken | Vervangen |
|---|---|---|
| In het bestand | `Ctrl+F` | `Ctrl+R` |
| In het hele project | `Ctrl+Shift+F` | `Ctrl+Shift+R` |

In de zoekbalk zet je opties aan met de knoppen:

- **`Aa`** hoofdlettergevoelig
- **`W`** alleen hele woorden
- **`.*`** reguliere expressie — gebruik `$1`, `$2` in de vervangtekst voor gevangen groepen

Overeenkomsten worden live gemarkeerd. Resultaten in het project verschijnen in het onderste paneel; klik om naar de regel te gaan.

### 🧠 Taalservers (LSP)

Met een taalserver wordt de editor slim. Ondersteund: **PHP** (Intelephense), **JavaScript/TypeScript**, **HTML/XHTML**, **CSS/SCSS/Less**, **JSON**, **Python** (Pyright), **XML** (LemMinX) en **Rust** (rust-analyzer). Installeren en instellen gaat via *Instellingen → Taalservers*; per server kun je ook een eigen opdracht opgeven.

| Functie | Hoe |
|---|---|
| Aanvullen | Automatisch tijdens typen (ook na `->`, `::` en `.`) of met `Ctrl+Spatie`. Methodes, klassen, functies en auto-import, aangevuld met woorden uit het document en taal-keywords. |
| Foutcontrole | Golflijnen in de tekst, markeringen in de kantlijn en het paneel *Problemen* (`Alt+6`). `F2` / `Shift+F2` springt naar het volgende/vorige probleem. |
| Documentatie | Beweeg de muis over een symbool, of `Ctrl+Q`. |
| Ga naar definitie | `Ctrl+B` of `Ctrl+klik`. |
| Ga naar implementatie | `Ctrl+Alt+B`. |
| Gebruik zoeken | `Alt+F7`. Zonder server zoekt SuosStorm tekstueel op het hele woord. |
| Parameterinfo | Verschijnt vanzelf na `(` en `,`, of met `Ctrl+P`. |
| Quick fixes | `Alt+Enter` op een fout of symbool. |
| Markeren | Het symbool onder de cursor wordt overal in het bestand gemarkeerd. |

> [!NOTE]
> Hernoemen in PHP is een functie van Intelephense Premium; vul je licentiesleutel in bij *Instellingen*. Werkt een server niet goed, kies dan *Beeld → Taalservers herstarten*.

### 🛠️ Hernoemen, opmaken en refactoren

- **Hernoemen** — `Shift+F6` op een symbool. Via de taalserver in alle bestanden (open tabs in de editor, de rest op schijf, met behoud van regeleinden). Zonder taalserver binnen het huidige bestand, buiten strings en commentaar.
- **Code opmaken** — `Ctrl+Alt+L` voor het hele bestand, of alleen de selectie. Zet *opmaken bij opslaan* aan in *Instellingen*. Zonder formatter wordt alleen de witruimte opgeschoond.
- **Variabele extraheren** — selecteer een expressie en druk `Ctrl+Alt+V`. De selectie wordt een variabele op de regel erboven en je typt meteen de naam (PHP, JavaScript, TypeScript, Python en Rust).
- **Refactorings van de taalserver** — `Ctrl+Alt+Shift+T` op een selectie, bijvoorbeeld *functie extraheren* bij TypeScript.

Alles staat ook onder *Bewerken → Refactoren*.

### 🩺 Foutcontrole en spelling

**Zonder server** controleert SuosStorm zelf:

- **XML/XHTML/SVG**: well-formedness, entiteiten en attributen (fouten).
- **HTML**: niet-gesloten of verkeerd geneste tags en dubbele attributen (waarschuwingen, bewust mild: void-elementen en optionele eindtags zijn prima).

**Spellingcontrole**: typfouten in commentaar, strings en tekstbestanden (Markdown, platte tekst) krijgen een groene golflijn.

1. Zet de cursor op een woord met een golflijn en druk **`Alt+Enter`**.
2. Kies een suggestie, of *Toevoegen aan het woordenboek*.

Woorden in code (`getUserName`) worden in delen nagekeken; URL's, paden, e-mailadressen, afkortingen in hoofdletters en woorden met cijfers worden overgeslagen. SuosStorm gebruikt de spellingcontrole van het systeem:

| Systeem | Controle |
|---|---|
| Windows | Ingebouwd (Nederlands en Engels, als die talen geïnstalleerd zijn) |
| macOS | De spellingcontrole van macOS |
| Linux | `hunspell` — `sudo apt install hunspell hunspell-nl hunspell-en-us` |

Aan/uit en je eigen woordenlijst staan in *Instellingen*.

### 🌿 Git

Open het Git-paneel met **`Alt+0`**. Heeft het project nog geen repository, kies dan *Git → Repository aanmaken*.

| Taak | Hoe |
|---|---|
| Wijzigingen zien | Gekleurde bestanden in de boom en markeringen in de kantlijn (toegevoegd, gewijzigd, verwijderd). Het paneel toont de verschillen per bestand. |
| Committen | `Ctrl+K`: vink bestanden aan, typ een bericht en kies *Commit* of *Commit en push*. |
| Push / pull | `Ctrl+Shift+K` / `Ctrl+T`. |
| Terugdraaien | Rechtsklik op een bestand in het Git-paneel. |
| Branches | Klik op de branchnaam in de statusbalk om te wisselen of een nieuwe aan te maken. |
| Blame | *Git → Annotaties* zet `git blame` in de kantlijn, ook voor nog niet opgeslagen regels. Klik op een regel om de commit te zien. |
| Geschiedenis | Tab *Log* in het Git-paneel: de geschiedenis van het project, of via *Git → Geschiedenis van dit bestand* van één bestand, met de wijzigingen per commit. |
| Stash | Tab *Stash*: wijzigingen opzijzetten en later terugzetten. |
| Merge-conflicten | Boven de editor verschijnt een balk om per conflict *de eigen*, *de binnenkomende* of *beide* versies te houden. Een lopende merge of rebase breek je daar ook af. |

### 🐞 Debugger

Eén debugpaneel (`Alt+5`) voor PHP, JavaScript/TypeScript en Python.

**De basis**

1. Zet een **breakpoint**: klik in de kantlijn of druk `Ctrl+F8`.
2. Start met **`Shift+F9`** (*Huidig bestand debuggen*) in een `.php`-, `.js`-, `.ts`- of `.py`-bestand.
3. Bij een pauze zie je de **call stack**, de **variabelen** (uitklapbaar) en je **watches**. Beweeg de muis over een variabele in de code om de waarde te zien; in het paneel kun je ook expressies evalueren.
4. Stap verder:

| Actie | Toets |
|---|---|
| Stap in / over / uit | `F7` / `F8` / `Shift+F8` |
| Hervatten | `F9` |
| Stoppen | `Ctrl+F2` |

**Voorwaardelijke breakpoints** — `Ctrl+Shift+F8` of rechtsklik op een breakpoint: stel een voorwaarde in (bijv. `$id == 42`) of laat hem pas *vanaf de n-de keer* pauzeren. *Uitvoeren → Breakpoints bekijken…* toont ze allemaal.

<details>
<summary><b>🐘 PHP met Xdebug</b></summary>

Installeer PHP met de Xdebug-extensie (zie de [Xdebug-wizard](https://xdebug.org/wizard)) en zet in `php.ini`:

```ini
zend_extension=xdebug
xdebug.mode=debug
xdebug.client_port=9003
xdebug.start_with_request=trigger
```

- **Een script**: `Shift+F9` debugt het huidige bestand direct.
- **Een webpagina**: klik *Luisteren* in het Debug-paneel en open de pagina met `?XDEBUG_TRIGGER=1`.
- **Docker of een VM**: zet in `php.ini` `xdebug.client_host=host.docker.internal`, vink in *Instellingen → Debugger* **Ook van buitenaf** aan (standaard luistert SuosStorm alleen op `127.0.0.1`, poort 9003) en stel daar een **padkoppeling** in, bijvoorbeeld `/var/www/html` ↔ je projectmap.

Controleer de installatie met `SUOS_PHP=php cargo test real_xdebug -- --ignored`.

</details>

<details>
<summary><b>🟩 JavaScript en TypeScript met Node.js</b></summary>

- `Shift+F9` in een `.js`-, `.mjs`-, `.cjs`- of `.ts`-bestand start Node met `--inspect-brk` en koppelt de debugger. TypeScript draait met Node's eigen type stripping (Node 22.18+).
- **Draait je proces al?** Start het met `node --inspect app.js` en klik *Node koppelen* in het Debug-paneel (poort 9229, instelbaar).
- **Gecompileerde code** met een source map (`tsc --sourceMap`, esbuild, webpack, …) debug je in de originele bestanden: zet de breakpoints gewoon in je `.ts`-bestand.

</details>

<details>
<summary><b>🌐 JavaScript in de browser (Chrome, Edge, Chromium, Brave)</b></summary>

1. Kies *Uitvoeren → JavaScript debuggen in de browser…* (of *Browser* in het Debug-paneel).
2. Vul het adres van je site in, bijvoorbeeld de Vite-server op `http://localhost:5173`.
3. Vul eventueel de **webmap** in: de map in het project die de server op `/` serveert (bijv. `public`). Alleen nodig voor scripts zonder source map.

SuosStorm start de browser met een eigen profiel en de debugpoort open. Breakpoints, stappen, variabelen, watches en de console werken zoals bij Node. Source maps worden gevolgd, dus breakpoints en de stack staan in je originele bestanden (TypeScript, gebundelde code van Vite/webpack/esbuild, Vue). De sessie blijft staan als je de pagina herlaadt en stopt als je het tabblad of de browser sluit.

</details>

<details>
<summary><b>🐍 Python met debugpy</b></summary>

Installeer eenmalig debugpy:

```bat
pip install debugpy
```

Daarna start `Shift+F9` in een `.py`-bestand het script met `python -m debugpy --listen … --wait-for-client` in de terminal en koppelt de debugger. Alleen je eigen code wordt doorlopen (*just my code*); bij een onafgevangen exception pauzeert de debugger op die plek.

</details>

### 💻 Terminal en uitvoeren

**Terminal** (`Alt+F12`):

- Meerdere tabbladen via **`+`**, elk met **cmd**, **Windows PowerShell** of **PowerShell 7** (de standaard kies je in *Instellingen*).
- Geschiedenis met `↑`/`↓`, `cd`, stoppen, kopiëren en ANSI-kleuren.
- Draait er een proces, dan gaat wat je typt naar dat proces. Vragen zoals die van `npm init` werken dus gewoon, en voortgangsbalken worden live bijgewerkt.

> [!WARNING]
> Het is geen echte console: programma's die rechtstreeks van de console lezen (wachtwoordvragen, volledige-schermprogramma's zoals `vim`) werken niet.

**Uitvoeren** (`Shift+F10` of **▶ Uitvoeren** rechtsboven) draait het huidige bestand met het juiste programma: `php`, `node`, `python`, `cargo`, `go`, `.bat`, `.ps1` of een `.html` in de browser. `Ctrl+F2` stopt het. *Uitvoeren → PHP-ontwikkelserver starten* start `php -S localhost:8000` in je project.

### 🧪 Tests

1. Druk **`Ctrl+Shift+F10`** (*Uitvoeren → Tests uitvoeren*).
2. SuosStorm herkent zelf **PHPUnit**, **pytest**, **Vitest**, **`cargo test`** en **`npm test`** en draait ze in de terminal.
3. Het paneel *Tests* toont de resultaten: mislukte tests bovenaan met hun melding. Dubbelklik om de test te openen, of draai één test opnieuw.

### 📡 HTTP-client

Maak een bestand met de extensie `.http` en schrijf je verzoeken:

```http
@basis = https://api.example.com
@token = geheim

### Alle gebruikers
GET {{basis}}/users
Authorization: Bearer {{token}}

### Nieuwe gebruiker
POST {{basis}}/users
Content-Type: application/json

{ "naam": "Ada" }
```

Zet de cursor in een verzoek en druk **`Ctrl+Enter`** (of klik **▶ Uitvoeren** boven de editor). Het verzoek gaat via `curl`; het paneel *HTTP* toont de status, de tijd, de headers en de body (JSON netjes ingesprongen).

### 🗄️ Database

Open het paneel met **`Alt+8`**.

1. **Verbinding toevoegen**: kies **MySQL/MariaDB**, **PostgreSQL**, **SQL Server** (alle drie optioneel met TLS), **SQLite** of **DuckDB** (een `.duckdb`-bestand, of leeg voor een database in het geheugen; handig voor `SELECT * FROM 'data.csv'`) en vul de gegevens in. Het wachtwoord wordt niet opgeslagen; SuosStorm vraagt het één keer per sessie.
2. **Bladeren**: het paneel toont tabellen, views en kolommen (type, `not null`, primaire sleutel). **Dubbelklik** op een tabel om de inhoud te zien.
3. **SQL uitvoeren**: kies in een `.sql`-bestand de verbinding in de balk boven de editor en druk **`Ctrl+Enter`**. Zonder selectie draait de opdracht onder de cursor; met een selectie alle opdrachten daarin, na elkaar (bij een fout stopt het).
4. **Resultaten**: een tabel met de eerste 1000 rijen, `NULL` apart gemarkeerd. Klik een cel en `Ctrl+C`, kopieer als tab-gescheiden tekst of sla op als CSV.

Aanvullen in `.sql`-bestanden kent de tabel- en kolomnamen van de actieve verbinding.

> [!NOTE]
> **Drivers, zoals in PhpStorm.** SQLite is ingebouwd. De drivers voor MySQL/MariaDB, PostgreSQL, SQL Server en DuckDB zijn losse programma's, zodat SuosStorm zelf klein blijft. De eerste keer dat je zo'n verbinding maakt, klik je op **⬇ Driver downloaden**. SuosStorm haalt de driver dan van GitHub (release `drivers-v1`), controleert hem net als een update (SHA256SUMS en handtekening) en gebruikt hem meteen, zonder herstart.
>
> Zonder internet kun je de driver ook zelf naast `SuosStorm.exe` zetten (bijv. `suosstorm-db-mysql.exe`). Zelf bouwen gaat met `cargo build --release -p suosstorm-db-mysql -p suosstorm-db-postgres -p suosstorm-db-mssql -p suosstorm-db-duckdb`.

### 🚚 Deployment, scripts en Docker

Open het paneel met **`Alt+9`**. Het heeft drie tabbladen.

**Servers**

1. Voeg een server toe: **SFTP** (via OpenSSH `sftp`; inloggen met je SSH-sleutel of ssh-agent), **FTP/FTPS** (via `curl`; het wachtwoord blijft alleen in het geheugen) of een **lokale/gedeelde map**.
2. Stel de map op de server, de map in het project en uitsluitpatronen in (standaard `.git`, `node_modules`, `.env`).
3. Upload:
   - het hele project, een map of een bestand via **rechtsklik in de projectboom** → *Uploaden naar …* (of *Downloaden van …*);
   - het actieve bestand met **`Ctrl+Alt+Shift+U`**;
   - of **automatisch bij opslaan** (vinkje per server).

**Scripts** — de scripts uit `package.json` (npm, pnpm, yarn of bun, gekozen aan de hand van het lockbestand) en `composer.json`, plus `install`/`update`. Eén klik start ze in de terminal.

**Docker** — je containers (ook gegroepeerd per compose-project) met starten, stoppen, herstarten, logs en `docker exec`. Is er een compose-bestand, dan ook `docker compose up/down/build/logs`.

### 🤖 Claude Code

Chat met [Claude Code](https://claude.com/claude-code) over je project, rechts in een eigen paneel.

1. Installeer `claude` en log één keer in vanuit een terminal; SuosStorm gebruikt die login.
2. Open het paneel met **`Ctrl+Shift+I`** (of *Beeld → Claude Code*).
3. Stel je vraag. Claude leest en zoekt zelf in het project. Antwoorden komen live binnen (Markdown met codekleuring) en elke tool die Claude gebruikt staat in het gesprek, uitklapbaar met de invoer, de uitvoer of een diff van de bewerking.

**Toestemming** — kies wat Claude zonder te vragen mag:

| Modus | Claude mag |
|---|---|
| *Plannen* | Alleen lezen en een plan maken, niets wijzigen |
| *Vragen* | Lezen; wijzigingen worden geweigerd en gemeld |
| *Bestanden bewerken* (standaard) | Lezen en bestanden aanpassen |
| *Alles toestaan* | Ook opdrachten uitvoeren |

Wat in de gekozen modus niet mocht, wordt gemeld met een knop om met een ruimere modus door te gaan.

- **Code meesturen**: selecteer code, rechtsklik en kies *Vraag Claude over selectie*. Zonder selectie gaan het actieve bestand en de cursorregel mee (uit te zetten).
- **Wijzigingen**: bestanden die Claude aanpast worden in de editor herladen en staan onder het gesprek; daarna worden projectboom en Git bijgewerkt.
- **`/buddy`**: typ `/buddy` in de invoer en er komt een klein ASCII-maatje uit het ei, net als de companion van Claude Code. Soort, zeldzaamheid, hoed en stats volgen uit je Claude-account (dus hetzelfde maatje als in Claude Code); een model bedenkt naam en persoonlijkheid. Het zit naast de invoer, reageert na elke beurt soms in een tekstballon en antwoordt als je het bij naam aanspreekt. `/buddy pet` aaien (of klik erop), `/buddy off` / `/buddy on` stil of terug.
- **Gesprek**: loopt door, ook na een herstart (per project), tot je *Nieuw gesprek* kiest. Model kiezen (Standaard, Sonnet, Opus, Haiku) en stoppen kan in het paneel.

### 🖼️ Afbeeldingen en voorbeelden

**Afbeeldingen** (PNG, JPG, GIF, WebP, BMP, ICO) openen in een eigen tabblad op een ruitjesachtergrond:

- Passend in het venster of op ware grootte (**`1:1`**).
- Zoomen met `+`/`−`, `Ctrl+=` / `Ctrl+-` / `Ctrl+0` of `Ctrl+scrollwiel`.
- Afmetingen, formaat en bestandsgrootte staan in de werkbalk en statusbalk.

**Markdown en SVG** openen met de editor links en een **live voorbeeld** rechts. Boven de editor kies je *Editor*, *Editor en voorbeeld* of *Voorbeeld*.

- **Markdown**: koppen, opmaak, lijsten en taaklijsten, citaten, codeblokken met kleuren, tabellen, lokale afbeeldingen en links (webadressen in de browser, andere bestanden in de editor).
- **SVG**: getekend op schermresolutie, met zoomen. Bij een fout blijft het laatste goede beeld staan, met de melding erboven.

### 🪟 Naast elkaar en vergelijken

- **Editor naast elkaar**: *Beeld → Editor naast elkaar*, of *Naast elkaar openen* in het rechtsklikmenu van een tabblad. Klik in het andere vak om daar verder te werken.
- **Vergelijken** (twee teksten naast elkaar, wijzigingen gemarkeerd):
  - *Naast elkaar vergelijken* in het Git-paneel: HEAD ↔ huidige versie;
  - *Naast elkaar* in de lokale geschiedenis;
  - *Bestand → Vergelijken met bestand…* voor twee willekeurige bestanden.

### 🕓 Lokale geschiedenis, bladwijzers en TODO

- **Lokale geschiedenis** — bij elk opslaan bewaart SuosStorm een versie (maximaal 50 per bestand, tot 2 MB), los van Git. *Bestand → Lokale geschiedenis…* toont per versie het verschil met de huidige tekst; met één klik zet je een versie terug.
- **Bladwijzers** — `F11` zet een bladwijzer op de regel (balkje in de kantlijn). `Shift+F11`, of `*` in *Overal zoeken*, toont ze allemaal.
- **TODO** — *Beeld → TODO* toont alle `TODO`, `FIXME` en `XXX` in het project. Klik om ernaartoe te springen.

### ⚙️ Instellingen per project

SuosStorm leest **`.editorconfig`**: `indent_style`, `indent_size`/`tab_width`, `end_of_line` (voor nieuwe bestanden), `insert_final_newline` en `trim_trailing_whitespace`. Daarnaast stel je in *Instellingen* per taal de inspringing in. De volgorde is: `.editorconfig` → instelling per taal → algemene instelling.

### ⌨️ Sneltoetsen aanpassen

1. Open *Bestand → Sneltoetsen aanpassen…* (of de knop in *Instellingen*).
2. Klik bij een actie op de toets en druk de nieuwe combinatie, of haal de toets weg of zet hem terug.
3. Dubbel gebruikte toetsen worden gemeld. De oude toets van een aangepaste actie doet daarna niets meer.

Menu's, *Overal zoeken* en `F1` tonen altijd je eigen toetsen.

### 🎨 Thema's

| Thema | Sfeer |
|---|---|
| 🌴 **Vice City** (standaard) | Miami Vice in de storm: storm-indigo, neonroze, bliksemcyaan en een synthwave-welkomstscherm met zonsondergang, palmbomen, onweerswolken en bliksem |
| 🌃 **Neon Nacht** | Cyberpunk |
| ☀️ **Ocean Drive** | Licht |
| 🌑 **Darcula** | Klassiek donker |

Kies via *Instellingen*, *Beeld → Thema*, `Ctrl+Alt+T` (volgend thema) of start met `suosstorm --thema neon`.

---

## ⌨️ Sneltoetsen

PhpStorm-stijl. `F1` toont ze ook in de app, inclusief je eigen aanpassingen.

<details open>
<summary><b>Bestanden en navigeren</b></summary>

| Actie | Toets |
|---|---|
| Nieuw bestand / bestand openen / map openen | `Ctrl+Alt+N` / `Ctrl+O` / `Ctrl+Shift+O` |
| Opslaan / alles opslaan | `Ctrl+S` / `Ctrl+Shift+S` |
| Tab sluiten | `Ctrl+F4` |
| Volgende / vorige tab | `Alt+→` / `Alt+←`, `Ctrl+Tab` |
| Overal zoeken | `Shift Shift`, `Ctrl+N` |
| Actie zoeken | `Ctrl+Shift+A` |
| Bestandsstructuur | `Ctrl+F12` |
| Recente bestanden | `Ctrl+E` |
| Symbool in project | `Ctrl+Alt+Shift+N` |
| Ga naar regel | `Ctrl+G` |
| Bladwijzer / bladwijzers tonen | `F11` / `Shift+F11` |

</details>

<details open>
<summary><b>Bewerken</b></summary>

| Actie | Toets |
|---|---|
| Zoeken / vervangen | `Ctrl+F` / `Ctrl+R` |
| Zoeken / vervangen in project | `Ctrl+Shift+F` / `Ctrl+Shift+R` |
| Regel dupliceren / verwijderen | `Ctrl+D` / `Ctrl+Y` |
| Regel omhoog / omlaag | `Alt+Shift+↑` / `Alt+Shift+↓` |
| Selectie uitbreiden / verkleinen | `Ctrl+W` / `Ctrl+Shift+W` |
| Commentaar | `Ctrl+/` |
| Aanvullen | `Ctrl+Spatie` |
| Extra cursor / kolomselectie | `Alt+klik` / `Alt+slepen` |
| Volgend voorkomen erbij / weg / alle | `Alt+J` / `Alt+Shift+J` / `Ctrl+Alt+Shift+J` |
| Live template of Emmet uitklappen / volgende plek | `Tab` |
| Live template invoegen | `Ctrl+J` |
| Blok in- / uitklappen | `Ctrl+Shift+-` / `Ctrl+Shift+=` |
| Alles in- / uitklappen | `Ctrl+Alt+-` / `Ctrl+Alt+=` |
| Lettertype groter / kleiner / herstellen | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |

</details>

<details open>
<summary><b>Code-intelligentie en refactoren</b></summary>

| Actie | Toets |
|---|---|
| Ga naar definitie | `Ctrl+B`, `Ctrl+klik` |
| Ga naar implementatie | `Ctrl+Alt+B` |
| Gebruik zoeken | `Alt+F7` |
| Parameterinfo | `Ctrl+P` |
| Quick fixes en acties | `Alt+Enter` |
| Snelle documentatie | `Ctrl+Q` |
| Volgend / vorig probleem | `F2` / `Shift+F2` |
| Hernoemen / code opmaken | `Shift+F6` / `Ctrl+Alt+L` |
| Variabele extraheren / refactorings | `Ctrl+Alt+V` / `Ctrl+Alt+Shift+T` |

</details>

<details open>
<summary><b>Uitvoeren, debuggen en tools</b></summary>

| Actie | Toets |
|---|---|
| Uitvoeren / stoppen | `Shift+F10` / `Ctrl+F2` |
| Tests uitvoeren | `Ctrl+Shift+F10` |
| Debuggen / breakpoint | `Shift+F9` / `Ctrl+F8` |
| Breakpoint-voorwaarde | `Ctrl+Shift+F8` |
| Stap in / over / uit | `F7` / `F8` / `Shift+F8` |
| Hervatten / stoppen | `F9` / `Ctrl+F2` |
| HTTP-verzoek (in `.http`) / SQL (in `.sql`) | `Ctrl+Enter` |
| Commit / push / pull | `Ctrl+K` / `Ctrl+Shift+K` / `Ctrl+T` |
| Bestand uploaden naar server | `Ctrl+Alt+Shift+U` |
| Afbeelding zoomen | `Ctrl+=` / `Ctrl+-` / `Ctrl+0`, `Ctrl+scrollwiel` |

</details>

<details open>
<summary><b>Panelen en vensters</b></summary>

| Paneel | Toets |
|---|---|
| Project / structuur / terminal | `Alt+1` / `Alt+7` / `Alt+F12` |
| Debug / problemen / Git | `Alt+5` / `Alt+6` / `Alt+0` |
| Database / deployment | `Alt+8` / `Alt+9` |
| Claude Code | `Ctrl+Shift+I` |
| Volgend thema | `Ctrl+Alt+T` |
| Instellingen | `Ctrl+Alt+S` |
| Alle sneltoetsen | `F1` |

</details>

---

## 🛠️ Zelf bouwen

### Op Windows

1. Installeer Rust via <https://rustup.rs> en kies de standaard (MSVC) toolchain. De installer biedt de *Visual Studio C++ Build Tools* aan als die ontbreken; die zijn nodig.
2. Bouw in deze map:
   ```bat
   build.bat
   ```
   of `cargo build --release`.
3. Het programma staat in `target\release\suosstorm.exe` (6 tot 10 MB, zonder verdere afhankelijkheden). Kopieer het waar je wilt.

De eerste build downloadt de dependencies en duurt een paar minuten; daarna gaat het snel.

### Op macOS en Linux

Met Rust geïnstalleerd werkt `cargo build --release` ook daar. De pakketten maak je met:

- `installer/macos/build-app.sh` — universele `.app`, `.dmg` en `.zip`;
- `installer/linux/build-linux.sh` — programma's voor amd64 en arm64 en `.deb`-pakketten (voor arm64 is `gcc-aarch64-linux-gnu` nodig).

### Opdrachtregel

```bat
suosstorm <map>              :: open een map als project
suosstorm --thema neon       :: start met een thema (vice, neon, ocean, darcula)
suosstorm --version          :: toon de versie
```

### Tests

```bat
cargo test                   :: alle unit tests
cargo test -- --ignored      :: integratietests met echte git, taalservers en debuggers
```

Voor de taalservertest zet je `SUOS_LSP_CSS` en/of `SUOS_LSP_PHP` (zie `src/lsp.rs`), voor Xdebug `SUOS_PHP` en voor debugpy `SUOS_PYTHON`.

<details>
<summary><b>🔁 Releases via de pipeline</b></summary>

De workflow `.github/workflows/build.yml` draait bij elke push naar `main`, bij elke pull request en bij versietags:

1. **version** — de versie komt uit het bestand `VERSION` (`1.1.0-dev.<run>`), of uit de tag (`v1.1.1` → `1.1.1`).
2. **linux**, **windows**, **macos** — tests en builds per systeem, met een rooktest: het `.deb`-pakket installeren, starten en verwijderen; de Windows-setup stil installeren, herinstalleren en verwijderen; de macOS-app starten en de `.dmg` koppelen.
3. **release** — verzamelt alle bestanden, maakt `SHA256SUMS` en ondertekent die met het geheim `UPDATE_SIGNING_KEY` (Ed25519). Bij een tag `v*` maakt hij de GitHub-release met alle downloads.

Een release maken:

```bat
git tag v1.1.0
git push origin v1.1.0
```

of maak op GitHub een release aan met een nieuwe tag `v…`. Bij elke andere run staan de builds als download bij de run (*Actions → run → Artifacts*).

**Ondertekenen:** de privésleutel staat alleen in het repositorygeheim `UPDATE_SIGNING_KEY`; de publieke sleutel staat in `installer/signing-keys.pem` en is ingebouwd in SuosStorm, dat daarom alleen ondertekende updates installeert. Een release op een tag zonder dat geheim faalt. Nieuwe sleutel (bijv. als het geheim kwijt is): maak een paar met `openssl genpkey -algorithm ed25519 -out release.pem` en `openssl pkey -in release.pem -pubout`, *voeg* de publieke sleutel toe aan `installer/signing-keys.pem` (laat de oude staan, zodat bestaande installaties de eerste release met de nieuwe sleutel nog vertrouwen — die moet dan nog met de oude sleutel ondertekend zijn, of gebruikers updaten één keer handmatig) en vervang het geheim.

> [!IMPORTANT]
> De updater haalt releases op zonder in te loggen. Bij een privérepository ziet hij daarom geen releases; bijwerken vanuit de app werkt pas als de repository (of een aparte repository voor de releases) openbaar is.

</details>

<details>
<summary><b>🎨 Huisstijl</b></summary>

Het logo (`assets/SuosStorm_full.png`) staat op het welkomstscherm en in *Over SuosStorm*, het icoon (`assets/SuosStorm_icon.png`) is het icoon van de `.exe`. Op kleine formaten (taakbalk, titelbalk, menubalk, ≤ 40 px) wordt een uitsnede van het gezicht gebruikt, omdat het volledige logo daar onleesbaar is. `build.rs` schaalt beide afbeeldingen bij het bouwen; vervang de bestanden en bouw opnieuw om de huisstijl aan te passen.

Toont Windows na het bijwerken nog het oude icoon, ververs dan de icooncache met `ie4uinit.exe -show` of maak een vastgezette taakbalk-snelkoppeling opnieuw aan.

</details>

<details>
<summary><b>🗂️ Code-opbouw</b></summary>

```
src/
  main.rs          UI: panelen, tabs, editor, palette, dialogen, sneltoetsen
  highlight.rs     tokenizer voor alle talen (zonder dependencies)
  structure.rs     structuur/outline per taal
  edit.rs          editorbewerkingen (dupliceren, commentaar, inspringen, aanvullen, zoeken)
  project.rs       mappen lezen, indexeren, fuzzy zoeken, zoeken/vervangen in bestanden
  terminal.rs      processen starten en uitvoer streamen
  lsp.rs           LSP-client: taalservers starten, documenten synchroniseren, antwoorden ontleden
  markup.rs        ingebouwde XML/HTML-foutcontrole
  git.rs           git-opdrachten, status ontleden, regel-diff voor de kantlijn
  debug.rs         PHP-debugger: DBGp-protocol (Xdebug), XML/base64, padkoppelingen
  cdp.rs           JavaScript-debugger (Node.js en browser): Chrome DevTools Protocol via WebSocket
  sourcemap.rs     source maps (VLQ), URL's en paden naar lokale bestanden
  dap.rs           Python-debugger: Debug Adapter Protocol (debugpy)
  jsdebug.rs       UI: browser starten, Python debuggen
  fold.rs          code folding: inklapbare blokken per taal
  editorconfig.rs  .editorconfig lezen (inspringing, regeleinden, witruimte)
  history.rs       lokale geschiedenis en regel-diff (ook naast elkaar)
  http.rs          .http-bestanden lezen en verzoeken uitvoeren via curl
  testrun.rs       testframework herkennen, JUnit-XML en cargo-uitvoer lezen
  theme.rs         thema's (alle kleuren) en contrastcontrole
  deco.rs          decoratie: kleurverlopen, synthwave-zonsondergang, neonlijnen
  db.rs            databaseverbindingen (SQLite ingebouwd, MySQL/PostgreSQL/SQL Server/DuckDB via driverprogramma), SQL splitsen, CSV
  drivers.rs       databasedrivers downloaden en controleren (release drivers-v1)
  dbui.rs          UI: paneel Database, verbindingsvenster, balk boven .sql-bestanden
  deploy.rs        deployment: SFTP/FTP/map-uploads, npm/Composer-scripts, docker ps
  deployui.rs      UI: paneel Deployment (servers, scripts, Docker), servervenster
  spell.rs         spellingcontrole: woorden uit commentaar/strings, systeemcontrole per platform
  spellui.rs       UI: typfouten zoeken, golflijn, Alt+Enter-suggesties
  update.rs        bijwerken via GitHub Releases: controleren, downloaden, SHA256SUMS en handtekening
  updates.rs       UI: venster Bijwerken en de ⬆ in de statusbalk
  claude.rs        Claude Code: `claude -p` met stream-json starten, uitvoer ontleden, gesprek bijhouden
  claudeui.rs      UI: paneel Claude Code (gesprek, tools en diffs, modus, model)
  buddy.rs         /buddy: maatje afleiden uit je account (wyhash/FNV + mulberry32), sprites, prompts
  buddyui.rs       UI: maatje naast de invoer, tekstballon, aaien, kaart
  media.rs         afbeeldingen decoderen en SVG tekenen (image, resvg)
  markdown.rs      Markdown-parser voor het voorbeeld
  viewer.rs        UI: afbeeldingsviewer en voorbeeld naast de editor
  multi.rs         meerdere cursors: bewerken, verplaatsen, Alt+J, kolomselectie
  cursors.rs       UI: toetsen en muis voor meerdere cursors
  snippet.rs       live templates: syntaxis, standaardtemplates, invulplekken
  emmet.rs         Emmet-afkortingen voor HTML en CSS
  templates.rs     UI: uitklappen met Tab, invulplekken, venster Live templates
  keymap.rs        eigen sneltoetsen en het venster Sneltoetsen aanpassen
dbproto/           gedeelde typen en het stdin/stdout-protocol tussen SuosStorm en de databasedrivers
drivers/mysql/     driverprogramma suosstorm-db-mysql (MySQL/MariaDB)
drivers/postgres/  driverprogramma suosstorm-db-postgres (PostgreSQL)
drivers/mssql/     driverprogramma suosstorm-db-mssql (Microsoft SQL Server, Azure SQL)
drivers/duckdb/    driverprogramma suosstorm-db-duckdb (DuckDB, wordt meegebouwd uit C++)
installer/         Windows-setup (Inno Setup), macOS-app, Linux-pakketten, ondertekensleutels
build.rs           versie (VERSION / SUOS_VERSION) en huisstijl: schaalt de assets en maakt het .ico
```

</details>

---

## 🚧 Wat (nog) niet

SuosStorm is een lichte editor en geen volledige PhpStorm.

- **Refactorings** zoals verplaatsen of methode extraheren komen alleen van de taalserver (*Refactorings van de taalserver…*); zelf kent SuosStorm alleen hernoemen en variabele extraheren.
- **Database**: tonen en bevragen, maar (nog) geen bewerkbare tabellen, schema-ontwerper of SSH-tunnel.
- **Debugger**: PHP (Xdebug), JavaScript/TypeScript (Node.js en Chromium-browsers, met source maps) en Python (debugpy). Firefox, Safari en source maps met secties (`sections`) worden niet ondersteund.

---

<div align="center">

<img src="assets/SuosStorm_icon.png" alt="" width="64">

Gemaakt met 🦀 Rust, 🌴 neon en ⚡ een flinke storm · [MIT-licentie](LICENSE)

</div>
