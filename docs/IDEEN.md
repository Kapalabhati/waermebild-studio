# Wärmebild-Studio – Ideen für später

Stand: Dezember 2026. Diese Sammlung enthält nur Dinge, die es im Programm noch **nicht** gibt und die auch nicht schon im
[Ablaufplan](../ABLAUFPLAN.md) stehen. Was vorhanden ist, zeigt der [Funktionsumfang](../FUNKTIONSUMFANG.md).

**Aufwand:** klein = wenige Stunden · mittel = einige Tage · groß = mehr als eine Woche (grobe Schätzung).
**Nötig:** „nichts“ heißt: kann mit der Demo-Szene oder gespeicherten Aufnahmen entwickelt werden.

## Die fünf Empfehlungen

| Rang | Idee | Warum zuerst |
|---|---|---|
| 1 | **I-11** Viele Aufnahmen auf einmal auswerten | Mit Alarm-Aufzeichnungen und Serien fallen viele Dateien an, die heute einzeln geöffnet werden. |
| 2 | **I-21** Alten Verlauf ausdünnen statt löschen | Messungen über viele Tage behalten ihren Anfang. |
| 3 | **I-22** Große Serien ohne Speichergrenze öffnen | Lange Intervall-Serien lassen sich ohne Aufteilen ansehen. |
| 4 | **I-14** Abgleich mit mehreren Messpunkten | Die Anzeige wird über den ganzen Bereich genauer, nicht nur an einer Stelle. |
| 5 | **I-20** Messen unabhängig vom Zeichnen | Aufnahmen und Alarme hängen nicht mehr davon ab, wie viel das Fenster zeichnet. |

## Neue Funktionen

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-11 | Viele Aufnahmen auf einmal auswerten | Serienprüfungen ergeben ohne Handarbeit eine Tabelle. | Neues Fenster: Ordner und Messvorlage wählen; `record.rs` liest, das Ergebnis ist eine CSV-Zeile je Aufnahme. | mittel | nichts |
| I-13 | Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen dort Schaltvorgänge aus. | Neues Modul neben `stream.rs`, das Werte regelmäßig an eine Adresse im eigenen Netz sendet; ab Werk aus. | mittel | Entscheidung über Übertragungsart und Schutz |
| I-14 | Abgleich mit mehreren Messpunkten | Statt einer festen Korrektur wird die Abweichung über den ganzen Bereich ausgeglichen. | `thermal.rs`: Stützstellen statt nur Offset; Eingabe im Reiter „Emission“, Speicherung in der Begleitdatei. | mittel | Kamera und Vergleichsthermometer |

## Geschwindigkeit und Technik

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-19 | Rohdaten verlustfrei verkleinern | Längere Aufnahmen bei gleichem Platz. | `record.rs`: Bilder als Unterschied zum vorigen Bild packen; neue Formatkennung, alte Dateien bleiben lesbar. | groß | Messung mit echten Aufnahmen |
| I-20 | Messen unabhängig vom Zeichnen | Aufnahmen und Alarme bleiben gleichmäßig, auch wenn das Fenster viel zu zeichnen hat. | Bildeingang, Messung und Schreiben aus `app.rs` in einen eigenen Faden verlegen. | groß | Messung, wie oft heute Bilder ausfallen |
| I-21 | Alten Verlauf ausdünnen statt löschen | Messungen über viele Tage behalten ihre ganze Kurve. | `chart.rs` History::push: bei 400 000 Werten ältere Abschnitte auf kleinsten und größten Wert je Zeitabschnitt verdichten. | mittel | nichts |
| I-22 | Große Serien ohne Speichergrenze öffnen | Serien über 2 GB lassen sich öffnen. | `record.rs` load_raw_series: Bilder erst beim Anzeigen lesen, wie es bei einer einzelnen Aufnahme schon geschieht. | mittel | nichts |
