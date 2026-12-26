# Wärmebild-Studio – Ablaufplan

Reihenfolge der nächsten Arbeiten: zuerst Fehler und drohender Datenverlust, dann Nutzen im Alltag,
dann Komfort. Am Ende steht, was echte Geräte oder eine Entscheidung braucht. Den Stand aller
Funktionen zeigt der [Funktionsumfang](FUNKTIONSUMFANG.md). Weitere Vorschläge, die noch nicht eingeplant sind, sammelt [docs/IDEEN.md](docs/IDEEN.md).

Legende: ✅ erledigt · 🟡 teilweise · ⬜ offen

## Phase A – Fehler und Datenverlust

| Schritt | | Aufgabe | Umsetzung | Prüfung | Aufwand |
|---|---|---|---|---|---|
| S01 | ✅ | Schreibfehler, volle Datenträger und gleiche Dateinamen dürfen keine Aufnahme kosten | `record.rs`: jeder Schreibvorgang meldet Fehler, neue Dateien ersetzen nie vorhandene, `free_space`. `app.rs`: `check_disk` warnt und schließt Aufnahmen ab, roter Hinweisstreifen | Tests mit abgelehnten Schreibvorgängen, simuliertem Platzmangel und drei Fotos in einer Sekunde | mittel |
| S02 | ✅ | Absturz während der Aufnahme überstehen | Rohdaten und CSV jede Sekunde sichern, AVI-Kopf alle zwei Sekunden, Teilung vor 2 GB; `recovery.rs` merkt sich laufende Aufnahmen und ergänzt sie beim nächsten Start | Tests mit abgeschnittenen Videos; Programm mitten in der Aufnahme hart beendet, Video danach vollständig lesbar | mittel |
| S03 | ✅ | Abgezogene Kamera wieder verbinden | `camera.rs`: Befehl `Reopen` öffnet nur die vermisste Kamera; `app.rs`: Aufnahmen und Verlauf bleiben erhalten | Tests des Ablaufs mit simulierten Kamera-Meldungen; Prüfung am Gerät siehe S18 | mittel |
| S04 | ✅ | Auswertung absichern: beschädigte Dateien und Temperaturberechnung | `record.rs`: unsinnige Zeiten, halbe Bilder, fremde Zeichensätze und kaputte Serien-Dateien abfangen; `thermal.rs`: Tests gegen ein unabhängig gerechnetes Strahlungsmodell; Bereichsanalyse für Kreis und Polygon berichtigt | Tests mit jeder möglichen Abschneidestelle einer Datei; Abweichung der Temperatur unter 0,05 °C | mittel |

## Phase B – Nutzen im Alltag

| Schritt | | Aufgabe | Umsetzung | Prüfung | Aufwand |
|---|---|---|---|---|---|
| S05 | ✅ | Einstellungen und Messwerkzeuge merken | `settings.rs`: lesbare Textdatei, einzelne kaputte Zeilen werden übergangen; Zurücksetzen im Reiter „Aufnahme“ | Test: Neustart liefert denselben Stand, Passwort steht nicht in der Datei | mittel |
| S06 | 🟡 | Alarmprotokoll | `app/alarm.rs`: eine CSV-Zeile je Alarm mit Beginn, Ende, Grenze und Spitzenwert, sofort und laufend gesichert; Alarmton mit „Ton aus“, Foto höchstens alle 10 s | Tests zu Zeilenzahl, Dauer, Spitzenwert, Schreibfehler und Wiederholung des Tons; Hörprobe am PC steht aus (S21) | mittel |
| S07 | ✅ | Emissionswerte und Messwerkzeuge mit der Aufnahme speichern | `app/session.rs`: Begleitdatei `.tcraw.txt` beim Start und Ende der Aufzeichnung; beim Öffnen „Übernehmen“ oder „Aktuelle behalten“. `.tcraw` unverändert | Test: gleiche Temperaturen wie bei der Aufnahme; ohne oder mit kaputter Begleitdatei öffnet die Aufnahme wie bisher | mittel |
| S08 | ✅ | Messbericht | `app/report.rs`: eine HTML-Datei mit Bild, Werten, Grenzen, Verlauf, Alarmen, Einstellungen und Bemerkungen | Test: gleiche Zahlen wie die Anzeige, keine Verweise nach außen; im Browser angesehen und als PDF gedruckt | mittel |
| S09 | ✅ | Zwei Aufnahmen vergleichen | `app/compare.rs`: gezeigtes Bild minus Vergleichsaufnahme oder gemerktes Bild, eigenes Fenster mit Palette um 0 K; speichern als Bild und Tabelle | Test: Bild gegen sich selbst ergibt überall 0 K; Werkzeuge zeigen beide Werte und die Differenz | groß |
| S10 | ✅ | Differenz zweier Messwerkzeuge | Werkzeugart „Differenz“ mit zwei Verweisen; alle Messwerte entstehen in `measure_tools` | Test: Differenz der Hauptwerte, ohne Nullpunkt-Versatz in °F | mittel |
| S11 | ✅ | Alarme auch bei Standbild | Gemessen wird immer live; das Fenster tauscht für die Anzeige das angehaltene Bild ein | Test: Grenzwert während des Standbilds löst Alarm aus, die Anzeige bleibt stehen | mittel |

## Phase C – Komfort

| Schritt | | Aufgabe | Umsetzung | Prüfung | Aufwand |
|---|---|---|---|---|---|
| S12 | ✅ | Bedienhilfen | `app/help.rs`: Tastenkürzel, Hilfe-Fenster; Hinweis bei 16 Werkzeugen, auch in der Fernsteuerung | Tests: Kürzel wirken, aber nicht beim Tippen in Textfeldern | klein |
| S13 | ✅ | Werkzeuge bearbeiten und Rückgängig | `app/edit.rs`: Griffe am angeklickten Werkzeug, Rückgängig und Wiederherstellen für Werkzeuge und Emissionswerte | Test: Löschen und Rückgängig stellt Werkzeug und Kurve her | mittel |
| S14 | ✅ | Verlauf vergrößern | `chart.rs`: Mausrad, Ziehen, Doppelklick; je Pixelspalte kleinster und größter Wert | Tests: Zeit unter dem Mauszeiger bleibt stehen, einzelne Spitzen verschwinden nicht | mittel |
| S15 | ✅ | Messvorlagen und eigene Materialien | `app/session.rs`: Vorlagen als Textdateien im Einstellungsordner, eigene Materialien in der Einstellungsdatei | Test: nach Neustart unverändert | mittel |
| S16 | ✅ | Emissionsgrad je Messwerkzeug | Eigene Umrechnungstabelle je Emissionsgrad (`LutCache`), „eigenes ε“ in der Werkzeugkarte | Test: gleicher Wert wie das ganze Bild mit diesem Emissionsgrad | mittel |
| S17 | ✅ | Isotherme mit Bereich, Eingaben in der gewählten Einheit | `IsoMode` über/unter/zwischen; Eingabefelder rechnen über `TempUnit` um | Tests der Umrechnung in beide Richtungen und der gefärbten Pixel | klein |
| S22 | ✅ | Aufnahme als Video oder Bilder ausgeben | `app/export.rs`: jedes Bild der geöffneten Aufnahme mit den jetzigen Einstellungen, Uhrzeit der Aufnahme im Bild | Test: Bildzahl und Geschwindigkeit im Video, Abbruch hinterlässt lesbare Dateien | mittel |
| S23 | ✅ | Differenzen auf eigener Achse | `chart.rs`: Kurven in K (bei °F in °F) mit eigener Skala am rechten Rand, ebenso im Messbericht; ohne Differenz-Kurve keine rechte Skala | Tests: kleine Differenzen neben hohen Temperaturen nutzen die Höhe, die Temperaturskala ändert sich nicht | klein |
| S24 | ✅ | Alarmgrenze wählbar auf Max, Mittel oder Min | Auswahl „zählt:“ je Werkzeug und Grenze, Vorgabe Maximum; auch in Protokoll, Bericht, Webseite, Fernsteuerung, Begleitdatei und Vorlagen | Tests je Kennwert und Grenze, beide Grenzen zugleich, alte Dateien, unveränderte Vorgabe | klein |
| S25 | ✅ | Sprache Deutsch oder Englisch, Design hell oder dunkel | `lang.rs`, `lang/en.rs`, `theme.rs`: Reiter „Bild“ → Oberfläche, sofort wirksam und gespeichert; Dateien bleiben in jeder Sprache gleich; Webseiten folgen dem Browser | Tests zu fehlenden Übersetzungen, Platzhaltern und Kontrast; Bildschirmfotos in beiden Sprachen und Designs | groß |
| S26 | ✅ | Kleine Fenster | `app.rs`: Knöpfe, Werkzeugleiste und Kurvennamen brechen um; kleinstes Fenster 980 × 600 | Bildschirmfotos von 1024 × 768 bis 1440 × 900 in beiden Sprachen | klein |

## Phase D – braucht Geräte, Messungen oder eine Entscheidung

| Schritt | | Aufgabe | Umsetzung | Prüfung | Aufwand |
|---|---|---|---|---|---|
| S18 | ⬜ | Wiederverbinden am Gerät prüfen | Kamera bei laufender Aufnahme abziehen und wieder anstecken, mit beiden Anschlussarten | Aufnahme läuft in derselben Datei weiter | klein |
| S19 | ⬜ | Genauigkeit gegen ein Vergleichsthermometer prüfen | Messreihe bei mehreren Temperaturen und Emissionsgraden | Abweichungen im Handbuch angegeben | mittel |
| S20 | ⬜ | Verschlüsselte Fernsteuerung | Entscheidung über Zertifikate nötig; bis dahin nur in vertrauenswürdigen Netzen | Anmeldung über HTTPS | groß |
| S21 | ⬜ | Alarmton anhören | „Ton testen“ im Reiter „Messwerte“, dann einen echten Alarm auslösen | Ton hörbar, wiederholt sich, „Ton aus“ wirkt | klein |

## Prüfliste für die Arbeit am Gerät

- **Kamera (S18):** bei laufender Rohdaten- und Video-Aufnahme abziehen und wieder anstecken, einmal je Anschlussart.
- **Genauigkeit (S19):** ε 0,95-Klebeband auf eine Fläche kleben und gegen ein Kontaktthermometer messen; danach dieselbe Fläche ohne Band mit „eigenes ε“ abgleichen.
- **Alarmton (S21):** „Ton testen“ drücken; Grenze an einem Messpunkt überschreiten.
- **Standbild:** anhalten, dann einen Messpunkt erwärmen; Alarm und Verlauf müssen weiterlaufen.
- **CAN:** Werkzeugart „Differenz“ im exportierten DBC und im Messsystem ansehen (Einheit K).
