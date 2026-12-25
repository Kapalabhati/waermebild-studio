# Wärmebild-Studio – Ablaufplan

Reihenfolge der nächsten Arbeiten: zuerst Fehler und drohender Datenverlust, dann Nutzen im Alltag,
dann Komfort. Am Ende steht, was echte Geräte oder eine Entscheidung braucht. Den Stand aller
Funktionen zeigt der [Funktionsumfang](FUNKTIONSUMFANG.md).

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
| S06 | ⬜ | Alarmprotokoll | Beginn, Ende und Spitzenwert jedes Alarms in `check_alarms` sammeln und als CSV neben dem Temperatur-Protokoll schreiben; dazu Alarmton und wahlweise ein Foto | Test: Verlauf über und unter der Grenze ergibt genau eine Zeile mit richtigem Spitzenwert | mittel |
| S07 | ⬜ | Emissionswerte und Messwerkzeuge mit der Aufnahme speichern | Begleitdatei neben `.tcraw` im Format von `settings.rs`; beim Öffnen anbieten. Das Format `.tcraw` bleibt unverändert | Test: Aufnahme mit anderen Einstellungen öffnen, gleiche Temperaturen wie bei der Aufnahme | mittel |
| S08 | ⬜ | Messbericht | Neues Modul `report.rs`: eine HTML-Datei mit eingebettetem Bild, Messwerten, Verlauf, Emissionswerten und Notizfeld, druckbar aus dem Browser | Datei ohne Internet vollständig; Zahlen gleich der Anzeige | mittel |
| S09 | ⬜ | Zwei Aufnahmen vergleichen | Zweite Datei als Bezug laden (`FrameStore`), Differenzbild mit eigener Palette um 0 K, Werkzeuge zeigen A, B und Differenz | Test: Aufnahme gegen sich selbst ergibt überall 0 K | groß |
| S10 | ⬜ | Differenz zweier Messwerkzeuge | Neue Werkzeugart „ΔT“ mit zwei Verweisen; Verlauf, Alarm und CSV wie bei Punkten | Test mit bekanntem Temperaturverlauf | mittel |
| S11 | ⬜ | Alarme auch bei Standbild | In `incoming` hinter dem Standbild weiter messen, nur die Anzeige anhalten | Test: Grenzwert während des Standbilds löst Alarm aus | mittel |

## Phase C – Komfort

| Schritt | | Aufgabe | Umsetzung | Prüfung | Aufwand |
|---|---|---|---|---|---|
| S12 | ⬜ | Bedienhilfen | Tastenkürzel (Foto, Video, Standbild, Entf), Hilfe-Fenster mit Übersicht; Hinweis bei 16 Werkzeugen, gleiche Grenze in der Fernsteuerung | Kürzel wirken nicht beim Tippen in Textfeldern | klein |
| S13 | ⬜ | Werkzeuge bearbeiten und Rückgängig | Anfasser an Ecken und Rand in `image_view`; Stapel früherer Werkzeuglisten | Test: Löschen und Rückgängig stellt Werkzeug und Kurve her | mittel |
| S14 | ⬜ | Verlauf vergrößern | Mausrad und Ziehen in `chart.rs`, Doppelklick zurück | Ablesewerte gleich dem CSV-Export | mittel |
| S15 | ⬜ | Messvorlagen und eigene Materialien | Benannte Sätze aus Werkzeugen und Emissionswerten, eigene Materialzeilen in `settings.rs` | Vorlage nach Neustart unverändert | mittel |
| S16 | ⬜ | Emissionsgrad je Messwerkzeug | Eigene Umrechnungstabelle je Werkzeug, Auswahl in der Werkzeugkarte | Test: gleiches Bild, zwei Werkzeuge, zwei richtige Werte | mittel |
| S17 | ⬜ | Isotherme mit Bereich, Eingaben in der gewählten Einheit | „über“, „unter“, „zwischen“ in `process`; Eingabefelder rechnen über `TempUnit` um | Test der Umrechnung in beide Richtungen | klein |

## Phase D – braucht Geräte, Messungen oder eine Entscheidung

| Schritt | | Aufgabe | Umsetzung | Prüfung | Aufwand |
|---|---|---|---|---|---|
| S18 | ⬜ | Wiederverbinden am Gerät prüfen | Kamera bei laufender Aufnahme abziehen und wieder anstecken, mit beiden Anschlussarten | Aufnahme läuft in derselben Datei weiter | klein |
| S19 | ⬜ | Genauigkeit gegen ein Vergleichsthermometer prüfen | Messreihe bei mehreren Temperaturen und Emissionsgraden | Abweichungen im Handbuch angegeben | mittel |
| S20 | ⬜ | Verschlüsselte Fernsteuerung | Entscheidung über Zertifikate nötig; bis dahin nur in vertrauenswürdigen Netzen | Anmeldung über HTTPS | groß |
