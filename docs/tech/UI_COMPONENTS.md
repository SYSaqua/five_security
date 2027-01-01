# UI-Komponenten

shadcn-vue (Stil `reka-nova`, Basis neutral) auf Tailwind 4, Icons aus `@lucide/vue`. Es gibt nur ein
Light Theme: weißer Grund, Blau nur für Klickbares und Auswahl. Die Farben stehen als Token in `src/style/index.css`. Oben in
der Mitte stehen die Ansichten, der Name der App steht dort nicht.

## Raster

| Was | Maß |
|---|---|
| Fenster | 960 × 640 px, mindestens 880 × 560; Vorbild Malwarebytes 5 (882 × 622) |
| Bereiche | randlos, getrennt durch 1-px-Linien; keine Karten, keine Schatten, keine Lücken dazwischen |
| Navigation und Kopfzeile einer Ansicht | je 40 px, Aktionen rechts, die blaue ganz außen |
| Klickbare Zeile, Button, Feld, Filter | 28 px |
| Lesezeile, Spaltenkopf, Gruppenkopf | 24 px |
| Abstände | 12 px zum Rand, 6 bis 8 px zwischen Bedienelementen |
| Radius | 6 px (`--radius`), Dialoge 8 px |
| Schrift | Saira mit 90 % Breite, Code in der Festbreitenschrift des Systems; 13 px (`--text-sm`), Nebentext 12 px; nur die Scores sind größer |

Nicht verwenden: Kennzahl-Kacheln, Icons in Buttons, Funkel-Icon, Abzeichen an jeder
Zeile, farbiger Strich links, Milchglas, Verläufe, Mittelpunkte zwischen Wörtern, Hilfssätze, die nur die Überschrift
wiederholen. Farbe trägt immer eine Bedeutung: Schweregrad, Zustand oder klickbar.

`@custom-variant dark` muss bleiben, auch ohne Dark Theme: Sonst folgen die `dark:`-Klassen in `components/ui/` der
Windows-Einstellung.

## Buttons

| Variante | Ruhe | Hover |
|---|---|---|
| `default` | blau, weiße Schrift, dunkelblauer Rand | gespiegelt: weiß, blaue Schrift, blauer Rand |
| `outline` | weiß, grauer Rand | blaue Schrift, blauer Rand |
| `destructive` | weiß, rote Schrift, roter Rand | gespiegelt: rot, weiße Schrift |

## shadcn-vue (`app/src/components/ui/`)

Weitere Komponenten mit `npx shadcn-vue@latest add <name>` in `app/`.

`src/style/shadcn.css` ist eine Kopie aus dem Paket `shadcn-vue`. Das Paket selbst ist das CLI und gehört nicht in die
Abhängigkeiten. Schriften nie vom CDN laden: Die App sendet nichts. Saira liegt unverändert in `app/public/fonts/`
(Google Fonts, Commit `de113c5`), die Lizenz `OFL.txt` daneben und im Installer unter `licenses/`.

## Eigene Komponenten (`app/src/components/`)

| Komponente | Props | Einsatz |
|---|---|---|
| `pane` | `title`, `meta?`, Slot: Inhalt | ein Bereich der Übersicht; die Linien setzt die Seite |
| `severityLabel` | `severity` | Schweregrad: farbiger Punkt, dunkler Text |
| `filterSelect` | `label`, `options: { value, label, count }[]`, `v-model` | Filter der Findings; `value` darf nicht leer sein |
| `ringMeter` | `value` (0 bis 100), Slot: Mitte | Sicherheits- und Performance-Score |
| `lineChart` | `values` (0 bis 100), `labels` | Score-Verlauf ab zwei Scans |
| `codeView` | `code`, `start`, `mark?`, `language?` | Fundstelle; `highlight.js` escaped den Code |
| `diffView` | `diff`, `start` | Vorschlag des KI-Fixes; nur Zeilen nahe einer Änderung |

Ring, Verlauf und Code-Markierung zeichnen mit `currentColor`: Farbe über eine Textklasse setzen. Die Farben der
Schweregrade stehen in `SEVERITY_COLOR` (`lib/scan.ts`). Für Text auf Weiß sind sie zu hell, deshalb nur für Punkte und
Diagramme nehmen.

## Ansichten (`app/src/pages/`)

- **Übersicht:** Ordner wählen und Scan starten, Scan-Erlaubnis einmal pro Ordner. Darunter zwei Scores, sichere Findings
  nach Schweregrad, Abdeckung (Q58), alle Resources mit ihren Findings (schlimmste zuerst), Score-Verlauf, nicht Prüfbares.
- **Findings:** fünf Filter, Liste nach Schweregrad gruppiert (sicher vor Verdacht), Detail mit Fundstelle, „kein Problem“ mit
  Begründung.
- **Einstellungen:** Sprache (Englisch als Vorgabe, Deutsch), KI (Anbieter, Modelle, Tarif, Limit, API-Schlüssel),
  Export der Beta-Zähler, lokale Daten löschen, Version.

Score: `100 × Π(1 − w)` über die offenen Findings, w = Kritisch 0,25, Hoch 0,10, Mittel 0,03, Niedrig 0,01, Info 0;
„kein Problem“ und `UNANALYZABLE` zählen nicht.
