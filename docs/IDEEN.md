# Wärmebild-Studio – Ideen für später

Stand: Dezember 2026. Diese Sammlung enthält nur Dinge, die es im Programm noch **nicht** gibt und die auch nicht schon im
[Ablaufplan](../ABLAUFPLAN.md) stehen. Was vorhanden ist, zeigt der [Funktionsumfang](../FUNKTIONSUMFANG.md).

**Aufwand:** klein = wenige Stunden · mittel = einige Tage · groß = mehr als eine Woche (grobe Schätzung).
**Nötig:** „nichts“ heißt: kann mit der Demo-Szene oder gespeicherten Aufnahmen entwickelt werden.

## Die fünf Empfehlungen

| Rang | Idee | Warum zuerst |
|---|---|---|
| 1 | **I-01** Emissionsgrad aus bekannter Temperatur berechnen | Ein falscher Emissionsgrad ist die häufigste Fehlerquelle. Das Programm kann ihn aus einer Vergleichsmessung selbst ausrechnen. |
| 2 | **I-07** Aufzeichnung bei Alarm mit Vorlauf | Seltene Ereignisse sind mit allen Messwerten festgehalten, auch die Sekunden davor. |
| 3 | **I-15** Bild vergrößern | Kleine Bauteile auf Platinen lassen sich genauer treffen. |
| 4 | **I-02** Farbbereich an der Farbskala ziehen | Der wichtigste Handgriff beim Betrachten geht dann direkt am Bild. |
| 5 | **I-08** Taupunkt anzeigen | Schimmelgefährdete Stellen sind ohne Nachrechnen zu sehen. Lufttemperatur und Feuchte sind schon einstellbar. |

## Schnelle Gewinne

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-01 | Emissionsgrad aus bekannter Temperatur berechnen | Ein Kontaktthermometer genügt, um den richtigen Wert zu finden. | `thermal.rs`: Rechenweg nach ε auflösen; Eingabe „wahre Temperatur“ im Reiter „Emission“ und am Werkzeug (`app.rs`). | klein | nichts; Erprobung am Gerät |
| I-02 | Farbbereich an der Farbskala ziehen | Kontrast und Helligkeit sind mit einem Griff eingestellt. | `app.rs` image_view: Griffe oben und unten an der Skala setzen den festen Bereich. | klein | nichts |
| I-03 | Alarm erst nach einer Wartezeit | Kurze Ausreißer lösen keinen Alarm aus. | Zeitangabe je Grenze in `app/alarm.rs`; Vorgabe 0 s wie bisher. | klein | nichts |
| I-04 | Messwerkzeuge kopieren und einfügen | Gleiche Bauteile bekommen gleiche Bereiche und Grenzen. | `app/edit.rs`: Strg+C und Strg+V für das angeklickte Werkzeug. | klein | nichts |
| I-05 | Marken im Verlauf setzen | „Heizung ein“ steht später genau an der richtigen Stelle der Kurve. | `chart.rs`: Zeitmarken mit Text; auch in CSV und Messbericht (`app/report.rs`). | klein | nichts |
| I-06 | Farben gleichmäßig nach Häufigkeit verteilen | Kleine Unterschiede bleiben sichtbar, auch wenn etwas sehr Heißes im Bild ist. | `app.rs` evaluate: zweite Farbzuordnung über das Histogramm, wählbar im Reiter „Bild“; Messwerte bleiben gleich. | klein | nichts |

## Neue Funktionen

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-07 | Aufzeichnung bei Alarm mit Vorlauf | Ein seltenes Ereignis ist mit den Sekunden davor als Rohdaten gespeichert. | `app.rs` incoming: die letzten Bilder im Speicher halten (30 s sind etwa 75 MB); `app/alarm.rs` startet und beendet die Aufnahme. | mittel | nichts |
| I-08 | Taupunkt anzeigen | Stellen, an denen Feuchte kondensieren kann, leuchten im Bild auf. | `thermal.rs` berechnet den Taupunkt aus Lufttemperatur und Feuchte; neue Wahl bei der Isotherme (`app.rs` tab_image). | klein | nichts |
| I-09 | Zeitraffer für Rohdaten | Mehrtägige Vorgänge passen in eine einzige, auswertbare Datei. | `app.rs`: nur jedes n-te Bild oder ein Bild alle n Sekunden an den RawWriter geben; das Format speichert die Zeit je Bild bereits. | klein | nichts |
| I-10 | Alarm bei schneller Änderung | Ein Bauteil, das plötzlich heiß wird, fällt auf, bevor die Grenze erreicht ist. | Änderung je Minute in `app/alarm.rs` aus den letzten Messwerten; Grenze am Werkzeug. | mittel | nichts |
| I-11 | Viele Aufnahmen auf einmal auswerten | Serienprüfungen ergeben ohne Handarbeit eine Tabelle. | Neues Fenster: Ordner und Messvorlage wählen; `record.rs` liest, das Ergebnis ist eine CSV-Zeile je Aufnahme. | mittel | nichts |
| I-12 | Messbericht mit mehreren Bildern | Eine Gebäudeprüfung passt in ein einziges Dokument. | `app/report.rs`: Bilder mit Text sammeln, sortieren und gemeinsam schreiben. | mittel | nichts |
| I-13 | Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen dort Schaltvorgänge aus. | Neues Modul neben `stream.rs`, das Werte regelmäßig an eine Adresse im eigenen Netz sendet; ab Werk aus. | mittel | Entscheidung über Übertragungsart und Schutz |
| I-14 | Abgleich mit mehreren Messpunkten | Statt einer festen Korrektur wird die Abweichung über den ganzen Bereich ausgeglichen. | `thermal.rs`: Stützstellen statt nur Offset; Eingabe im Reiter „Emission“, Speicherung in der Begleitdatei. | mittel | Kamera und Vergleichsthermometer |

## Bedienung

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-15 | Bild vergrößern | Messpunkte lassen sich genau auf kleine Bauteile setzen. | `app.rs` image_view: Mausrad vergrößert, mittlere Maustaste verschiebt; alle Umrechnungen laufen bereits über eine Stelle. | mittel | nichts |
| I-16 | Werkzeuge mit den Pfeiltasten verschieben | Pixelgenaue und wiederholbare Lage. | `app/help.rs` und `app/edit.rs`: Pfeiltasten für das angeklickte Werkzeug, dazu Eingabefelder für die Position. | klein | nichts |
| I-17 | Vollbild nur mit Bild und Werten | Gut ablesbar aus der Ferne und beim Vorführen. | `app.rs` ui: Leisten ausblenden, umschaltbar mit einer Taste. | klein | nichts |
| I-18 | Übersicht der Aufnahmen | Die richtige Datei ist am Vorschaubild zu erkennen. | Neues Fenster mit kleinen Bildern aus dem Speicherort; `record.rs` liest jeweils nur das erste Bild. | mittel | nichts |

## Geschwindigkeit und Technik

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-19 | Rohdaten verlustfrei verkleinern | Längere Aufnahmen bei gleichem Platz. | `record.rs`: Bilder als Unterschied zum vorigen Bild packen; neue Formatkennung, alte Dateien bleiben lesbar. | groß | Messung mit echten Aufnahmen |
| I-20 | Messen unabhängig vom Zeichnen | Aufnahmen und Alarme bleiben gleichmäßig, auch wenn das Fenster viel zu zeichnen hat. | Bildeingang, Messung und Schreiben aus `app.rs` in einen eigenen Faden verlegen. | groß | Messung, wie oft heute Bilder ausfallen |
| I-21 | Alten Verlauf ausdünnen statt löschen | Messungen über viele Tage behalten ihre ganze Kurve. | `chart.rs` History::push: bei 400 000 Werten ältere Abschnitte auf kleinsten und größten Wert je Zeitabschnitt verdichten. | mittel | nichts |
| I-22 | Große Serien ohne Speichergrenze öffnen | Serien über 2 GB lassen sich öffnen. | `record.rs` load_raw_series: Bilder erst beim Anzeigen lesen, wie es bei einer einzelnen Aufnahme schon geschieht. | mittel | nichts |
