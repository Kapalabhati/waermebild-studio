# Wärmebild-Studio – Ideen für später

Stand: Dezember 2026. Diese Sammlung enthält nur Dinge, die es im Programm noch **nicht** gibt und die auch nicht schon im
[Ablaufplan](../ABLAUFPLAN.md) stehen. Was vorhanden ist, zeigt der [Funktionsumfang](../FUNKTIONSUMFANG.md).

**Aufwand:** klein = wenige Stunden · mittel = einige Tage · groß = mehr als eine Woche (grobe Schätzung).
**Nötig:** „nichts“ heißt: kann mit der Demo-Szene oder gespeicherten Aufnahmen entwickelt werden.

## Reihenfolge

| Rang | Idee | Warum |
|---|---|---|
| 1 | **I-14** Abgleich mit mehreren Messpunkten | Die Anzeige wird über den ganzen Bereich genauer, nicht nur an einer Stelle. |
| 2 | **I-13** Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen anderswo etwas aus, ohne dass jemand zusieht. |
| 3 | **I-23** Videobilder in einem eigenen Faden zeichnen | Videos bekommen auch auf langsamen Rechnern jedes Bild. |
| 4 | **I-19** Rohdaten verlustfrei verkleinern | Längere Aufnahmen bei gleichem Platz. |

## Neue Funktionen

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-13 | Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen dort Schaltvorgänge aus. | Neues Modul neben `stream.rs`, das Werte regelmäßig an eine Adresse im eigenen Netz sendet; ab Werk aus. | mittel | Entscheidung über Übertragungsart und Schutz |
| I-14 | Abgleich mit mehreren Messpunkten | Statt einer festen Korrektur wird die Abweichung über den ganzen Bereich ausgeglichen. | `thermal.rs`: Stützstellen statt nur Offset; Eingabe im Reiter „Emission“, Speicherung in der Begleitdatei. | mittel | Kamera und Vergleichsthermometer |

## Geschwindigkeit und Technik

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-19 | Rohdaten verlustfrei verkleinern | Längere Aufnahmen bei gleichem Platz. | `record.rs`: Bilder als Unterschied zum vorigen Bild packen; neue Formatkennung, alte Dateien bleiben lesbar. | groß | Messung mit echten Aufnahmen |
| I-23 | Videobilder in einem eigenen Faden zeichnen | Videos bekommen jedes Bild; heute nur das neueste je Fensteraufbau. Ein beschriftetes Bild in dreifacher Größe braucht etwa 15 bis 30 ms. | `app.rs` render_capture von der Oberfläche lösen: Bild, Farben und Beschriftung übergeben, im Faden von `record.rs` zeichnen. | mittel | nichts |
