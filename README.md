# Wärmebild-Studio

**Messen, aufzeichnen und auswerten mit einer USB-Wärmebildkamera.**
Wärmebild-Studio ist ein Desktop-Programm für Windows, das kleine USB-Wärmebildkameras
(256 × 192 Pixel) in ein vollwertiges Messwerkzeug verwandelt: Live-Bild mit bis zu 16
Messpunkten, -linien und -bereichen, Alarmgrenzen, Temperaturverlauf, Foto-, Intervall- und
Videoaufnahme, Rohdaten für die spätere Neuberechnung, Netzwerk-Stream mit Fernsteuerung und
Ausgabe der Messwerte auf den CAN-Bus. Die Oberfläche gibt es auf Deutsch und Englisch,
mit hellem und dunklem Design.

📖 [Handbuch](docs/HANDBUCH.md) · [User manual in English](docs/MANUAL.md)

![Wärmebild-Studio – Live-Bild mit Messwerkzeugen, Farbskala, Messwerten und Temperaturverlauf](docs/images/hauptfenster.png)

> Unabhängiges Projekt, nicht von einem Kamerahersteller.
> Ohne angeschlossene Kamera startet das Programm mit einer Demo-Szene – alle Funktionen lassen
> sich so ohne Hardware ausprobieren.

---

## Inhalt

- [Auf einen Blick](#auf-einen-blick)
- [Screenshots](#screenshots)
- [Funktionen im Detail](#funktionen)
- [Anwendungsbeispiele](#anwendungsbeispiele)
- [Herunterladen](#herunterladen) · [Kamera](#kamera) · [Selbst bauen](#selbst-bauen)
- [Dateiformate](#dateiformate) · [Aufbau des Quellcodes](#aufbau-des-quellcodes)
- [Dokumentation und SBOM](#dokumentation) · [Datenschutz](#datenschutz) · [Lizenz](#lizenz)

---

## Auf einen Blick

| | |
|---|---|
| **Kameras** | USB-Wärmebildkameras (UVC) mit 256 × 192 Pixeln, Bild aus Wärme- und Temperaturhälfte |
| **Messen** | Punkte, Linien, Rechteck-, Kreis- und Polygonbereiche, Differenzen, je mit Alarmgrenzen |
| **Korrektur** | Emissionsgrad (Materialliste mit 25 Einträgen), reflektierte Temperatur, Luft, Entfernung, Feuchte, Offset |
| **Aufnehmen** | Foto (PNG), Intervall-Fotos, Video (AVI/MJPEG), Rohdaten (`.tcraw`), CSV |
| **Auswerten** | Aufnahmen und Serien öffnen, mit neuen Einstellungen neu berechnen, vergleichen, als Video oder Messbericht ausgeben |
| **Schnittstellen** | Webserver mit MJPEG-Stream, JSON und Fernsteuerung · CAN-Bus (PEAK PCAN-USB) mit DBC-Export |
| **Einheiten** | °C, °F, K |
| **Oberfläche** | Deutsch oder Englisch, hell oder dunkel (Reiter „Bild“ → Oberfläche), auch für kleine Fenster ab 980 × 600 |
| **Plattform** | Windows 10/11, eine `.exe` ohne Installation |
| **Technik** | Rust 2021, egui/eframe 0.37, nokhwa (Windows-Kamera), rusb/libusb (USB direkt) |

## Screenshots

| | |
|---|---|
| ![Live-Bild einer echten Kamera](docs/images/live-kamera.png) | ![Messbereiche](docs/images/messbereiche.png) |
| **Live-Bild einer echten Kamera** – heißester und kältester Punkt sowie die Bildmitte werden automatisch markiert, Messpunkte und -bereiche zeigen ihre Werte direkt im Bild. | **Messbereiche als Rechteck, Kreis oder Polygon** – Auswahl über langen Klick oder Rechtsklick auf das Bereichs-Symbol. Rechts die Liste aller Messwerkzeuge mit Alarmgrenzen. |
| ![CAN-Bus](docs/images/can-bus.png) | ![Demo-Szene](docs/images/hauptfenster.png) |
| **CAN-Bus-Ausgabe** – Kanal, Baudrate, Basis-ID, ID-Format und Zykluszeit; die Belegung der Botschaften wird angezeigt und als DBC-Datei exportiert. | **Demo-Szene** ohne Kamera: Heizkörper, heiße Tasse und kalte Dose zum Ausprobieren aller Funktionen. |

## Funktionen

**Live-Bild**
- 8 Farbpaletten (Eisen, Regenbogen, Weiß = heiß, Schwarz = heiß, Lava, Arktis, Hoher Kontrast, Medizin), automatischer oder fester Temperaturbereich, Isotherme (über, unter, zwischen)
- heißester und kältester Punkt sowie die Bildmitte werden automatisch markiert
- Drehen, Spiegeln, Rauschfilter
- Emissionsgrad mit Material-Liste (von Haut 0,98 über Holz, Beton, Kreidespray bis Aluminium poliert 0,05), reflektierte Temperatur, Lufttemperatur, Entfernung,
  Luftfeuchte und Offset; eigene Materialien
- Standbild: nur die Anzeige hält an, Messung, Alarme und Aufnahmen laufen weiter
- Tastenkürzel und Hilfe im Programm (F1)
- *neu in Version 0.9.0:* Taupunkt als Isotherme, Farbbereich an der Farbskala ziehen, Farben nach Häufigkeit,
  Emissionsgrad aus einer bekannten Temperatur berechnen, Vollbild mit großen Messwerten (F11), Bild mit dem Mausrad
  vergrößern
- *ab Version 0.11.0:* Abgleich mit mehreren Messpunkten aus angezeigter und wahrer Temperatur

**Messen**
- bis zu 16 Messpunkte, Messbereiche und Messlinien, jeweils mit Alarmgrenzen
- Messbereiche als Rechteck, Kreis oder Polygon (Auswahl per langem Klick oder Rechtsklick
  auf das Bereichs-Symbol)
- bei Bereichen und Linien Max, Mittel und Min einzeln oder gleichzeitig anzeigen
- Differenz ΔT zwischen zwei Messwerkzeugen, eigener Emissionsgrad je Werkzeug
- Größe an Griffen ändern, rückgängig machen, Messvorlagen speichern
- Alarme mit Ton, Foto und Protokoll (Beginn, Dauer, Spitzenwert); bei Bereichen und Linien auf Max, Mittel oder Min
- Temperaturverlauf als Kurve, Export als CSV (Datum/Uhrzeit auf die Millisekunde und
  vergangene Millisekunden), mit dem Mausrad vergrößern; Differenzen mit eigener Skala rechts
- *neu in Version 0.9.0:* Marken mit Text im Verlauf, Wartezeit für Alarme, Werkzeuge kopieren und pixelgenau setzen,
  Alarm bei schneller Änderung (K je Minute); Verläufe über viele Tage behalten ihren Anfang, ältere Werte werden verdichtet

**Aufnehmen**
- Foto, Intervall-Fotos, Video (AVI/MJPEG)
- Bilder werden beschriftet: Messwerte an den Werkzeugen, Farbskala mit Temperaturen,
  Datum/Uhrzeit und Max/Min/Mitte (einzeln abschaltbar)
- Rohdaten-Aufzeichnung (`.tcraw`) samt Emissionswerten und Messwerkzeugen, Temperatur-Tabelle pro Bild (`.csv`)
- *neu in Version 0.9.0:* Zeitraffer für Rohdaten, ein Bild alle 0 bis 3600 Sekunden; Rohdaten bei Alarm mit bis zu 60 Sekunden
  Vorlauf
- *ab Version 0.11.0:* Rohdaten verlustfrei verkleinern (ab Werk aus)
- *neu in Version 0.10.0:* jedes Bild der Kamera im Video und in dessen Messwert-Datei, auch wenn das Fenster beschäftigt ist
- fortlaufendes Temperatur-Protokoll als CSV
- lange Videos werden vor 2 GB in einer neuen Datei fortgesetzt

**Sicher aufzeichnen**
- Aufnahmen werden laufend auf den Datenträger geschrieben; nach einem Absturz ergänzt der
  nächste Start unterbrochene Videos, sodass sie abspielbar sind
- wird der Speicherplatz knapp, warnt das Programm und schließt die Aufnahmen rechtzeitig ab
- eine abgezogene Kamera wird gesucht und wieder verbunden, laufende Aufnahmen gehen weiter
- vorhandene Aufnahmen werden nie überschrieben; beschädigte Dateien werden so weit wie
  möglich gelesen

**Einstellungen**
- Darstellung, Emissionswerte, Messwerkzeuge mit Alarmgrenzen und Aufnahme-Optionen gelten
  beim nächsten Start wieder (Textdatei auf dem eigenen PC, ohne das Passwort der Fernsteuerung)

**Netzwerk-Stream**
- eingebauter Webserver: Live-Bild mit Beschriftung und aktuelle Messwerte im Browser,
  auf jedem Gerät im selben Netz (oder nur auf diesem PC)
- `/stream.mjpg` für VLC oder OBS, `/bild.jpg` als Einzelbild, `/werte.json` für eigene Auswertungen
- Port, Bildgröße und Bilder pro Sekunde einstellbar; das Ansehen geht ohne Passwort, daher
  nur in vertrauenswürdigen Netzen verwenden
- **Fernsteuerung** unter `/steuerung`, geschützt durch ein Passwort, das im Programm gesetzt
  wird: Palette, Temperaturbereich, Isotherme, Darstellung, Emissionswerte, Messwerkzeuge
  setzen (Klick bzw. Ziehen ins Bild), ändern und löschen, Foto, Intervall, Video, Rohdaten
  und Protokoll starten. Die Übertragung ist unverschlüsseltes HTTP; das Passwort wird nicht
  gespeichert

**CAN-Bus**
- Messwerte zyklisch auf den CAN-Bus senden (PEAK PCAN-USB, benötigt den PEAK-Treiber
  mit PCAN-Basic), z. B. um sie synchron mit Fahrzeug-Messdaten aufzuzeichnen
- Kanal, Baudrate (5 kBit/s – 1 MBit/s), Basis-ID, Standard-/Extended-ID und Zykluszeit einstellbar
- Belegung: je Botschaft vier Werte, signed 16 Bit, Intel, Faktor 0,1 °C; zuerst Max/Min/Mitte/
  Mittel des Bildes, dann jedes Messwerkzeug (Bereiche und Linien mit Max, Mittel, Min);
  `0x8000` = kein Wert
- Export der passenden DBC-Datei

**Auswerten**
- Fotos, Rohdaten-Aufnahmen, ganze Intervall-Serien und CSV-Tabellen öffnen
  (auch per Ziehen ins Fenster)
- Emissionswerte, Palette und Messwerkzeuge nachträglich ändern, die Temperaturen
  werden neu berechnet
- Temperaturverlauf über die ganze Serie oder Aufnahme; Klick in die Kurve springt zum Bild
- zwei Aufnahmen vergleichen: Differenzbild und Differenz je Messwerkzeug
- Messbericht als druckbare HTML-Datei, die ohne Internet auskommt
- *neu in Version 0.9.0:* Übersicht der Aufnahmen mit Vorschaubildern, Messbericht mit mehreren Bildern,
  viele Aufnahmen auf einmal auswerten (Tabelle mit einer Zeile je Aufnahme), Serien über 2 GB öffnen
- Aufnahme als Video oder Einzelbilder ausgeben
- Histogramm und Bereichsanalyse (Maximum, Minimum, Mittelwert, Median, Streuung, Spannweite,
  Anteil über einer Schwelle)

## Anwendungsbeispiele

| Aufgabe | So geht's |
|---|---|
| **Heizung / Gebäude prüfen** | Emissionsgrad „Putz“ oder „Ziegel“ wählen, Isotherme auf die kritische Temperatur setzen, Foto mit Farbskala speichern. |
| **Elektronik überwachen** | Messbereich über das Bauteil legen, obere Alarmgrenze setzen, Protokoll starten – der Verlauf läuft als CSV mit. |
| **Aufwärmverhalten aufzeichnen** | Intervall-Fotos (z. B. alle 5 s) plus Rohdaten; später die Serie öffnen und den Verlauf jedes Punktes auswerten. |
| **Prüfstand / Fahrzeug** | CAN-Ausgabe einschalten, DBC exportieren und im Messsystem einbinden – Temperaturen laufen synchron mit den übrigen Kanälen. |
| **Fernbeobachtung** | Netzwerk-Stream einschalten und im Browser oder in OBS/VLC ansehen; über `/steuerung` mit Passwort fernbedienen. |

## Dokumentation

| Dokument | Inhalt |
|---|---|
| [docs/HANDBUCH.md](docs/HANDBUCH.md) | Ausführliche Bedienungsanleitung, auch zum richtigen Messen (Emissionsgrad, Spiegelungen, Abstand) |
| [docs/MANUAL.md](docs/MANUAL.md) | Dieselbe Anleitung auf Englisch |
| [FUNKTIONSUMFANG.md](FUNKTIONSUMFANG.md) | Alle Funktionen mit Stand |
| [ABLAUFPLAN.md](ABLAUFPLAN.md) | Was als Nächstes geplant ist |
| [docs/IDEEN.md](docs/IDEEN.md) | Ideen für später mit Nutzen und Aufwand |
| [docs/SBOM.md](docs/SBOM.md) | Software-Stückliste (Bibliotheken und Lizenzen) |
| [sbom.cdx.json](sbom.cdx.json) | SBOM maschinenlesbar (CycloneDX 1.5) |

## Herunterladen

Die fertige `waermebild-studio.exe` gibt es unter **Releases**. Sie läuft ohne Installation:
herunterladen und doppelklicken. Sie wird auf GitHub aus diesem Quellcode gebaut
(siehe [Code-Signierung](#code-signierung--code-signing-policy)).

> **Bitte auf 0.12.0 aktualisieren:** Bis Version 0.11.0 zeigte das Programm bei sehr kleinem Emissionsgrad oder zu hoher reflektierter Temperatur unmögliche Werte wie −272 °C, und Messwerkzeuge blieben beim Drehen des Bildes an der falschen Stelle stehen. Bis Version 0.10.0 maß das Rauschfilter nach dem Drehen oder Spiegeln kurz falsch, und beim Öffnen einer Datei konnten deren Werte in ein laufendes Protokoll geraten. Bis Version 0.9.0 bekamen Zeilen im Protokoll die Zeit der Verarbeitung statt der Aufnahme, und nach langer Pause fehlten Punkte im Verlauf. Bis Version 0.8.0 fehlten bei stark beschäftigtem Fenster Bilder in Verlauf und
> Protokoll, und kurze Alarme konnten ausbleiben. Bis Version 0.7.1 konnten in kleinen Fenstern Knöpfe verdeckt sein.
> In Version 0.7.0 standen im CSV-Protokoll Werte in °F unter einer °C-Überschrift,
> wenn die Einheit während der Aufzeichnung umgestellt wurde. Außerdem konnte das Programm beim Öffnen größerer Bilder
> abstürzen. In Version 0.6.0 konnten zusätzlich Spalten verrutschen, wenn während der Aufzeichnung ein Messwerkzeug
> gelöscht wurde. Solche Protokolle bitte prüfen.
>
> **Auswertungen aus 0.5.0 prüfen:** In Version 0.5.0 wertete die Bereichsanalyse (Kennzahlen und Histogramm) bei
> Kreis und Polygon das ganze Bild aus. Dort abgelesene Werte waren falsch. Werkzeugliste und Temperaturverlauf
> waren nicht betroffen.

## Kamera

Unterstützt werden Kameras, die sich als USB-Videogerät (UVC) melden und ein Bild aus
Wärmebild- und Temperaturhälfte liefern (256 × 384). Das Programm
findet sie über den Windows-Kameratreiber oder direkt per USB (für Geräte mit
libusbK/WinUSB-Treiber).

## Selbst bauen

Benötigt wird [Rust](https://rustup.rs). Mit der MSVC-Toolchain (Visual Studio Build Tools):

```
cargo build --release
```

Mit der GNU-Toolchain ohne Visual Studio braucht rustc ein vollständiges `dlltool`, z. B. aus
[WinLibs](https://winlibs.com). Dafür im Projekt eine Datei `.cargo/config.toml` anlegen:

```toml
[target.x86_64-pc-windows-gnu]
rustflags = ["-C", "dlltool=C:/Pfad/zu/mingw64/bin/dlltool.exe"]
```

Das Programm liegt danach unter `target/release/waermebild-studio.exe`.

## Dateiformate

- **`.tcraw`**: Kopf mit `TCRAW001`, Breite und Höhe (je u32, little-endian), 8 Byte reserviert;
  danach je Bild die Zeit in ms (f64) und die Rohwerte (u16, Kelvin × 64); verkleinerte Dateien beginnen mit `TCRAW002`,
  siehe [Handbuch](docs/HANDBUCH.md#18-dateien-und-formate)
- **`.tcraw.txt`**: Startzeit, Emissionswerte, Messwerkzeuge und Abgleich zur Aufnahme als lesbarer Text
- **Temperatur-Tabelle `.csv`**: eine Zeile pro Bildzeile, Werte in °C nach allen Korrekturen

## Aufbau des Quellcodes

```
src/
├── main.rs       Programmstart, Kommandozeile (--screenshot, --size, --lang, --theme)
├── app.rs        Hauptfenster, Messwerkzeuge, Aufnahme, Auswertung
├── app/          alarm (Alarme), batch (viele Aufnahmen auswerten), calib (Abgleich), compare (Vergleich), edit (Griffe, Rückgängig, ΔT), event (Rohdaten bei Alarm),
│                 export (Video/Bilder), full (Vollbild), gallery (Übersicht), known (ε aus Temperatur),
│                 marks (Marken), rate (schnelle Änderung), scale (Farbskala), video (Videobilder), zoom (Vergrößern),
│                 help (Tasten, Hilfe), report (Messbericht), session (Begleitdatei, Vorlagen, Materialien)
├── camera.rs     Kamera über den Windows-Kameratreiber (UVC) und Demo-Quelle
├── usbcam.rs     Kamera direkt per USB (libusbK/WinUSB)
├── thermal.rs    Rohwerte → Temperatur, Emissionskorrektur, Paletten, Materialliste
├── calib.rs      Abgleich mit mehreren Messpunkten
├── overlay.rs    Beschriftung der Bilder (Messwerte, Farbskala, Zeit)
├── chart.rs      Temperaturverlauf
├── record.rs     Foto, Video (AVI/MJPEG), Rohdaten, CSV, Protokoll
├── pack.rs       Rohbilder verlustfrei verkleinern
├── recovery.rs   Aufnahmen nach einem Absturz vervollständigen
├── settings.rs   Einstellungsdatei
├── lang.rs       Sprache der Oberfläche, englische Texte in lang/en.rs
├── theme.rs      Farben für helles und dunkles Design
├── stream.rs     Webserver: Live-Seite, MJPEG, JSON, Fernsteuerung
├── control.html  Fernsteuerungs-Seite
├── can.rs        CAN-Ausgabe über PCAN-Basic, DBC-Export
└── sim.rs        Demo-Szene
examples/usbprobe.rs  USB-Diagnose
```

## Datenschutz

Das Programm sendet keine Daten an andere Rechner im Netzwerk oder im Internet, außer der
Benutzer richtet das ausdrücklich ein: Der Netzwerk-Stream (eingebauter Webserver) und die
Ausgabe auf den CAN-Bus sind standardmäßig aus und werden nur im Programm eingeschaltet.
Es gibt keine Telemetrie und keine Update-Prüfung.

## Code-Signierung / Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by
[SignPath Foundation](https://signpath.org/).

Kostenlose Code-Signierung durch SignPath.io, Zertifikat von der SignPath Foundation.
Signiert werden nur Programmdateien, die von GitHub Actions aus diesem Repository gebaut
wurden ([Release-Workflow](.github/workflows/release.yml)); jede Signierung wird von Hand
freigegeben.

**Team / Rollen**

- Committer und Reviewer: [kapalabathi](https://github.com/kapalabathi)
- Approver: [kapalabathi](https://github.com/kapalabathi)

**Datenschutz / Privacy:** This program will not transfer any information to other networked
systems unless specifically requested by the user or the person installing or operating it
(siehe [Datenschutz](#datenschutz)).

## Lizenz

[MIT](LICENSE). Mitgelieferte Bibliotheken stehen unter eigenen Open-Source-Lizenzen,
u. a. libusb (LGPL-2.1).
