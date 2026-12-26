# Wärmebild-Studio – Ideen für später

Stand: Dezember 2026. Diese Sammlung enthält nur Dinge, die es im Programm noch **nicht** gibt und die auch nicht schon im
[Ablaufplan](../ABLAUFPLAN.md) stehen. Was vorhanden ist, zeigt der [Funktionsumfang](../FUNKTIONSUMFANG.md).

**Aufwand:** klein = wenige Stunden · mittel = einige Tage · groß = mehr als eine Woche (grobe Schätzung).
**Nötig:** „nichts“ heißt: kann mit der Demo-Szene oder gespeicherten Aufnahmen entwickelt werden.

## Die fünf Empfehlungen

| Rang | Idee | Warum zuerst |
|---|---|---|
| 1 | **I-07** Aufzeichnung bei Alarm mit Vorlauf | Seltene Ereignisse sind mit allen Messwerten festgehalten, auch die Sekunden davor. |
| 2 | **I-15** Bild vergrößern | Kleine Bauteile auf Platinen lassen sich genauer treffen. |
| 3 | **I-12** Messbericht mit mehreren Bildern | Eine Gebäudeprüfung ergibt ein Dokument statt vieler. |
| 4 | **I-18** Übersicht der Aufnahmen | Nach einigen Wochen ist die richtige Datei am Namen kaum zu erkennen, am Vorschaubild sofort. |
| 5 | **I-10** Alarm bei schneller Änderung | Ein Schaden kündigt sich an, bevor die feste Grenze erreicht ist. |

## Neue Funktionen

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-07 | Aufzeichnung bei Alarm mit Vorlauf | Ein seltenes Ereignis ist mit den Sekunden davor als Rohdaten gespeichert. | `app.rs` incoming: die letzten Bilder im Speicher halten (30 s sind etwa 75 MB); `app/alarm.rs` startet und beendet die Aufnahme. | mittel | nichts |
| I-10 | Alarm bei schneller Änderung | Ein Bauteil, das plötzlich heiß wird, fällt auf, bevor die Grenze erreicht ist. | Änderung je Minute in `app/alarm.rs` aus den letzten Messwerten; Grenze am Werkzeug. | mittel | nichts |
| I-11 | Viele Aufnahmen auf einmal auswerten | Serienprüfungen ergeben ohne Handarbeit eine Tabelle. | Neues Fenster: Ordner und Messvorlage wählen; `record.rs` liest, das Ergebnis ist eine CSV-Zeile je Aufnahme. | mittel | nichts |
| I-12 | Messbericht mit mehreren Bildern | Eine Gebäudeprüfung passt in ein einziges Dokument. | `app/report.rs`: Bilder mit Text sammeln, sortieren und gemeinsam schreiben. | mittel | nichts |
| I-13 | Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen dort Schaltvorgänge aus. | Neues Modul neben `stream.rs`, das Werte regelmäßig an eine Adresse im eigenen Netz sendet; ab Werk aus. | mittel | Entscheidung über Übertragungsart und Schutz |
| I-14 | Abgleich mit mehreren Messpunkten | Statt einer festen Korrektur wird die Abweichung über den ganzen Bereich ausgeglichen. | `thermal.rs`: Stützstellen statt nur Offset; Eingabe im Reiter „Emission“, Speicherung in der Begleitdatei. | mittel | Kamera und Vergleichsthermometer |

## Bedienung

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-15 | Bild vergrößern | Messpunkte lassen sich genau auf kleine Bauteile setzen. | `app.rs` image_view: Mausrad vergrößert, mittlere Maustaste verschiebt; alle Umrechnungen laufen bereits über eine Stelle. | mittel | nichts |
| I-18 | Übersicht der Aufnahmen | Die richtige Datei ist am Vorschaubild zu erkennen. | Neues Fenster mit kleinen Bildern aus dem Speicherort; `record.rs` liest jeweils nur das erste Bild. | mittel | nichts |

## Geschwindigkeit und Technik

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-19 | Rohdaten verlustfrei verkleinern | Längere Aufnahmen bei gleichem Platz. | `record.rs`: Bilder als Unterschied zum vorigen Bild packen; neue Formatkennung, alte Dateien bleiben lesbar. | groß | Messung mit echten Aufnahmen |
| I-20 | Messen unabhängig vom Zeichnen | Aufnahmen und Alarme bleiben gleichmäßig, auch wenn das Fenster viel zu zeichnen hat. | Bildeingang, Messung und Schreiben aus `app.rs` in einen eigenen Faden verlegen. | groß | Messung, wie oft heute Bilder ausfallen |
| I-21 | Alten Verlauf ausdünnen statt löschen | Messungen über viele Tage behalten ihre ganze Kurve. | `chart.rs` History::push: bei 400 000 Werten ältere Abschnitte auf kleinsten und größten Wert je Zeitabschnitt verdichten. | mittel | nichts |
| I-22 | Große Serien ohne Speichergrenze öffnen | Serien über 2 GB lassen sich öffnen. | `record.rs` load_raw_series: Bilder erst beim Anzeigen lesen, wie es bei einer einzelnen Aufnahme schon geschieht. | mittel | nichts |
