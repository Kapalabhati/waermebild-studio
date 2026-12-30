# Wärmebild-Studio – Funktionsumfang

Stand: Dezember 2026, Version 0.11.0. Was als Nächstes geplant ist, steht im [Ablaufplan](ABLAUFPLAN.md).

**88 Funktionen: 84 vorhanden, 4 teilweise, 0 offen.**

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
| Farben nach Häufigkeit verteilen | Vorhanden | ab Version 0.9.0; ab Werk aus, Messwerte bleiben gleich |
| Automatischer und fester Temperaturbereich | Vorhanden | |
| Farbbereich an der Farbskala ziehen | Vorhanden | ab Version 0.9.0; `scale.rs`, Doppelklick stellt auf automatisch |
| Isotherme | Vorhanden | über, unter oder zwischen zwei Temperaturen |
| Bild vergrößern und verschieben | Vorhanden | ab Version 0.9.0; `zoom.rs`, Mausrad bis 16-fach; nur die Ansicht, alle Werkzeuge treffen auch gedreht und gespiegelt |
| Taupunkt anzeigen | Vorhanden | ab Version 0.9.0; Isotherme „Taupunkt“ mit Abstand, Wert im Reiter „Emission“; gegen Tabellenwerte geprüft |
| Jedes Bild messen, auch wenn das Fenster nicht nachkommt | Vorhanden | ab Version 0.9.0; Alarme, Verlauf, Protokoll und Rohdaten mit der Zeit des Bildes; mit künstlich gebremstem Fenster geprüft; bis zu gut drei Minuten Stillstand des Fensters |
| Drehen, Spiegeln, Rauschfilter, Interpolation | Vorhanden | nach Version 0.11.0 dazugekommen: Messwerkzeuge drehen sich mit dem Live-Bild mit |
| Standbild | Vorhanden | nur die Anzeige steht; Alarme, Verlauf, Aufnahmen und CAN laufen weiter |
| Einheiten °C, °F, K | Vorhanden | auch bei Alarmgrenzen, Isotherme und Emissionswerten; die Fernsteuerungs-Seite nimmt Grenzen in °C an |

## Temperaturberechnung

| Funktion | Status | Hinweis |
|---|---|---|
| Emissionsgrad mit Materialliste | Vorhanden | 25 Einträge |
| Eigene Materialien anlegen | Vorhanden | Reiter „Emission“ |
| Reflektierte Temperatur, Luft, Entfernung, Feuchte, Offset | Vorhanden | Luftweg als Näherung für 8–14 µm |
| Abgleich mit mehreren Messpunkten | Vorhanden | ab Version 0.11.0; `calib.rs`, bis 12 Paare aus angezeigter und wahrer Temperatur, ab Werk keine; Aufnahmen behalten ihren Abgleich; mit echter Kamera noch nicht geprüft |
| „Kein Wert“ statt unmöglicher Temperaturen | Vorhanden | nach Version 0.11.0 dazugekommen; lösen keinen Alarm aus, zählen nirgends mit, bleiben in Protokoll und Tabelle leer |
| Emissionsgrad je Messwerkzeug | Vorhanden | „eigenes ε“ in der Werkzeugkarte |
| Emissionsgrad aus bekannter Temperatur berechnen | Vorhanden | ab Version 0.9.0; `known.rs`, Reiter „Emission“; meldet zu kleinen Unterschied und unmögliche Angaben; mit echter Kamera noch nicht geprüft |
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
| Messwerkzeuge kopieren und einfügen | Vorhanden | ab Version 0.9.0; Strg+C, Strg+V oder Knopf in der Werkzeugkarte |
| Werkzeuge pixelgenau setzen | Vorhanden | ab Version 0.9.0; Pfeiltasten und Eingabefelder für die Position |
| Rückgängig und Wiederherstellen | Vorhanden | 100 Schritte für Messwerkzeuge und Emissionswerte |
| Alarmgrenzen oben/unten je Werkzeug | Vorhanden | sichtbar im Bild und unter „Ereignisse“ |
| Alarmgrenze auf Max, Mittel oder Min | Vorhanden | bei Bereichen und Linien, für jede Grenze getrennt; Vorgabe Max |
| Alarm erst nach einer Wartezeit | Vorhanden | ab Version 0.9.0; je Grenze 0 bis 3600 s, Vorgabe 0 |
| Alarm bei schneller Änderung | Teilweise | ab Version 0.9.0; `rate.rs`, 2 bis 1000 K/min, ab Werk aus; mit simuliertem Rauschen und simulierter Verschlusskorrektur getestet, mit echter Kamera noch nicht geprüft |
| Alarmton | Teilweise | umgesetzt, abschaltbar und quittierbar; am Lautsprecher noch nicht geprüft |
| Alarmprotokoll als Datei | Vorhanden | `alarm.rs`: eine Zeile je Alarm mit Dauer und Spitzenwert |
| Foto bei Alarm | Vorhanden | höchstens alle 10 Sekunden eines |
| Rohdaten bei Alarm mit Vorlauf | Vorhanden | ab Version 0.9.0; `event.rs`, bis 60 s vor dem Alarm, höchstens etwa 150 MB Arbeitsspeicher, ab Werk aus |

## Temperaturverlauf

| Funktion | Status | Hinweis |
|---|---|---|
| Kurven mehrerer Messwerkzeuge gleichzeitig | Vorhanden | höchstens 400 000 Werte je Kurve |
| Lange Verläufe verdichten statt kürzen | Vorhanden | ab Version 0.9.0; die letzten 200 000 Werte bleiben unverändert, davor bleiben je Zeitabschnitt der kleinste und der größte; Marken und Lücken bleiben |
| Eigene Skala für Differenzen | Vorhanden | rechts am Verlauf, auch im Messbericht |
| Zeitfenster, Anhalten, Ablesen mit der Maus | Vorhanden | |
| Marken mit Text im Verlauf | Vorhanden | ab Version 0.9.0; `marks.rs`, Knopf 📌 oder Taste M; auch im CSV-Export und Messbericht |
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
| Jedes Bild im Video und in seiner Messwert-CSV | Vorhanden | neu in Version 0.10.0; `video.rs`, gezeichnet wird neben dem Fenster in eigenen Fäden; ausgelassene Bilder werden gemeldet |
| Rohdaten-Aufzeichnung | Vorhanden | `.tcraw` |
| Zeitraffer für Rohdaten | Vorhanden | ab Version 0.9.0; ein Bild alle 0 bis 3600 s, ab Werk jedes Bild |
| Rohdaten verlustfrei verkleinern | Vorhanden | ab Version 0.11.0; `pack.rs`, ab Werk aus; mit künstlichem Rauschen von 0,04 bis 0,5 K 53 bis 72 % kleiner, mit echten Aufnahmen noch nicht gemessen |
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
| Übersicht der Aufnahmen mit Vorschaubildern | Vorhanden | ab Version 0.9.0; `gallery.rs`, Knopf 🗂; liest im Hintergrund |
| Viele Aufnahmen auf einmal auswerten | Vorhanden | ab Version 0.9.0; `batch.rs`, eine Zeile je Aufnahme, Export als CSV; liest im Hintergrund, abbrechbar |
| Große Serien öffnen | Vorhanden | ab Version 0.9.0; über 2 GB werden die Bilder erst beim Anzeigen gelesen |
| Emissionswerte nachträglich ändern | Vorhanden | |
| Verlauf über die ganze Aufnahme | Vorhanden | bei langen Aufnahmen bis zu 5000–10 000 Stützstellen |
| Bereichsanalyse und Histogramm | Vorhanden | alle Bereichsformen |
| Zwei Aufnahmen vergleichen (Differenzbild) | Vorhanden | `compare.rs`; auch mit einem gemerkten Bild |
| Messbericht | Vorhanden | `report.rs`: eine HTML-Datei, druckbar (auch als PDF) |
| Messbericht mit mehreren Bildern | Vorhanden | ab Version 0.9.0; bis 40 Bilder mit Überschrift und Bemerkung, vorn eine Übersicht |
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
| Vollbild mit Bild und großen Werten | Vorhanden | ab Version 0.9.0; `full.rs`, Knopf 🖥 oder F11, zurück mit Esc |
| Tastenkürzel | Vorhanden | Übersicht mit F1 |
| Hilfe im Programm | Vorhanden | F1 oder ❓ |
| Sprache Deutsch oder Englisch | Vorhanden | ab Version 0.8.0; Reiter „Bild“ → Oberfläche; `lang.rs` |
| Design hell, dunkel oder wie das System | Vorhanden | ab Version 0.8.0; Reiter „Bild“ → Oberfläche; `theme.rs` |
| Anordnung für kleine Fenster | Vorhanden | ab Version 0.8.0; bis 980 × 600 |

## Ideen für später

Noch nicht geplant, nur gesammelt. Die ausführliche Liste steht in [docs/IDEEN.md](docs/IDEEN.md):

- Messwerte an eine Hausautomation senden (I-13)
