# Architektur

Die Q-Nummern, `DECISIONS.md` und die Spec (`fivem-scanner.md`) sind interne Notizen und nicht im Repo.

## Stack

| Teil | Wahl | Grund |
|---|---|---|
| Desktop-App | Tauri 2 | Vue 3 + TS + Vite läuft im Webview unverändert (Spec §2, Q3) |
| Kern | Rust | Tauri; der einzige veröffentlichte CfxLua-Parser ist ein Rust-Crate (Q3) |
| Lua-Parser | `full_moon` 3, Feature `cfxlua` | Lücken und Umgang damit: Q3; `;;` und `a?.b()` ersetzt `parse_lua` vorher durch gleich lange Leerzeichen |
| JS-Parser | `oxc_parser` und `oxc_semantic` 0.165.1 (MIT), fest | für SEC-07 und SEC-04 (`js.rs`) |
| Oberfläche | Vue 3 + TS, shadcn-vue, Tailwind 4 | `UI_COMPONENTS.md` |
| KI | API des gewählten Anbieters mit dem Schlüssel des Nutzers, kein Backend; „Aus“ ist Vorgabe | 2027-01-01 |
| Parallelität | `rayon`, Threads mit 256 MB Stack | Synthetischer Server mit 150 Resources, 2 550 Lua-Dateien und 77 MB: 1,8 s (Release, 16 Kerne) |

## Layout

```
five_security/
├─ .github/workflows/ci.yml   vue-tsc, clippy, cargo test und Installer (Windows)
├─ docs/
│  ├─ plan/                   Spec, DECISIONS.md, TODO.md: was und warum (intern, nicht im Repo)
│  └─ tech/                   Aufbau, Oberfläche, Backdoor-Muster, Framework-Daten
├─ Cargo.toml                 Workspace: engine, app/src-tauri
├─ engine/                    Scanner, Regeln, Fix-Validierung; kein Tauri, mit cargo test prüfbar
│  ├─ src/lib.rs              scan(), Typen, parse_lua() mit Verschachtelungsgrenze
│  ├─ src/server.rs           Resources finden, Dateien und ihre Seite aus dem Manifest, Escrow
│  ├─ src/manifest.rs         Manifest aus dem AST, Globs wie FXServer
│  ├─ src/cfg.rs              server.cfg und exec-Dateien als Befehlsliste, zerlegt wie FXServer
│  ├─ src/rules/              eine Datei pro Regel-ID (sec01.rs … sec13.rs, perf01.rs … perf08.rs); mod.rs verteilt Dateien und baut
│  │                          Findings mit Ausschnitt. Darunter: ast.rs (eine Datei), ir.rs (Lua vereinfacht), flow.rs (Client-Werte
│  │                          durch die Resource), turns.rs (Schleifen), sql.rs (Abfragen), sinks.rs (Geld, Items, Jobs), hidden.rs
│  │                          (Verstecke von Backdoors), js.rs (Werte in JavaScript für SEC-04)
│  └─ tests/                  rules.rs (Fixtures), scan.rs (Scanner), corpus.rs und truth.rs (auf Abruf)
├─ app/
│  ├─ src/                    Vue: Seiten, components/ (ui/ = shadcn-vue), locale/ (en.json, de.json)
│  ├─ public/                 favicon.ico, fonts/ (Saira mit Lizenz)
│  └─ src-tauri/              Tauri-Befehle, Schlüsselspeicher, Backups, Fix-Anwendung; icons/icon.png ist die Vorlage für icon.ico
├─ knowledge/                 sources.json (Quelle, Stand, Hash, Lizenz), natives.json (Seite, Ergebnis, Parameter je Native),
│                             rules.json (je Regel Version, Belege, unsicheres und sicheres Beispiel); update.mjs zeigt, was sich an den Quellen geändert hat
├─ fixtures/                  pro Regel: absichtlich verwundbare Resource + sauberes Gegenbeispiel (Spec §12);
│                             scanner/: Ordner (Server, Resource, mehrere Resources) für die Tests des Scanners
├─ corpus/                    sources.txt (Git-URL + Commit), fetch.sh, snapshots/ mit Urteil
│                             je Treffer (Q9); pairs.txt: Stand vor und nach öffentlichen Fixes; die Git-Quellen lädt fetch.sh nach src/, nicht eingecheckt; private Quellen in local/
└─ bridge/five_security_bridge/   geplant für die Zeit nach der Beta, noch nicht vorhanden
```

## Scan

Was sich nicht lesen oder parsen lässt, wird ein Info-Finding `UNANALYZABLE` („nicht analysierbar“), der Rest läuft weiter.

1. **Ordner erkennen (Q59):** Mit `server.cfg` und `resources/` ist es ein Server-Ordner, mit eigenem `fxmanifest.lua`
   oder `__resource.lua` genau diese Resource. Sonst wird der Ordner, oder sein `resources/`, durchsucht wie
   `resources/`. Findet sich keine Resource, ist das ein Fehler. Kategorie-Ordner `[name]` rekursiv. Links und Junctions
   werden verfolgt, jeder Ordner zählt einmal.
2. **Resources finden:** jeder Ordner mit `fxmanifest.lua` (sonst `__resource.lua`). Gelesen werden die Direktiven auf
   oberster Ebene mit String-Literalen: `client_script`, `server_script`, `shared_script`, `file`, `ui_page`,
   `loadscreen`, `escrow_ignore`. Direktiven in `if` oder Schleifen liest der Scan noch nicht. Plural-Regel, Globs,
   `@resource/…` und Lua-Escapes in Pfaden folgen FXServer (DECISIONS.md §5, Befund Manifest).
   - Jede Datei bekommt `server` (läuft auf dem Server) und `client` (geht an den Client). `stream/` streamt FXServer
     ohne Eintrag, diese Dateien gelten als `client`.
   - Dateien, die das Manifest nicht nennt, startet FXServer nie. Nur SEC-04 prüft sie, weil ein Loader sie erreicht.
3. **Escrow:** Eine Resource mit `.fxap` ist verschlüsselt: `.lua`, `.yft`, `.ydd`, `.ydr` und als Skript geladenes JS,
   jeweils außer `escrow_ignore` (Q41). Diese Dateien listet der Scan nur auf, den Rest liest er normal (Q13).
4. **DB-Treiber und Framework:** aus den Resources, die `server.cfg` startet (`ensure`/`start` mit Name oder
   `[Kategorie]`, `started()` in `sec06.rs`). SEC-03 erkennt die Aufrufe von oxmysql, mysql-async und ghmattimysql am
   Namen. Die Senkenlisten gelten für alle Frameworks gemeinsam (Q46). Für den Stil der Fixes zählt das Framework je
   Resource, aus ihren `refs` (`@es_extended/…`, `@qb-core/…`, `@qbx_core/…`) und den Accessoren aus
   `FRAMEWORK_SINKS.md` (Q62); ESX-Forks über ein Server-Skript mit `exports('getSharedObject', …)` (Q53).
5. **Parsen:** Resources parallel, darin Datei für Datei, auf Threads mit 256 MB Stack, in `catch_unwind` und mit einer
   Grenze für die Verschachtelung (DECISIONS.md §2). Lua, das der Parser ablehnt, prüft SEC-04 per Regex. Der AST wird
   nach den Regeln verworfen, bis zum Ende der Resource bleibt nur die kleinere Form aus `ir.rs`.
   - Die Regeln lesen Textdateien (`lua`, `js`, `html`, `json`, `cfg` …), `node_modules` nur, wenn das Manifest es lädt.
   - Schriften, Bilder und Töne liest nur SEC-04 (`hidden.rs`), Modelle niemand.
   - Von unverschlüsselten Dateien unter `stream/` liest PERF-06 die ersten 16 Bytes.
6. **Regeln:** in vier Schritten, dazu Muster für JS, HTML, JSON und nicht parsebares Lua (SEC-04, SEC-10):
   - **Pro Lua-Datei** (`ast.rs`, ein Lauf): jeder Aufruf mit Argumenten und jede Schleife mit ihren `Wait`-Werten und den
     Aufrufen jeder Runde (PERF-01 bis PERF-05, SEC-03/04, Q55). Nutzt die Resource OAL, prüft `perf08.rs` die Werte für Natives
     gegen die Typen aus `knowledge/natives.json`.
   - **Module:** `require`, `lib.load`, `loadfile` und `dofile` mit festem Namen zählen als Skript auf der Seite, auf der die
     aufrufende Datei läuft (`server.rs`, Regeln von `cfxlua-require` `0961b740`). `if IsDuplicityVersion()` trennt die Seiten.
   - **Pro Resource** (`flow.rs`, unten): was ein Client geschickt hat, durch alle Server- und Shared-Dateien.
     `turns.rs`: was eine Schleife über die eigenen Funktionen der Resource tut (PERF-01/03/04/07, SEC-13). SEC-05
     verbindet die State Bags, die ein Client-Skript repliziert schreibt, mit denen, die der Server liest.
   - **Pro JavaScript-Datei** (`js.rs`): was aus dem Netz, vom Client oder aus Secrets kommt und an `eval`, eine Anfrage,
     eine fremde Datei oder die Konsole geht (SEC-04).
   - **Pro Skript der Oberfläche** (`sec07.rs`): Daten aus `message`-Events, die die Seite als HTML oder Code ausgibt.

   `server.cfg` samt `exec`-Dateien liest `cfg.rs` als Befehlsliste (DECISIONS.md §5, Befund `server.cfg`), jede Datei
   einmal. Aus einer Escrow-Resource liest `exec` nur, was das Manifest als lesbar führt. Ohne lesbare `server.cfg`
   laufen die cfg-Regeln nicht, sonst würden sie jede Einstellung als fehlend melden (Q60). Fehlt eine Einstellung ganz, zeigt die
   Fundstelle auf `server.cfg`, Zeile 0.
7. **Ergebnis:** jedes Finding mit Zeile, bis zu fünf Zeilen Ausschnitt (`start`, `snippet`), `certain` und `entry`, dem
   Event, über das der Client dorthin kommt. Score und Abdeckung rechnet das Frontend (`app/src/lib/scan.ts`).
   Markierungen „kein Problem“, Scan-Erlaubnis und Score-Verlauf liegen im Speicher des Webviews. Ein Fortschritts-Event
   gibt es nicht: 22 Quellen, darunter ein Server mit 53 Resources, scannte ein Release-Build in 1,9 s.

## Regeln

- Eine Regel = ID, Schweregrad, Erklärungstext auf Englisch und Deutsch, Prüffunktion, optional ein Template-Fix (Q22).
- `Finding.detail` einer Regel ist ein Locale-Schlüssel (`sec06.rcon_weak`), der Text mit Empfehlung steht in
  `app/src/locale/en.json` und `de.json`. `npm test` prüft, dass beide dieselben Schlüssel und Platzhalter haben.
  Bei `UNANALYZABLE` ist es die Meldung von Parser oder Betriebssystem; `L()` zeigt beides.
- **Sicher oder Verdacht:** „Sicher“ zählt im Score. Verdacht ist, was vom Aufbau des Servers abhängt oder in eine
  Prüfung geht, deren Code nicht in der Resource liegt.
- SEC-01/02/09/12/13 lesen das Ergebnis von `flow.rs`. Einstiegspunkte (Q45), Senken über ihr Objekt oder als bekanntes
  Client-Event (Q46, Q50), Berechtigungsprüfungen (Q47), als Daten in der Regel,
  belegt in `FRAMEWORK_SINKS.md`.
- Tests: Die Fixture trifft, das Gegenbeispiel schweigt. Jede Regel hat mindestens drei unsichere und drei sichere Fälle,
  jede Meldung einen Text und einen Test; beides prüft `tests/rules.rs`.
- Korpus: `bash corpus/fetch.sh`, dann `cargo test -p engine --release --test corpus -- --ignored`. Ein Snapshot hat pro
  Zeile einen Treffer, dahinter ` # ` und das Urteil: `ok`, `fp <Grund>` (Fehlalarm, der vorerst bleibt) oder `?`
  (ungeprüft). Neue oder verschwundene Treffer und jedes `?` lassen den Test scheitern, `<name>.new` zeigt den Stand.
  Derselbe Befehl prüft `pairs.txt`: Vor dem Fix findet der Scan die Lücke öfter als danach.
- `cargo test -p engine --release --test truth -- --ignored --nocapture` vergleicht den Scan mit von Hand
  gelesenen Listen und nennt die Trefferquote und je Stufe und Schwere, wie viele Funde stimmen, nur neben einer anderen
  Lücke liegen, falsch sind oder noch niemand gelesen hat. Die Listen sind privat:
  `corpus/local/<bench>/truth/<gruppe>/<resource>.tsv` (`class level severity file line entry …`), dazu `.ok.tsv` für
  Stellen, die nur wie eine Lücke aussehen, `.seen.tsv` für später bestätigte Funde und `.read.tsv` für einzeln gelesene
  Funde (`verdict rule file line entry why`, hat Vorrang). `TRUTH` wählt die Gruppe.

## Wissensbasis (`knowledge/`)

`node knowledge/update.mjs` vergleicht jede Quelle mit dem Stand, den wir gelesen haben, und schreibt nichts. Nach dem Lesen
übernimmt `--accept <id>` die genannten Quellen. Für Natives und die Doku von Cfx.re ist keine Lizenz zu finden: Hier stehen
nur Fakten (Name, Seite, Typen), URL und Commit, kein kopierter Text. Framework-Belege stehen weiter in
`FRAMEWORK_SINKS.md`; `version` ist der Commit, den diese Datei belegt.

Ein Test scannt jedes Beispiel aus `rules.json`: Das unsichere muss treffen, das sichere schweigen. Ändert sich das Verhalten
einer Regel, steigt ihre `version`. Der bekannte Fehlalarm steht als `known.<Regel>` in den Texten. Links öffnet die App nur,
wenn sie in `rules.json` stehen (`open_link`).

## Client-Werte verfolgen (`flow.rs`)

Der Scanner liest den Code und führt ihn nie aus. Jedes Net-Event, jeder Callback, Befehl, HTTP-Handler und jedes benutzbare
Item ist ein Einstieg. Der Scanner folgt ihm einmal in der Reihenfolge der Anweisungen, auf beiden Seiten jedes `if`.

- **Wert:** Jeder Wert hat seine Herkunft als Pfad (`data.price` getrennt von `data.items`). Der Scanner verfolgt ihn durch
  eigene Funktionen, Tabellen, Schleifen, Datenbank- und Timer-Callbacks, auch in andere Dateien, aber nicht in andere Resources.
  Schreibt ein Skript in ein Feld vom Client, zählt ab da der neue Wert; frühere Prüfungen gelten nur noch für Kopien.
- **Beweis:** Eine Bedingung gilt im Block, den sie schützt, und dahinter nur, wenn die andere Seite den Handler
  verlässt. Pro Wert: Untergrenze, Obergrenze, aus einer Liste des Servers, Besitzer geprüft. Pro Absender: Rechte,
  Abstand, Zustand auf dem Server, Zeit, Guthaben. Eine Prüfung ohne Wirkung zählt also nicht.
- **Unbekannte Prüfung:** Geht ein Wert in eine Funktion einer anderen Resource, wird aus „Sicher“ ein Verdacht.
- **Datenbank:** Als einmalige Sperre zählt nur ein `DELETE` oder ein `UPDATE`, das die Spalte ändert, nach der es auch
  fragt. Jede andere Abfrage gelingt beliebig oft.
- **Warten:** `Wait` und Abfragen werden pro Weg gezählt. Was davor geprüft wurde, kann danach überholt sein (SEC-13).
- **Entschlüsselte Skripte** springen mit `goto`; an der Marke gelten die Beweise der Sprünge dorthin.
- **Ohne Aufrufer:** Exporte und Funktionen, die in der Resource niemand aufruft, werden zuletzt gelesen, mit
  unbekannten Werten. Sie können Code nachladen oder Events anmelden.
- **Eigene Funktionen, die wie ein Sink heißen** (`Inventory.AddItem`): Es zählt der Sink darin. Findet sich keiner,
  bleibt ein Verdacht.
- **Grenzen:** 24 Aufrufe tief, 60 000 Schritte je Einstieg, je Lauf 20 Millionen Schritte, 20 Sekunden und 300 000
  gemerkte Tabellen, Funktionen und Aufrufe, Texte und Namen bis 4 KB, höchstens der halbe Stack. Eine Resource hat bis
  zu drei Läufe: Server, Client und Lua-Dateien, die kein Script sind. Wird eine der Lauf-Grenzen erreicht, sagt das ein
  Info-Finding `UNANALYZABLE` (`flow.limit`). JS der Oberfläche bis 128 KB, mit eigenem Stack je Skript.
- **Bösartige Scripts:** Stürzt der Scanner ab, fehlen nur die Funde dieser Resource (`scan.panicked`). Einen Stack-Überlauf
  fängt nichts ab. Deshalb gibt es die Grenzen, `engine/tests/hostile.rs` prüft sie. Positionen kommen
  aus `ir::start`, nie aus `start_position` von full_moon 3.0: Das braucht bei verschachtelten `[` exponentiell lange.

Nicht gefunden werden Fehler in der Spiellogik, im Zusammenspiel mehrerer Resources und in verschlüsseltem Code.

## KI-Prüfung

Die Regeln finden eine Stelle, die KI bewertet sie und schlägt einen Fix vor. Es gibt kein eigenes Backend. Der Nutzer wählt
einen Anbieter und hinterlegt seinen eigenen Schlüssel, die App ruft den Anbieter direkt auf. Die Prüfung läuft nur auf Klick.

1. `ai_draft` (`Scanned`, `Draft` in `engine/src/fix.rs`): jede Resource einmal neu scannen und prüfen, dass das Finding noch
   da ist. Der Ausschnitt besteht aus den Funktionen auf dem Weg vom Event bis zur Fundstelle (`Finding.entry`,
   `Finding.path`), auch über Dateien hinweg; eine Funktion über 121 Zeilen wird auf 60 Zeilen vor und nach der Stelle
   gekürzt. Private Werte ersetzt die App durch `<PRIVATE_n>`. `judge::message` setzt Regel, Beleg, bekannten Fehlalarm,
   sicheres Beispiel davor. Texte und Antwort haben die Sprache der Oberfläche, die Anweisungen sind immer englisch. Die
   Oberfläche zeigt die Nachricht im Wortlaut. SEC-04, SEC-06, SEC-10 und PERF-06 sendet die App
   nie (`askable`).
2. `ai_ask` (`app/src-tauri/src/ai/`): `ask` des Anbieters mit JSON-Schema. Gesendet wird der Entwurf aus Schritt 1, den
   Rust samt Anbieter und Modell behält; der Webview kann ihn nicht austauschen. Der Code steht als markierte Daten in der
   Nachricht, die KI bekommt keine Werkzeuge.
3. Antwort (`ai/judge.rs`): `verdict` (bestätigt, Fehlalarm, unklar), `reason`, `lines`, `attack`, `missing`, `edits`. Zeilen
   außerhalb des Ausschnitts, ein leerer Grund oder ein Fix, der nicht besteht: ein zweiter Versuch mit dem Grund. Danach
   bleibt das Finding ohne Urteil, oder das Urteil ohne Fix. Das Urteil ändert weder Liste noch Score. Fehlt der KI etwas,
   fragt sie (`missing`); die Antwort des Nutzers geht geschwärzt in eine neue Prüfung.
4. `Draft::check` gilt für Lua-Dateien und die Regeln in `RULES`, auch für einen Verdacht, den die KI bestätigt. Es nimmt einen
   Fix nur an, wenn alles davon stimmt:
   - Jedes `search` kommt genau einmal vor. Der Fix ändert höchstens 80 Zeilen in einer Datei.
   - Die Datei parst, das Finding ist weg, und es gibt kein neues.
   - Kein Aufruf aus `DANGEROUS` kommt dazu. Zeilen mit `load`, HTTP oder `ExecuteCommand` (`RUNS`) bleiben unverändert. Kein
     Secret steht danach an einer zweiten Stelle.
   - Jede aufgerufene Funktion gibt es in Lua, in FiveM (auf dieser Seite, `natives.json`) oder in der Resource (`invents`).
     Spielerfunktionen von ESX und QBCore aus `sinks.rs` gelten, wenn die Resource das Framework nennt.
   - Bei SEC-Regeln fehlt keine Bedingung und kein Aufruf der Fundstelle. Sonst würde die Regel nur deshalb nichts mehr melden,
     weil der Fix die Stelle gelöscht hat.
5. Der Nutzer sieht den Diff und klickt. `fix_apply` prüft, dass die Datei unverändert ist, legt eine Sicherung in
   `%APPDATA%\com.sysaqua.fivesecurity\backups\` an, schreibt die Datei, scannt neu und nennt `ensure <resource>`. `fix_undo`
   nimmt den letzten Fix zurück, solange die App läuft und niemand die Datei geändert hat (Q24).

Fehler sind Locale-Schlüssel (`ai.quota`), mit Meldung hinter `|`. Tests gegen die Anbieter selbst:
`cargo test -p five_security wrong_key -- --ignored` (falscher Schlüssel, prüft TLS, Adresse und Fehlerformat). Modelle
vergleichen: `ai/measure.rs`, sendet echten Code.

### Anbieter und Einstellungen

- **Neuer Anbieter:** eine Datei mit `ask`, eine Zeile in `ADAPTERS` (`ai/mod.rs`), Modelle und Links in `models.json`, ein
  Hinweis `ai.note.<id>` in den Texten. Die Adresse steht im Code, damit keine Datei den Schlüssel umleiten kann.
- **`models.json`:** Modelle, Preise, Links. Eine Kopie in `%APPDATA%\com.sysaqua.fivesecurity\` hat Vorrang, damit ein
  abgeschaltetes Modell ohne neue Version ersetzbar ist.
- **`ai.json`** (selber Ordner): Anbieter, Modell für schnelle und gründliche Prüfung, Tarif, Limit. Ohne Datei: aus.
- **Kosten** (`ai/spend.rs`): Vor jeder Anfrage bucht die App den Höchstpreis (`max_output`) und berichtigt ihn danach auf den
  echten (`usage.json`, je Monat in UTC). Passt der Höchstpreis nicht mehr ins Limit, sendet sie nichts, auch nicht, wenn
  `usage.json` unlesbar ist. „Kostenlos“ bucht nichts. „Daten löschen“ lässt den Verbrauch stehen, sonst wäre das Limit damit zurückgesetzt.
- **Bekannte Antworten** (`ai-cache/`): Schlüssel aus Anbieter, Modell, Regelversion, Prompt und Nachricht. Eine bekannte
  Antwort wird wie eine neue geprüft. „Erneut prüfen“ fragt neu.
- **429 und 503:** Die App wartet so lange, wie `retry-after` sagt, sonst 4, 16 und 64 s. Nach vier Versuchen oder bei mehr als
  90 s gibt sie auf.
- **Zustimmung:** Der Dialog zeigt vor jedem Senden Anbieter, Modell, Kosten und den Wortlaut. Beim ersten Mal je Ordner,
  Anbieter und Tarif stehen dort die Hinweise des Anbieters, und „Senden“ bleibt bis zum Häkchen gesperrt (`ai-consent`).
- **Schlüssel:** Windows-Anmeldeinformationsspeicher, Dienst `five_security`, Benutzer `<anbieter>`.

## Vertrauensgrenzen

| Was | Vertrauen | Folge |
|---|---|---|
| Gescannter Code | keins | nie ausgeführt, auch das Manifest nicht. Für das Modell als Daten markiert |
| Pfad hinter `exec` in `server.cfg` | keins | Netzwerkpfade (`//host/…`) öffnet der Scan nicht, sonst schickt Windows die Anmeldung an den fremden Rechner |
| Modell-Ausgabe | keins | `judge::weigh` und `Draft::check` vor jeder Anzeige, danach entscheidet der Nutzer |
| Verbindung zum Anbieter | HTTPS, Schlüssel des Nutzers, keine Weiterleitungen | der Webview kann den Schlüssel setzen und löschen, nie lesen |
| API-Schlüssel | geheim | nur im Windows Credential Manager |

## Oberfläche

- Seiten rufen `invoke`, Komponenten nie. Aussehen, Ansichten und Komponenten: `UI_COMPONENTS.md`.
- Tauri-Befehle (`app/src-tauri/src/main.rs`): `pick_folder` öffnet den Ordnerdialog von `tauri-plugin-dialog` aus
  Rust. Der Webview hat dafür keine Rechte. `scan` ruft `engine::scan` in `spawn_blocking` auf, damit das Fenster
  weiterzeichnet. Fehler kommen als Locale-Schlüssel (`setup.…`) oder als Meldung des Betriebssystems.
  `save_export` schreibt die Beta-Zähler (Q8) in eine Datei, die der Nutzer im Speichern-Dialog wählt.
- Typen des Scan-Ergebnisses im Frontend: `app/src/lib/report.ts`, gleich aufgebaut wie `engine::Report`.

## Release

GitHub Actions: Tests und Windows-Installer (NSIS, unsigniert, als Artefakt) bei jedem Push auf `main` und jedem Pull
Request. Tauri-Updater mit eigenem Signaturschlüssel, Ablageort der Dateien offen (Q28 sah den Backend-Server vor).
Kein Authenticode-Zertifikat in der Beta (Q28); danach `bundle.windows.signCommand` (Q44).
