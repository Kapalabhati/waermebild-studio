# Wärmebild-Studio – Handbuch

Version 0.6.0 · Stand Dezember 2026

## 1. Überblick

Wärmebild-Studio zeigt das Live-Bild einer USB-Wärmebildkamera (256 × 192 Pixel), misst
Temperaturen an frei gesetzten Punkten, Linien und Bereichen, zeichnet Bilder, Videos, Rohdaten
und Temperaturverläufe auf und wertet gespeicherte Aufnahmen nachträglich neu aus. Messwerte
können über das Netzwerk und den CAN-Bus ausgegeben werden.

Ohne angeschlossene Kamera startet das Programm mit einer Demo-Szene, sodass alle Funktionen
ausprobiert werden können.

## 2. Installation und Start

- `waermebild-studio.exe` herunterladen (GitHub → Releases) und doppelklicken; keine Installation.
- Die Kamera wird über den Windows-Kameratreiber (UVC) oder direkt per USB (libusbK/WinUSB)
  gefunden. Geeignet sind Kameras, die ein Bild aus Wärmebild- und Temperaturhälfte liefern
  (256 × 384).
- Ist mehr als eine Kamera angeschlossen, wird sie in der Geräteauswahl gewählt.
- **Kamera abgezogen?** Oben erscheint ein roter Streifen, und das Programm sucht dieselbe Kamera
  alle paar Sekunden, bis sie wieder da ist. Laufende Aufnahmen bleiben offen und gehen danach
  weiter, der Temperaturverlauf zeigt eine Lücke. **Nicht weiter suchen** oder **Trennen** beendet
  die Suche. Kommt 5 Sekunden lang kein Bild, steht das in der Statuszeile.

### Einstellungen

Darstellung, Emissionswerte, Messwerkzeuge mit Alarmgrenzen, Speicherort und die Optionen für
Aufnahme, Stream und CAN gelten beim nächsten Start wieder. Sie stehen in
`%APPDATA%\Waermebild-Studio\einstellungen.txt` auf diesem PC. Nicht gespeichert werden das
Passwort der Fernsteuerung und ob Stream, Fernsteuerung oder CAN-Ausgabe eingeschaltet waren; sie
sind nach jedem Start aus. Unbrauchbare Zeilen werden übergangen; eine ganz unlesbare Datei wird
als `einstellungen_defekt.txt` beiseitegelegt.

**Aufnahme → Einstellungen → Alles zurücksetzen …** stellt den Stand des ersten Starts wieder her,
auch die Messwerkzeuge.

## 3. Live-Bild

| Einstellung | Bedeutung |
|---|---|
| Palette | 8 Farbpaletten |
| Temperaturbereich | automatisch oder fest (von/bis); „Aktuellen Bereich übernehmen“ |
| Isotherme | Temperaturbereich farbig hervorheben |
| Markierungen | heißester Punkt, kältester Punkt und Bildmitte automatisch |
| Darstellung | Drehung, Spiegeln, Rauschfilter, Einheit (°C/°F/K) |
| Standbild | ⏸ hält das Bild an, um in Ruhe zu messen; Alarme, Verlauf, Protokoll, Video und Intervall-Fotos pausieren, die Rohdaten-Aufzeichnung läuft weiter |

## 4. Emissions- und Umgebungswerte

Die gemessene Temperatur hängt von der Oberfläche ab. Einstellbar sind:

- **Emissionsgrad ε** (direkt oder aus der Material-Liste)
- **Reflektierte Temperatur**, **Lufttemperatur**, **Entfernung**, **Luftfeuchte**
- **Korrektur (Offset)** für einen festen Abgleich
- „Zurücksetzen“ stellt ε 0,95 · 22 °C · 1 m wieder her.

Die Werte wirken sofort auf Live-Bild, Messwerkzeuge und Aufzeichnungen und lassen sich bei
gespeicherten Rohdaten nachträglich ändern.

## 5. Messwerkzeuge

| Werkzeug | Anzeige |
|---|---|
| Messpunkt | Temperatur an einem Pixel |
| Messlinie | Max, Mittel, Min entlang der Linie |
| Messbereich | Rechteck, Kreis oder Polygon; Max, Mittel, Min |

- Bis zu 16 Werkzeuge; setzen per Klick bzw. Ziehen ins Bild, verschieben, löschen.
- Bereichsform wählen: langer Klick oder Rechtsklick auf das Bereichs-Symbol.
- Bei Linien und Bereichen Max, Mittel und Min einzeln oder gemeinsam anzeigen.
- **Alarmgrenzen** je Werkzeug (oberer und unterer Grenzwert).
- **Bereichsanalyse**: Maximum, Minimum, Mittelwert, Median, Streuung (σ), Spannweite, Pixelzahl,
  Anteil über einer Schwelle; dazu ein **Histogramm**. Bei Kreis und Polygon zählen genau die Pixel
  innerhalb der Form.

## 6. Temperaturverlauf

Die Werte aller Messwerkzeuge werden fortlaufend als Kurve gezeigt. **CSV-Export** schreibt den
Verlauf mit Datum/Uhrzeit (auf die Millisekunde) und vergangenen Millisekunden. Das
fortlaufende **Temperatur-Protokoll** schreibt in einstellbarem Abstand in eine CSV-Datei.

## 7. Aufnehmen

| Funktion | Ergebnis |
|---|---|
| Foto aufnehmen | PNG mit Beschriftung |
| Intervall-Fotos | Fotoserie mit wählbarem Abstand und Anzahl |
| Video | AVI (MJPEG) |
| Rohdaten | `.tcraw` mit allen Temperaturwerten je Bild |
| Temperatur-Tabelle | `.csv` mit einem Wert je Pixel |

Die Beschriftung (Messwerte an den Werkzeugen, Farbskala mit Temperaturen, Datum/Uhrzeit,
Max/Min/Mitte) ist einzeln abschaltbar. Der Zielordner wird unter **Ändern …** gewählt und lässt
sich im Explorer öffnen. Darunter steht, wie viel Platz noch frei ist und wie lange er für Rohdaten
reicht.

### Damit nichts verloren geht

- **Laufend gesichert:** Rohdaten und CSV-Dateien erreichen etwa jede Sekunde den Datenträger, Videos
  etwa alle zwei Sekunden. Nach einem Absturz fehlt höchstens der letzte Moment.
- **Nach einem Absturz:** Der nächste Start ergänzt unterbrochene Videos, damit sie abspielbar sind,
  und nennt die geretteten Dateien.
- **Wenig Platz:** Unter 2 GB warnt das Programm. Unter 200 MB schließt es alle Aufnahmen ab und
  startet keine neuen; einzelne Fotos bleiben möglich.
- **Schreibfehler** (Datenträger voll oder entfernt) beenden die betroffene Aufnahme mit einer Meldung
  im roten Streifen. Eine Intervall-Serie endet erst, wenn drei Fotos hintereinander scheitern.
- **Lange Videos** gehen vor 2 GB in `…_teil2.avi`, `…_teil3.avi` weiter.
- **Nichts wird überschrieben:** Gibt es den Namen schon, folgt `_2`, `_3` …

## 8. Auswerten

- Fotos, Rohdaten-Aufnahmen, ganze Intervall-Serien und CSV-Tabellen öffnen – auch per Ziehen
  ins Fenster.
- Emissionswerte, Palette und Messwerkzeuge nachträglich ändern; die Temperaturen werden neu
  berechnet.
- Verlauf über die ganze Serie oder Aufnahme; ein Klick in die Kurve springt zum Bild.
  Mit ⏮ ⏭ von Bild zu Bild.
- **Beschädigte Dateien:** Ein halbes letztes Bild wird weggelassen. In einer Serie werden unlesbare
  Dateien übersprungen und unter „Ereignisse“ genannt.
- Mehrere Dateien liegen gemeinsam im Arbeitsspeicher (bis 2 GB). Lange Aufnahmen einzeln öffnen.

## 9. Netzwerk-Stream

Eingebauter Webserver (Port, Bildgröße und Bilder/s einstellbar; im ganzen Netz oder nur auf
diesem PC):

| Adresse | Inhalt |
|---|---|
| `/` | Live-Bild mit Beschriftung und aktuellen Messwerten |
| `/stream.mjpg` | Videostream, z. B. für VLC oder OBS |
| `/bild.jpg` | Einzelbild |
| `/werte.json` | Messwerte für eigene Auswertungen |
| `/steuerung` | Fernsteuerung (Passwort) |

Die **Fernsteuerung** erlaubt Palette, Temperaturbereich, Isotherme, Darstellung,
Emissionswerte, Messwerkzeuge sowie Foto, Intervall, Video, Rohdaten und Protokoll.
Das Passwort wird im Programm gesetzt und nicht gespeichert.

> Achtung: Die Übertragung ist unverschlüsseltes HTTP und das Ansehen ist ohne Passwort möglich.
> Nur in vertrauenswürdigen Netzen verwenden.

## 10. CAN-Bus

Messwerte zyklisch über einen PEAK PCAN-USB-Adapter senden (benötigt den PEAK-Treiber mit
PCAN-Basic), z. B. synchron zu Fahrzeug-Messdaten.

- Einstellbar: Kanal, Baudrate (5 kBit/s – 1 MBit/s), Basis-ID (hex), Standard-/Extended-ID,
  Zykluszeit.
- Belegung: je Botschaft vier Werte, signed 16 Bit, Intel, Faktor 0,1 °C. Zuerst Max/Min/Mitte/
  Mittel des Bildes, dann jedes Messwerkzeug (Bereiche und Linien mit Max, Mittel, Min).
  `0x8000` bedeutet „kein Wert“.
- **DBC exportieren** erzeugt die passende Beschreibungsdatei für CAN-Werkzeuge.

## 11. Dateiformate

**`.tcraw`** – Kopf: `TCRAW001`, Breite und Höhe (je u32, little-endian), 8 Byte reserviert.
Danach je Bild die Zeit in ms (f64) und die Rohwerte (u16, Kelvin × 64).

**Temperatur-Tabelle `.csv`** – eine Zeile pro Bildzeile, Werte in °C nach allen Korrekturen.

**Verlauf/Protokoll `.csv`** – Datum/Uhrzeit, vergangene Millisekunden, je Werkzeug eine Spalte.

## 12. Selbst bauen

Siehe README: `cargo build --release` mit Rust (MSVC-Toolchain) oder GNU-Toolchain mit
vollständigem `dlltool`.
