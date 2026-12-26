# Agent.md – Wärmebild-Studio

Regeln für alle Claude-Instanzen in diesem Repository. Zwei Instanzen (A und B, je ein Claude-Abo) arbeiten parallel.
`CLAUDE.md` bindet diese Datei ein, damit Claude Code sie beim Start liest.

## Zuständigkeit

**Zuständig: Instanz A.** Instanz B ist hier Gast und ändert nur etwas, wenn der Nutzer es ausdrücklich beauftragt.

Welche Instanz du bist, steht in deiner persönlichen `~/.claude/CLAUDE.md`. Steht dort nichts, frage den Nutzer, bevor du etwas änderst.
Die Zuständigkeit ändert nur der Nutzer; dann wird dieser Abschnitt angepasst.

## Ablauf mit Git

`main` auf GitHub ist immer der neueste geprüfte Stand. Jede Instanz arbeitet in einem eigenen Klon, nie beide im selben Ordner.

**Vor der Arbeit**

1. `git status`: Bei unerwarteten Änderungen den Nutzer fragen, nichts verwerfen.
2. `git switch main`, `git fetch --prune`, `git pull --ff-only`.
3. `git branch -r`: Ein Branch `a/…` oder `b/…` ist eine laufende Aufgabe dieser Instanz. Die Aufgabe der anderen nicht anfassen.

**Während der Arbeit**

- Zuständige Instanz: fertige, geprüfte Schritte direkt auf `main`. Unfertiges am Ende der Sitzung auf einen Branch.
- Gast: immer Branch und Pull Request, nie direkt auf `main`. Die zuständige Instanz führt zusammen.
- Branchname: Instanz, Nummer, Stichwort, zum Beispiel `a/I-01-emissionsgrad`. Gleich zu Beginn pushen, das meldet die Aufgabe an.

**Nach jedem fertigen Schritt**

1. Prüfungen (unten) bestehen.
2. `git fetch`; gibt es neue Commits, `git pull --rebase` und erneut prüfen.
3. `git push`. Keine Sitzung endet mit ungepushten Commits. Geht das Pushen nicht, dem Nutzer sagen.

**Nie:** Force-Push auf `main`, Tags verschieben, fremde Branches ändern, einen Konflikt durch Verwerfen der anderen Seite lösen.
Neue Versionen und Tags vergibt nur die zuständige Instanz, und nur auf Auftrag des Nutzers.

## Prüfungen

```bash
cargo build --release --locked
cargo test --release --locked
```

## Aufgaben

- Reihenfolge: `ABLAUFPLAN.md` (S…). Vorschläge: `docs/IDEEN.md` (I-…). Vorhandenes: `FUNKTIONSUMFANG.md`.
- S18, S19 und S21 brauchen den Nutzer am Gerät, S20 eine Entscheidung. Nicht ohne Auftrag beginnen.
- Empfohlen: I-01, I-07, I-15, I-02, I-08. Was gebaut wird, entscheidet der Nutzer.

## Konfliktgefahr

- `src/app.rs` (über 6000 Zeilen): nur eine Instanz zugleich. Neues möglichst als eigenes Modul unter `src/app/`.
- Neue Texte auch in `src/lang/en.rs`; neue Funktionen in `FUNKTIONSUMFANG.md`, `docs/HANDBUCH.md` und `docs/MANUAL.md` nachtragen.
- Ein gepushter Tag `v…` startet den Release-Build und muss zur Version in `Cargo.toml` passen.

## Öffentliches Repository

Alles hier ist weltweit lesbar, auch die Historie.

- Keine Schlüssel, Zugangsdaten, Firmendaten, privaten Daten oder lokalen Pfade; andere, private Projekte nicht erwähnen.
- Vor dem ersten Commit `git config user.email` prüfen: Hierher gehört die Noreply-Adresse von GitHub. Nur für dieses Repository setzen, nicht mit `--global`.
