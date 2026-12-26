# Wärmebild-Studio – Funktionsumfang

Stand: Dezember 2026, Version 0.7.1. Was als Nächstes geplant ist, steht im [Ablaufplan](ABLAUFPLAN.md).

**66 Funktionen: 63 vorhanden, 3 teilweise, 0 offen.**

Der Status ist am Quellcode geprüft. Die Bedienung beschreibt das [Handbuch](docs/HANDBUCH.md).

## Kamera und Live-Bild

| Funktion | Status | Hinweis |
|---|---|---|
| Kamera über den Windows-Kameratreiber | Vorhanden | `camera.rs` |
| Kamera direkt per USB (libusbK/WinUSB) | Vorhanden | `usbcam.rs` |
| Kameras suchen, auswählen, automatisch verbinden | Vorhanden | erste Wärmebildkamera beim Start |
| Verlorene Kamera wieder verbinden | Teilweise | umgesetzt und mit simulierten Meldungen getestet; mit echter Kamera noch nicht geprüft |
| Hinweis, wenn keine Bilder mehr kommen | Teilweise | Statuszeile nach 5 s; mit echter Kamera noch nicht geprüft |
| Demo-Szene ohne Kamera | Vorhanden | `sim.rs` |
| 8 Farbpaletten | Vorhanden | |
| Automatischer und fester Temperaturbereich | Vorhanden | |
| Isotherme | Vorhanden | über, unter oder zwischen zwei Temperaturen |
| Drehen, Spiegeln, Rauschfilter, Interpolation | Vorhanden | |
| Standbild | Vorhanden | nur die Anzeige steht; Alarme, Verlauf, Aufnahmen und CAN laufen weiter |
| Einheiten °C, °F, K | Vorhanden | auch bei Alarmgrenzen, Isotherme und Emissionswerten; die Fernsteuerungs-Seite nimmt Grenzen in °C an |

## Temperaturberechnung

| Funktion | Status | Hinweis |
|---|---|---|
| Emissionsgrad mit Materialliste | Vorhanden | 25 Einträge |
| Eigene Materialien anlegen | Vorhanden | Reiter „Emission“ |
| Reflektierte Temperatur, Luft, Entfernung, Feuchte, Offset | Vorhanden | Luftweg als Näherung für 8–14 µm |
| Emissionsgrad je Messwerkzeug | Vorhanden | „eigenes ε“ in der Werkzeugkarte |
| Tests der Berechnung | Vorhanden | unabhängig gerechnetes Strahlungsmodell; Vergleichswerte aus 0.6.0; Anzeige, Verlauf, CSV, Webseite, Bericht und CAN zeigen dieselbe Zahl |

## Messen

| Funktion | Status | Hinweis |
|---|---|---|
| Messpunkte (3×3-Mittel) | Vorhanden | |
| Messlinien mit Profil | Vorhanden | Profil im Fenster „Auswertung“ |
| Messbereiche Rechteck, Kreis, Polygon | Vorhanden | |
| Max, Mittel, Min je Linie/Bereich | Vorhanden | |
| Obergrenze von 16 Werkzeugen | Vorhanden | mit Hinweis; gilt auch für die Fernsteuerung |
| Differenz zwischen zwei Messwerkzeugen (ΔT) | Vorhanden | mit Verlauf, Alarm, CSV und CAN |
| Größe eines vorhandenen Werkzeugs ändern | Vorhanden | Griffe am angeklickten Werkzeug |
| Rückgängig und Wiederherstellen | Vorhanden | 100 Schritte für Messwerkzeuge und Emissionswerte |
| Alarmgrenzen oben/unten je Werkzeug | Vorhanden | sichtbar im Bild und unter „Ereignisse“ |
| Alarmgrenze auf Max, Mittel oder Min | Vorhanden | bei Bereichen und Linien, für jede Grenze getrennt; Vorgabe Max |
| Alarmton | Teilweise | umgesetzt, abschaltbar und quittierbar; am Lautsprecher noch nicht geprüft |
| Alarmprotokoll als Datei | Vorhanden | `alarm.rs`: eine Zeile je Alarm mit Dauer und Spitzenwert |
| Foto bei Alarm | Vorhanden | höchstens alle 10 Sekunden eines |

## Temperaturverlauf

| Funktion | Status | Hinweis |
|---|---|---|
| Kurven mehrerer Messwerkzeuge gleichzeitig | Vorhanden | bis 400 000 Werte je Kurve |
| Eigene Skala für Differenzen | Vorhanden | rechts am Verlauf, auch im Messbericht |
| Zeitfenster, Anhalten, Ablesen mit der Maus | Vorhanden | |
| Export als CSV | Vorhanden | Millisekunden, deutsches Excel wählbar |
| In die Kurve hineinzoomen | Vorhanden | Mausrad, Ziehen, Doppelklick; kurze Spitzen bleiben sichtbar |
| Fortlaufendes Protokoll in eine Datei | Vorhanden | |

## Aufnehmen

| Funktion | Status | Hinweis |
|---|---|---|
| Foto (PNG) mit Beschriftung | Vorhanden | |
| Rohdaten und Temperatur-Tabelle zum Foto | Vorhanden | |
| Intervall-Fotos | Vorhanden | eigener Ordner je Serie |
| Video (AVI/MJPEG) mit Messwert-CSV | Vorhanden | Teilung vor 2 GB |
| Rohdaten-Aufzeichnung | Vorhanden | `.tcraw` |
| Emissionswerte und Messwerkzeuge in der Aufnahme speichern | Vorhanden | Begleitdatei `.tcraw.txt`; ältere Aufnahmen bleiben lesbar |

## Datensicherheit

| Funktion | Status | Hinweis |
|---|---|---|
| Schreibfehler erkennen und melden | Vorhanden | `record.rs` |
| Warnung und sauberes Ende bei vollem Datenträger | Vorhanden | Grenzen 2 GB und 200 MB |
| Kein Überschreiben vorhandener Dateien | Vorhanden | |
| Laufendes Sichern während der Aufnahme | Vorhanden | |
| Unterbrochene Videos beim nächsten Start ergänzen | Vorhanden | `recovery.rs` |
| Beschädigte Rohdaten, Serien und Tabellen lesen | Vorhanden | so weit wie möglich |
| Einstellungen und Messwerkzeuge merken | Vorhanden | `settings.rs` |
| Mehrere benannte Messvorlagen | Vorhanden | Reiter „Messwerte“ |

## Auswerten

| Funktion | Status | Hinweis |
|---|---|---|
| Rohdaten, Fotos, Serien und Tabellen öffnen, auch per Ziehen | Vorhanden | |
| Emissionswerte nachträglich ändern | Vorhanden | |
| Verlauf über die ganze Aufnahme | Vorhanden | bei langen Aufnahmen bis zu 5000–10 000 Stützstellen |
| Bereichsanalyse und Histogramm | Vorhanden | alle Bereichsformen |
| Zwei Aufnahmen vergleichen (Differenzbild) | Vorhanden | `compare.rs`; auch mit einem gemerkten Bild |
| Messbericht | Vorhanden | `report.rs`: eine HTML-Datei, druckbar (auch als PDF) |
| Aufnahme als Video oder Bilder ausgeben | Vorhanden | `export.rs`: jedes Bild, Uhrzeit der Aufnahme |

## Schnittstellen

| Funktion | Status | Hinweis |
|---|---|---|
| Webseite mit Live-Bild, MJPEG, Einzelbild, JSON | Vorhanden | `stream.rs` |
| Fernsteuerung mit Passwort | Vorhanden | HTTP ohne Verschlüsselung |
| CAN-Ausgabe mit DBC-Export | Vorhanden | `can.rs`, PEAK PCAN-USB |

## Bedienung

| Funktion | Status | Hinweis |
|---|---|---|
| Kurzhinweise an Schaltflächen und im Bild | Vorhanden | |
| Tastenkürzel | Vorhanden | Übersicht mit F1 |
| Hilfe im Programm | Vorhanden | F1 oder ❓ |
| Sprache Deutsch oder Englisch | Vorhanden | ab der Version nach 0.7.1; Reiter „Bild“ → Oberfläche; `lang.rs` |
| Design hell, dunkel oder wie das System | Vorhanden | ab der Version nach 0.7.1; Reiter „Bild“ → Oberfläche; `theme.rs` |
| Anordnung für kleine Fenster | Vorhanden | ab der Version nach 0.7.1; bis 980 × 600 |

## Ideen für später

Noch nicht geplant, nur gesammelt. Die ausführliche Liste mit 22 Ideen steht in [docs/IDEEN.md](docs/IDEEN.md). Vorn liegen:

- Emissionsgrad aus bekannter Temperatur berechnen (I-01)
- Aufzeichnung bei Alarm mit Vorlauf (I-07)
- Bild vergrößern (I-15)
- Farbbereich an der Farbskala ziehen (I-02)
- Taupunkt anzeigen (I-08)
