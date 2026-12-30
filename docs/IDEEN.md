# Wärmebild-Studio – Ideen für später

Stand: Dezember 2026. Diese Sammlung enthält nur Dinge, die es im Programm noch **nicht** gibt und die auch nicht schon im
[Ablaufplan](../ABLAUFPLAN.md) stehen. Was vorhanden ist, zeigt der [Funktionsumfang](../FUNKTIONSUMFANG.md).

**Aufwand:** klein = wenige Stunden · mittel = einige Tage · groß = mehr als eine Woche (grobe Schätzung).
**Nötig:** „nichts“ heißt: kann mit der Demo-Szene oder gespeicherten Aufnahmen entwickelt werden.

## Reihenfolge

| Rang | Idee | Warum |
|---|---|---|
| 1 | **I-13** Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen anderswo etwas aus, ohne dass jemand zusieht. |

## Neue Funktionen

| Nr. | Idee | Nutzen | Umsetzung | Aufwand | Nötig |
|---|---|---|---|---|---|
| I-13 | Messwerte an eine Hausautomation senden | Temperaturen und Alarme lösen dort Schaltvorgänge aus. | Neues Modul neben `stream.rs`, das Werte regelmäßig an eine Adresse im eigenen Netz sendet; ab Werk aus. | mittel | Entscheidung über Übertragungsart und Schutz |
