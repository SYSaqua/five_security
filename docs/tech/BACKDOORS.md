# Backdoors und Schaddateien (SEC-04)

Woher die Muster in `engine/src/rules/sec04.rs` und `hidden.rs` stammen. Stand 2026-12-31.

## Quellen

- Cfx.re-Doku: [Server Security](https://docs.fivem.net/docs/developers/server-security/),
  [Sandbox](https://docs.fivem.net/docs/developers/sandbox/),
  [Server Commands](https://docs.fivem.net/docs/server-manual/server-commands/),
  [Resource Manifest](https://docs.fivem.net/docs/scripting-reference/resource-manifest/).
- Cfx.re-Forum: [Warnung Blum Panel](https://forum.cfx.re/t/warning-blum-panel-/5415839),
  [txHacked](https://forum.cfx.re/t/tx-hacked/5178063),
  [What is this in script](https://forum.cfx.re/t/what-is-this-in-script/5141406),
  [Backdoor](https://forum.cfx.re/t/backdoor/1436361),
  [Virus in server files](https://forum.cfx.re/t/virus-in-server-files/4843366).
- Öffentliche Analysen, beide MIT:
  [blum-panel-fivem-backdoor-analysis](https://github.com/ImJer/blum-panel-fivem-backdoor-analysis),
  [fxsweep](https://github.com/ReazGan/fxsweep).
- FXServer, Commit `9ca335d`: `LuaScriptRuntime.cpp:1667` und `NodeScriptRuntime.cpp:604` wählen die Laufzeit danach,
  ob der Name `.lua` oder `.js` **enthält**. `font.lua.ttf` als Skript läuft also als Lua.

## Was geprüft wird

| Schlüssel `sec04.…` | Prüfung | Schweregrad |
|---|---|---|
| `known` | Domain, die in beiden öffentlichen Listen steht, oder ein Name, den nur diese Malware benutzt | Kritisch |
| `js_loader` | `fromCharCode(… ^ …)` und kurz dahinter `eval`; `eval(atob(…))` und Verwandte | Kritisch |
| `js_remote_code` | Text aus dem Netz geht an `eval`, `new Function` oder `runInThisContext`; Namen werden je Funktion aufgelöst (`js.rs`) | Kritisch |
| `js_near` | Abruf aus dem Netz und höchstens 1500 Bytes dahinter `eval`, ohne dass derselbe Text nachweisbar ist | Verdacht, Mittel (Datei nicht lesbar: Hoch) |
| `packed_code` | Base64-, Hex- oder Byte-Block aus dem Skript geht an `load` | Kritisch |
| `sends_key` | Lizenzschlüssel, Datenbank-Zugang, RCON-Passwort, Steam- oder Tebex-Schlüssel oder `server.cfg` wird per HTTP verschickt; der Steam-Schlüssel an Steam und der Tebex-Schlüssel an Tebex sind erlaubt | Kritisch; steht die Adresse nicht im Code: Verdacht, Hoch |
| `sends_players` | Kennungen oder IP-Adressen von Spielern im Inhalt einer Anfrage an eine feste Adresse, nicht an Discord | Verdacht, Mittel |
| `writes_other` | schreibt Skripte, Manifeste oder `server.cfg` außerhalb der eigenen Resource | Hoch, wenn es die Manifeste aller Resources der Reihe nach sind; sonst Verdacht, Hoch |
| `opens_commands` | `add_ace builtin.everyone command allow` aus einem Skript | Kritisch |
| `fixed_admin` | `add_principal` oder `add_ace` für eine Kennung, die im Code steht | Verdacht, Hoch |
| `fixed_person` | Vergleich mit einer Kennung, die im Code steht | Verdacht, Mittel |
| `hidden_call` | String nur aus Escapes, dessen Klartext eine verdächtige Funktion oder (Lua) eine Adresse ist; `_G[…]` mit einem Namen aus Zahlencodes, Hex oder rückwärts | Kritisch, `_G[…]` Hoch |
| `media_code` | Programmcode in Schrift, Bild oder Ton | Kritisch |
| `file_loader` | `load(LoadResourceFile(…, 'x.ttf'))`, `eval(readFileSync(…))`, `require('x.png')` | Hoch |
| `disguised_script`, `hidden_script` | Manifest lädt `x.lua.ttf` oder ein Skript aus `.ordner/` | Hoch |
| `offscreen` | Code hinter 120 Leerzeichen (am Zeilenanfang 200), Manifest-Eintrag hinter 40 | Hoch |
| `media_text`, `media_unknown`, `media_trailing` | Schrift oder Bild ist nur Text, hat kein Schriftformat, oder hinter dem Dateiende stehen über 256 Bytes | Mittel |
| `bytecode` | Skript ist übersetztes Lua statt Text | Hoch |
| `stock_name` | `yarn_builder.js`, `webpack_builder.js`, `babel_config.js` außerhalb von `yarn` und `webpack` | Hoch |
| `remote_code` | `load` oder eine Shell mit einem Wert vom Client oder aus einer HTTP-Antwort, auch über `local l = load`, `_G['lo'..'ad']`, `string.char`, benannte Callbacks | Kritisch |
| `writes_file` | Der Client bestimmt, welche Datei der Resource der Server schreibt | Kritisch |
| `reads_key` | liest `sv_licenseKey` oder `sv_tebexSecret` | Verdacht, Hoch |
| `blob` | Base64- oder Hex-Block ab 256 Zeichen in einem Skript | Verdacht, Niedrig |
| `reported` | Domain, die nur eine Quelle nennt | Verdacht, Hoch |
| `phones_home` | liest die Namen aller Resources und schickt in derselben Datei Daten per `POST`, nicht an Discord | Verdacht, Mittel |
| `obfuscator` | Zeile eines Obfuscators (Luraph, MoonSec, IronBrew, Boronide …) oder über 20 `_0x…`-Namen in JS | Verdacht, Mittel |
| `unpinned_script` | `<script>` von einem CDN ohne feste Version | Verdacht, Niedrig |
| `remote_ui`, `remote_script`, `svg_script` | `ui_page` oder `<script>` von fremder Adresse (bekannte CDNs ausgenommen), Skript in einem SVG | Mittel (Ladebildschirm Niedrig) |

Der Scanner liest auch Dateien, die das Manifest nicht nennt. Ein Loader erreicht sie über `LoadResourceFile`, `fs` oder
`require`. Die Prüfung von Dateiformaten und angehängten Daten stammt aus keiner der Quellen.

## Grenzen

- Ein sauberer Bericht beweist nicht, dass ein Server sauber ist.
- Der Scanner erkennt keinen verschlüsselten Code in einem gültigen Bild (Steganografie) oder im Schrift-Container selbst und
  keine Daten hinter dem Ende von JPEG, GIF und Tondateien. Er findet dann höchstens den Loader.
- `5mscripts.net` fehlt absichtlich.
- Der Scanner liest die ersten 32 MiB einer Datei. Escrow-Dateien sind verschlüsselt und bleiben ungelesen.

## Gegenprobe auf Fehlalarme

19 öffentliche Resources des Korpus, die Schriften aus `C:\Windows\Fonts` und rund 13 600 Dateien aus `node_modules`
(2026-12-31): kein Treffer der neuen Prüfungen.
