# Wärmebild-Studio – Funktionsumfang

Stand: Dezember 2026, Version 0.6.0. Was als Nächstes geplant ist, steht im [Ablaufplan](ABLAUFPLAN.md).

**61 Funktionen: 40 vorhanden, 6 teilweise, 15 offen.**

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
| Isotherme | Teilweise | nur „alles über“; kein Bereich von–bis, kein „alles unter“ |
| Drehen, Spiegeln, Rauschfilter, Interpolation | Vorhanden | |
| Standbild | Vorhanden | Rohdaten-Aufzeichnung läuft weiter; Alarme pausieren |
| Einheiten °C, °F, K | Teilweise | Alarmgrenzen und Emissionswerte werden immer in °C eingegeben |

## Temperaturberechnung

| Funktion | Status | Hinweis |
|---|---|---|
| Emissionsgrad mit Materialliste | Vorhanden | 25 Einträge |
| Eigene Materialien anlegen | Offen | |
| Reflektierte Temperatur, Luft, Entfernung, Feuchte, Offset | Vorhanden | Luftweg als Näherung für 8–14 µm |
| Emissionsgrad je Messwerkzeug | Offen | bisher ein Wert für das ganze Bild |
| Tests der Berechnung | Vorhanden | Vergleich mit unabhängig gerechnetem Strahlungsmodell |

## Messen

| Funktion | Status | Hinweis |
|---|---|---|
| Messpunkte (3×3-Mittel) | Vorhanden | |
| Messlinien mit Profil | Vorhanden | Profil im Fenster „Auswertung“ |
| Messbereiche Rechteck, Kreis, Polygon | Vorhanden | |
| Max, Mittel, Min je Linie/Bereich | Vorhanden | |
| Obergrenze von 16 Werkzeugen | Teilweise | ohne Hinweis beim Erreichen; die Fernsteuerung prüft sie nicht |
| Differenz zwischen zwei Messwerkzeugen (ΔT) | Offen | |
| Größe eines vorhandenen Werkzeugs ändern | Offen | nur verschieben oder neu zeichnen |
| Rückgängig | Offen | gelöschte Werkzeuge sind weg |
| Alarmgrenzen oben/unten je Werkzeug | Vorhanden | sichtbar im Bild und unter „Ereignisse“ |
| Alarmton | Offen | |
| Alarmprotokoll als Datei | Offen | Ereignisse stehen nur im Fenster (letzte 300) |
| Foto bei Alarm | Offen | |

## Temperaturverlauf

| Funktion | Status | Hinweis |
|---|---|---|
| Kurven mehrerer Messwerkzeuge gleichzeitig | Vorhanden | bis 400 000 Werte je Kurve |
| Zeitfenster, Anhalten, Ablesen mit der Maus | Vorhanden | |
| Export als CSV | Vorhanden | Millisekunden, deutsches Excel wählbar |
| In die Kurve hineinzoomen | Offen | nur feste Zeitfenster |
| Fortlaufendes Protokoll in eine Datei | Vorhanden | |

## Aufnehmen

| Funktion | Status | Hinweis |
|---|---|---|
| Foto (PNG) mit Beschriftung | Vorhanden | |
| Rohdaten und Temperatur-Tabelle zum Foto | Vorhanden | |
| Intervall-Fotos | Vorhanden | eigener Ordner je Serie |
| Video (AVI/MJPEG) mit Messwert-CSV | Vorhanden | Teilung vor 2 GB |
| Rohdaten-Aufzeichnung | Vorhanden | `.tcraw` |
| Emissionswerte und Messwerkzeuge in der Aufnahme speichern | Offen | beim Öffnen gelten die aktuellen Einstellungen |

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
| Mehrere benannte Messvorlagen | Offen | |

## Auswerten

| Funktion | Status | Hinweis |
|---|---|---|
| Rohdaten, Fotos, Serien und Tabellen öffnen, auch per Ziehen | Vorhanden | |
| Emissionswerte nachträglich ändern | Vorhanden | |
| Verlauf über die ganze Aufnahme | Vorhanden | bei langen Aufnahmen bis zu 5000–10 000 Stützstellen |
| Bereichsanalyse und Histogramm | Vorhanden | alle Bereichsformen |
| Zwei Aufnahmen vergleichen (Differenzbild) | Offen | |
| Messbericht (HTML oder PDF) | Offen | |
| Aufnahme als Video oder Bilder ausgeben | Teilweise | über Wiedergabe mit laufender Video-Aufnahme |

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
| Tastenkürzel für Foto, Video, Standbild | Offen | |
| Hilfe im Programm | Offen | bisher nur das Handbuch |
