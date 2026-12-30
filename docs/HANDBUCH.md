# Wärmebild-Studio – Handbuch

Version 0.11.0 · Stand Dezember 2026 · [English version](MANUAL.md)

Wärmebild-Studio zeigt das Live-Bild einer USB-Wärmebildkamera (256 × 192 Pixel), misst Temperaturen an frei gesetzten
Punkten, Linien und Bereichen, zeichnet Bilder, Videos, Rohdaten und Temperaturverläufe auf und wertet gespeicherte
Aufnahmen nachträglich neu aus. Messwerte lassen sich über das Netzwerk und den CAN-Bus ausgeben.

Ohne angeschlossene Kamera startet das Programm mit einer **Demo-Szene**. Alles in diesem Handbuch lässt sich damit gefahrlos
ausprobieren.

> **Was noch nicht am Gerät geprüft ist:** das Wiederverbinden einer abgezogenen Kamera, der Hinweis bei ausbleibenden
> Bildern, der Alarmton am Lautsprecher und die Genauigkeit gegen ein Vergleichsthermometer. Diese Stellen sind im Text
> gekennzeichnet. Das Programm ist kein geeichtes Messgerät.

## Inhalt

1. [Installieren und starten](#1-installieren-und-starten)
2. [Die Oberfläche](#2-die-oberfläche)
3. [Die erste Messung Schritt für Schritt](#3-die-erste-messung-schritt-für-schritt)
4. [Richtig messen](#4-richtig-messen)
5. [Live-Bild einstellen](#5-live-bild-einstellen)
6. [Messwerkzeuge](#6-messwerkzeuge)
7. [Alarme](#7-alarme)
8. [Temperaturverlauf und Protokoll](#8-temperaturverlauf-und-protokoll)
9. [Aufnehmen](#9-aufnehmen)
10. [Auswerten](#10-auswerten)
11. [Netzwerk-Stream und Fernsteuerung](#11-netzwerk-stream-und-fernsteuerung)
12. [CAN-Bus](#12-can-bus)
13. [Typische Aufgaben](#13-typische-aufgaben)
14. [Einstellungen](#14-einstellungen)
15. [Tastenkürzel](#15-tastenkürzel)
16. [Hilfe bei Problemen](#16-hilfe-bei-problemen)
17. [Häufige Fragen](#17-häufige-fragen)
18. [Dateien und Formate](#18-dateien-und-formate)
19. [Begriffe](#19-begriffe)

---

## 1. Installieren und starten

### 1.1 Programm

`waermebild-studio.exe` herunterladen (GitHub → Releases) und doppelklicken. Eine Installation ist nicht nötig. Es läuft
unter Windows 10 und 11.

### 1.2 Kamera anschließen

1. Kamera per USB anstecken. Das Programm sucht beim Start selbst und verbindet die erste Wärmebildkamera.
2. Bleibt die Demo-Szene stehen, oben **Suchen** drücken.
3. Bei mehreren Kameras die richtige unter **Quelle** wählen und **Verbinden** drücken. Wärmebildkameras tragen dort ein
   Thermometer-Symbol.
4. In der Statuszeile unten links steht jetzt **LIVE**.

![Live-Bild einer Kamera](images/live-kamera.png)

*Echtes Kamerabild, aufgenommen mit einer früheren Version; einzelne Knöpfe und der Reiter „CAN“ fehlen dort noch,
leere Kästchen zum Ankreuzen sind unsichtbar.*

Geeignet sind Kameras, die ein Bild aus Wärmebild- und Temperaturhälfte liefern (256 × 384). Das Programm findet sie über
den Windows-Kameratreiber (UVC) oder direkt per USB (libusbK/WinUSB).

### 1.3 Wenn die Kamera abgezogen wird

Oben erscheint ein roter Streifen, und das Programm sucht dieselbe Kamera alle paar Sekunden. Laufende Aufnahmen bleiben
offen und gehen danach weiter, der Verlauf zeigt eine Lücke. **Nicht weiter suchen** oder **Trennen** beendet die Suche.
Kommt 5 Sekunden lang kein Bild, steht das in der Statuszeile. *Mit echter Kamera noch nicht geprüft.*

---

## 2. Die Oberfläche

![Hauptfenster mit Werkzeugleiste, Bild, Farbskala, Messwerten und Verlauf](images/hauptfenster.png)

| Bereich | Inhalt |
|---|---|
| **Oben** | Quelle, **Trennen/Verbinden**, **Suchen**, **Öffnen**, 🗂 Übersicht der Aufnahmen · **Foto**, **Video**, **Intervall**, **Rohdaten**, **Protokoll**, **Stream** · **Auswertung** |
| **Links** | Werkzeuge: Auswählen, Punkt, Bereich, Linie · Marken für heißesten Punkt, kältesten Punkt und Bildmitte · Standbild · Drehen · Spiegeln · Vollbild · alle Werkzeuge löschen · Hilfe |
| **Mitte** | Wärmebild und Farbskala; bei geöffneten Aufnahmen darunter die Wiedergabe |
| **Rechts** | Reiter **Messwerte**, **Bild**, **Emission**, **Aufnahme** und **CAN** |
| **Unten** | Temperaturverlauf, darunter die Statuszeile mit Quelle, Bildern je Sekunde, Emissionsgrad und Speicherort |

In der Statuszeile steht, woher das Bild kommt: **LIVE** (Kamera), **DEMO** (berechnet, keine Messung), **WIEDERGABE**
(Datei) oder **AUS**.

Wer die Maus auf einem Knopf ruhen lässt, bekommt eine kurze Erklärung. **F1** öffnet Hilfe und Tastenkürzel. Sprache sowie
helles oder dunkles Design stehen im Reiter **Bild**, siehe [14.1](#141-sprache-und-design).

**Vollbild** (*neu in Version 0.9.0*): **🖥** links oder **F11** zeigt nur das Bild und daneben groß Maximum, Minimum,
Bildmitte und die Hauptwerte der Messwerkzeuge, gut lesbar aus der Ferne. Werte im Alarm sind rot. Welche der ersten drei
erscheinen, bestimmen die Marken ▲ ▼ ⊕. Messung, Alarme und Aufnahmen laufen weiter, Meldungen erscheinen oben. Der Knopf
**Vollbild beenden** rechts oben, **Esc** oder **F11** führen zurück.

**Bild vergrößern** (*neu in Version 0.9.0*): Das **Mausrad** über dem Bild oder die Tasten **+** und **−** vergrößern bis 16-fach; mit
dem Mausrad bleibt die Stelle unter dem Zeiger stehen. Zum Verschieben mit der **mittleren Maustaste** ziehen, beim Auswählen
(☝) auch mit der linken neben den Werkzeugen. Der Knopf **🔍 … ✕** rechts oben im Bild oder die Taste **0** zeigt wieder alles.
Messpunkte, Griffe und Marken treffen auch vergrößert genau, ebenso bei gedrehtem oder gespiegeltem Bild. Das Vergrößern ändert
nur die Ansicht: Maximum, Minimum und Mittelwert gelten weiter für das ganze Bild, und Fotos, Videos, Bericht und Stream zeigen
es ganz. Die Kamera sieht dadurch nicht schärfer, siehe [4.4](#44-abstand-und-größe-des-objekts).

![Dreifach vergrößertes Bild mit dem Knopf zum Zurücksetzen](images/vergroessern.jpg)

### 2.1 Kleine Fenster

*Ab Version 0.8.0 enthalten.* Das Fenster lässt sich bis auf 980 × 600 Punkte verkleinern und passt damit auf einen
Bildschirm mit 1024 × 768. Reicht der Platz nicht, ordnet sich die Oberfläche um:

- Die Aufnahmeknöpfe von **Foto** bis **Auswertung** rutschen in eine zweite Zeile.
- Die Werkzeugleiste links wird zweispaltig und lässt sich notfalls scrollen.
- Die Namen der Kurven stehen in eigenen Zeilen über dem Verlauf, höchstens zwei sind sichtbar, weitere erreicht man durch
  Scrollen.
- Der Speicherort in der Statuszeile wird vorn gekürzt. Den vollen Pfad zeigt die Maus.

---

## 3. Die erste Messung Schritt für Schritt

Beispiel: Wie warm wird ein Heizkörper? Mit der Demo-Szene geht es genauso.

1. **Kamera aufwärmen lassen**, einige Minuten nach dem Anstecken. Danach ändern sich die Werte weniger.
2. **Oberfläche einstellen:** Reiter **Emission**, bei **Material** „Lack, hell“ wählen (ε 0,90).
3. **Umgebung einstellen:** **Reflektierte Temperatur** und **Lufttemperatur** auf die Raumtemperatur, **Entfernung** auf
   den Abstand zur Kamera.
4. **Alte Werkzeuge entfernen:** links 🗑. Mit **Strg+Z** kommen sie zurück.
5. **Bereich setzen:** links ⬜ wählen und im Bild ein Rechteck über den Heizkörper ziehen.
6. **Punkt setzen:** links **+** wählen und auf den Zulauf klicken.
7. **Ablesen:** Reiter **Messwerte**. Beim Bereich stehen Max, Mittel und Min, beim Punkt die Temperatur.
8. **Grenze setzen:** am Bereich **Alarm >** ankreuzen und zum Beispiel 65 °C eintragen.
9. **Verlauf ansehen:** Unten laufen die Kurven beider Werkzeuge mit. **2 min** oder **10 min** wählt den Ausschnitt.
10. **Rohdaten aufzeichnen:** oben **Rohdaten** drücken, einige Minuten warten, noch einmal drücken.
11. **Foto speichern:** oben **Foto**.
12. **Später auswerten:** **Öffnen** und die `.tcraw`-Datei wählen. Emissionsgrad und Werkzeuge lassen sich dort noch ändern.
13. **Bericht:** Reiter **Aufnahme → Messbericht …**, Titel und Ort eintragen, **Speichern und öffnen**. Im Browser drucken
    oder als PDF sichern.

---

## 4. Richtig messen

Eine Wärmebildkamera misst keine Temperatur, sondern **Wärmestrahlung**. Das Programm rechnet daraus die Temperatur und
braucht dazu Angaben über Oberfläche und Umgebung. Falsche Angaben ergeben falsche Zahlen, auch wenn das Bild gut aussieht.

### 4.1 Emissionsgrad ε

Der Emissionsgrad sagt, wie gut eine Oberfläche Wärme abstrahlt: 1,00 wäre ideal, blankes Metall liegt nahe 0.

![Reiter Emission](images/reiter-emission.jpg)

**Einstellen:** Reiter **Emission**, Regler ziehen oder unter **Material** wählen. Vorgabe ist 0,95.

| Oberfläche | ε | Eignung |
|---|---|---|
| Haut, Wasser, matter schwarzer Lack | 0,96–0,98 | sehr gut |
| Isolierband, Kreidespray, Gummi | 0,95 | sehr gut |
| Holz, Putz, Papier, Beton, Ziegel, Kunststoff, Glas, Fliese | 0,90–0,93 | gut |
| Stahl oxidiert, Aluminium eloxiert | 0,77–0,79 | brauchbar, Spiegelungen beachten |
| Kupfer oxidiert, Gusseisen oxidiert | 0,64–0,65 | unsicher |
| Aluminium oxidiert, Edelstahl, Aluminium poliert | 0,30 / 0,16 / 0,05 | ohne Hilfsmittel nicht brauchbar |

Die Liste nennt Richtwerte. Alter, Rauheit und Schmutz verändern sie.

**Was ein falscher Wert ausmacht** (mit der Formel des Programms gerechnet: Objekt 60 °C, Umgebung 22 °C, Abstand 1 m, aber
ε steht auf 0,95):

| Wahrer Emissionsgrad | Angezeigt statt 60 °C |
|---|---|
| 0,90 | 58,3 °C |
| 0,80 | 54,8 °C |
| 0,65 | 49,4 °C |
| 0,30 | 35,6 °C |
| 0,05 | 24,4 °C |

Faustregel: Je weiter das Objekt von der Umgebungstemperatur entfernt ist, desto wichtiger ist der richtige Wert.

### 4.2 Spiegelnde Flächen

Blanke Metalle, Glas und Glanzlack wirken wie Spiegel. Im Bild sieht man dann zum Teil den Menschen vor der Kamera, eine Lampe
oder den kalten Himmel.

**Erkennen:** Kamera ein Stück zur Seite bewegen oder die Hand vor die Fläche halten. Wandert oder ändert sich der warme
Fleck, ist er eine Spiegelung.

**Abhilfe, in dieser Reihenfolge:**

1. **Messfleck herstellen:** mattes Isolierband oder Kreidespray (ε 0,95) auftragen, einige Minuten warten, bis der Fleck
   die Temperatur der Fläche hat, und genau dort messen.
2. **Schräg messen:** nicht genau senkrecht, damit man sich nicht selbst sieht, aber auch nicht flacher als etwa 45°.
3. **Wärmequellen entfernen:** Lampen, Heizgeräte und direkte Sonne abschirmen.
4. **Reflektierte Temperatur einstellen,** siehe unten. Bei ε unter 0,3 hilft auch das kaum.

> **Sicherheit:** Klebeband oder Spray nie an spannungsführende, bewegte oder sehr heiße Teile bringen. Erst abschalten und
> die Temperaturgrenze des Bands beachten.

Hinter **Glas** kann die Kamera nicht messen: Sie sieht die Scheibe, nicht was dahinter ist.

### 4.3 Reflektierte Temperatur

Das ist die Temperatur dessen, was sich in der Fläche spiegelt. Im Raum passt meist die Raumtemperatur.

**Messen:** Aluminiumfolie zerknüllen, wieder glatt ziehen und neben das Objekt legen, blanke Seite zur Kamera. ε vorübergehend
auf 1,00 stellen, Mittelwert eines Bereichs auf der Folie ablesen, als **Reflektierte Temperatur** eintragen, danach ε
zurückstellen.

**Wie wichtig das ist:** Ein Objekt hat 60 °C, in ihm spiegelt sich eine Umgebung mit 40 °C, eingestellt sind aber 22 °C.
Bei ε 0,95 zeigt das Programm 60,7 °C, bei ε 0,30 schon 88 °C.

**„–“ statt einer Temperatur** (*nach Version 0.11.0 dazugekommen*): Ist die reflektierte Temperatur zu hoch oder der
Emissionsgrad zu klein eingestellt, kommt an manchen Stellen weniger Strahlung an, als die Spiegelung allein ergäbe. Dann passt
keine Temperatur, und das Programm zeigt „–“ statt wie früher zum Beispiel −272 °C. Dasselbe gilt für Ergebnisse unter
−150 °C. Solche Stellen lösen keinen Alarm aus, zählen bei Max, Mittel und Min nicht mit und bleiben im Protokoll und in
der Temperatur-Tabelle leer. Im Bild haben sie die unterste Farbe. Der Reiter **Emission** nennt ihren Anteil am Bild.

### 4.4 Abstand und Größe des Objekts

**Das Objekt muss groß genug im Bild sein.** Ein Messpunkt mittelt 3 × 3 Pixel. Ist das Bauteil kleiner, mischt sich der
Hintergrund hinein, und ein heißes Teil erscheint zu kalt. Besser sind 10 × 10 Pixel oder mehr.

So groß ist ein Pixel auf dem Objekt:

> Pixelgröße = 2 × Abstand × tan(halber Bildwinkel) ÷ 256

Beispiel mit 56° Bildwinkel (den echten Wert nennt das Datenblatt der Kamera):

| Abstand | Ein Pixel | 3 × 3 Pixel | 10 × 10 Pixel |
|---|---|---|---|
| 0,2 m | 0,8 mm | 2,5 mm | 8 mm |
| 0,5 m | 2 mm | 6 mm | 21 mm |
| 1 m | 4 mm | 12 mm | 42 mm |
| 3 m | 12 mm | 37 mm | 125 mm |

Also so nah heran, wie es sicher und scharf geht. Bei kleinen Bauteilen einen **Bereich** darüberlegen und **Max** ablesen,
statt einen Punkt genau treffen zu müssen.

**Der Luftweg** macht wenig aus: Bei 50 % Luftfeuchte rechnet das Programm mit 99,5 % Durchlässigkeit auf 1 m und 95 % auf
10 m. Ab einigen Metern lohnt es sich, **Entfernung**, **Lufttemperatur** und **Luftfeuchte** einzutragen. Es ist eine
Näherung für 8–14 µm; Nebel, Rauch und Dampf erfasst sie nicht.

### 4.5 Korrektur (Offset)

Ein fester Zuschlag von −20 bis +20 K auf alle Werte. Nur benutzen, wenn eine Vergleichsmessung bei passendem Emissionsgrad
eine gleichbleibende Abweichung zeigt. Ändert sie sich mit der Temperatur, hilft der
[Abgleich mit mehreren Messpunkten](#49-abgleich-mit-mehreren-messpunkten). Ein falscher Emissionsgrad lässt sich damit nicht heilen, denn sein Fehler ändert sich
mit der Temperatur.

### 4.6 Emissionsgrad selbst bestimmen

**Mit einem Kontaktthermometer** (*neu in Version 0.9.0*):

1. Das Objekt gleichmäßig erwärmen oder abkühlen, mindestens 20 K über oder unter die reflektierte Temperatur, und diese im
   Reiter **Emission** einstellen.
2. Die Temperatur an einer Stelle messen und genau dort einen Punkt oder Bereich setzen und anklicken. Ohne angeklicktes
   Werkzeug gilt die Bildmitte.
3. Reiter **Emission**, Abschnitt **ε aus bekannter Temperatur**: den gemessenen Wert bei **Wahre Temperatur** eintragen. Der
   passende Emissionsgrad steht sofort daneben.
4. **Für das ganze Bild** oder **Nur für …** übernimmt ihn, auf zwei Stellen gerundet.

Darunter steht, wie stark 1 K Messfehler das Ergebnis ändert. Ist der Unterschied zur Umgebung zu klein, erscheint eine
Warnung. Unter 4 K rechnet das Programm nicht mehr, denn dann passt jeder Emissionsgrad. Auch „Nicht möglich“ wird begründet:
Entweder strahlt die Stelle stärker, als es bei der eingetragenen Temperatur geht, oder die Kamera sieht fast nur Spiegelung.
*Mit echter Kamera noch nicht geprüft.*

**Mit Klebeband:**

1. Auf das Objekt ein Stück Isolierband kleben und alles gleichmäßig erwärmen, mindestens 20 °C über Raumtemperatur.
2. Reflektierte Temperatur einstellen.
3. Einen Punkt auf das Band setzen, dort **eigenes ε** mit 0,95 einschalten. Das ist die wahre Temperatur.
4. Einen zweiten Punkt direkt daneben auf die Fläche setzen, ebenfalls **eigenes ε** einschalten.
5. Den Wert des zweiten Punkts ändern, bis beide dieselbe Temperatur zeigen.
6. Diesen Wert oben im Reiter **Emission** einstellen, Namen eintragen und **ε … merken** drücken. Er steht ab jetzt in der
   Materialliste.

### 4.7 Verschiedene Materialien im selben Bild

Am Messwerkzeug **eigenes ε** ankreuzen und den Wert einstellen. Er gilt nur für dieses Werkzeug. Farben, heißester und
kältester Punkt richten sich weiter nach dem Wert des ganzen Bildes.

### 4.8 Kurze Prüfliste

- [ ] Kamera einige Minuten in Betrieb
- [ ] Emissionsgrad passt zur Oberfläche
- [ ] keine Spiegelung (Kamera bewegt, Fleck bleibt am Objekt)
- [ ] reflektierte Temperatur eingestellt
- [ ] Objekt mindestens 3 × 3 Pixel groß, besser 10 × 10
- [ ] Bild scharf
- [ ] Rohdaten mitgespeichert, damit sich alles später berichtigen lässt

**Unterschiede sind verlässlicher als einzelne Werte.** Zwei gleiche Bauteile mit gleicher Oberfläche lassen sich gut
vergleichen, auch wenn der Emissionsgrad nicht genau stimmt.

### 4.9 Abgleich mit mehreren Messpunkten

*Ab Version 0.11.0.* Weicht die Anzeige bei verschiedenen Temperaturen verschieden stark ab, gleicht das eine
Liste von Paaren aus: angezeigte und wahre Temperatur. Ohne Punkte bleibt alles, wie es war.

![Abgleich mit drei Punkten im Reiter Emission](images/abgleich.jpg)

1. Zuerst Emissionsgrad, reflektierte Temperatur und Luft richtig einstellen. Ein falscher Emissionsgrad gehört nicht in den
   Abgleich, denn dessen Punkte gelten für alle Oberflächen.
2. Eine matte Fläche auf eine Temperatur bringen, warten, bis sie sich nicht mehr ändert, und mit dem Kontaktthermometer messen.
3. **Emission → Abgleich mit Messpunkten:** Der Knopf **⌖ … einsetzen** trägt den Wert des angeklickten Messwerkzeugs, sonst
   der Bildmitte, unter **Angezeigt** ein. Daneben die Temperatur des Thermometers als **Wahr** eintragen, **Punkt hinzufügen**.
4. Bei anderen Temperaturen wiederholen, am besten am unteren und oberen Ende des Bereichs, den man braucht. Möglich sind 12 Punkte.

**So wird gerechnet:** Rohwert → Emissionsgrad und Luft → Offset → Abgleich. Ein vorhandener Offset wirkt also wie bisher, und
**Angezeigt** meint den Wert mit Offset, aber ohne Abgleich.

| Wo | Was gilt |
|---|---|
| auf einem Punkt | genau die wahre Temperatur |
| zwischen zwei Punkten | die Abweichung ändert sich gleichmäßig vom einen zum anderen |
| unter dem niedrigsten, über dem höchsten Punkt | die Abweichung dieses Punkts, unverändert. Weit außerhalb ist das nur eine Annahme |
| nur ein Punkt | überall dieselbe Abweichung, wie ein Offset |

**Abgewiesen** werden Punkte, die sich widersprechen: angezeigte Werte mit weniger als 1 K Abstand, eine wahre Temperatur, die
gleich bleibt oder sinkt, obwohl mehr angezeigt wird, und Paare, zwischen denen die wahre Temperatur mehr als fünfmal so schnell
oder so langsam steigen würde wie die angezeigte. Zum Ändern den alten Punkt mit 🗑 löschen; Strg+Z holt ihn zurück.

Der Abgleich gilt für alles: Bild, Messwerkzeuge (auch mit eigenem ε), Alarme, Verlauf, Protokoll, Fotos, Videos, Bericht,
Webseite und CAN. Rohdaten enthalten weiter die unveränderten Werte der Kamera.

**Aufnahmen behalten ihren Abgleich.** Er steht in der Begleitdatei und gilt beim Öffnen sofort, ohne Rückfrage; ältere Aufnahmen
werden ohne Abgleich gezeigt. Punkte, die man dabei ändert, gelten nur für die offene Aufnahme, außer man drückt **Auch für das
Live-Bild verwenden**. Mit dem Live-Bild kommt der Abgleich der Kamera zurück. Fehlt die Begleitdatei, gilt der jetzige. Eine
Serie verwendet den Abgleich ihrer ersten Datei. Messvorlagen enthalten keinen, und **Zurücksetzen (ε 0,95 · 22 °C · 1 m)** lässt
ihn stehen. Programmversionen bis 0.10.1 kennen ihn nicht und zeigen die Werte ohne ihn.

*Nur mit der Demo-Szene geprüft, noch nicht mit einer echten Kamera und einem Vergleichsthermometer. Der Abgleich gehört zu einer
Kamera: Wer sie wechselt, muss ihn löschen oder neu aufnehmen.*

---

## 5. Live-Bild einstellen

![Reiter Bild](images/reiter-bild.jpg)

Alles im Reiter **Bild**. Nichts davon ändert gespeicherte Rohdaten. Ganz unten folgt der Abschnitt **Oberfläche** mit
[Sprache und Design](#141-sprache-und-design).

| Einstellung | Vorgabe | Bedeutung |
|---|---|---|
| **Farbpalette** | Eisen | 8 Paletten. *Weiß = heiß* zeigt Formen gut, *Regenbogen* und *Hoher Kontrast* heben kleine Unterschiede hervor |
| **Temperaturbereich der Farben** | Automatisch | *Fest* mit **von/bis**, wenn mehrere Bilder vergleichbar sein sollen |
| **Aktuellen Bereich übernehmen** | – | macht aus dem jetzigen Bereich einen festen |
| **Farben nach Häufigkeit verteilen** | aus | viele Farben für häufige Temperaturen, siehe unten |
| **Isotherme** | aus | färbt alles über, unter oder zwischen zwei Temperaturen in einer Farbe, oder alles bis zum **Taupunkt** |
| **Bild weich zeichnen** | an | glättet nur die Anzeige |
| **Rauschfilter** | Leicht | mittelt über die Zeit; bei schnellen Vorgängen *Aus* |
| **Drehung**, **Spiegeln** | 0°, aus | auch links über ⟳ und ⇋; die Messwerkzeuge drehen sich mit, siehe [6.1](#61-ändern-und-löschen) |
| **Einheit** | °C | °C, °F oder K |
| **Max-Marke, Min-Marke, Mitte** | an | auch links über ▲ ▼ ⊕ |

Alle Temperaturen werden in der gewählten Einheit angezeigt und eingegeben, auch Alarmgrenzen und Emissionswerte.
Unterschiede stehen in K, bei °F in °F.

![Links automatischer Farbbereich, rechts mit den Griffen auf 18 bis 32 °C verengt](images/farbskala.jpg)

**Farbbereich an der Farbskala ziehen** (*neu in Version 0.9.0*): Der obere Griff der Skala neben dem Bild setzt die obere
Grenze, der untere die untere. Ziehen dazwischen verschiebt beide. Der Bereich ist danach **Fest**; ein Doppelklick auf die
Skala stellt wieder auf **Automatisch**. Kleinste Spanne ist 1 K. Messwerte ändern sich dadurch nicht.

**Farben nach Häufigkeit verteilen** (*neu in Version 0.9.0*) hilft, wenn etwas sehr Heißes oder Kaltes im Bild den ganzen
Farbbereich beansprucht und der Rest einfarbig wirkt: Häufige Temperaturen bekommen viele Farben, seltene wenige. Messwerte
ändern sich nicht. Gleiche Farbabstände bedeuten dann aber keine gleichen Temperaturabstände mehr; abzulesen ist die Farbe an
der Farbskala. Die Zuordnung richtet sich nach jedem Bild neu, für Vergleiche nach Farbe daher ausschalten. Fotos, Videos,
Bericht und Stream zeigen dieselben Farben.

![Isotherme Taupunkt: Fenster und Dose sind kalt genug, dass sich Wasser niederschlägt](images/taupunkt.jpg)

**Taupunkt** (*neu in Version 0.9.0*): An Flächen, die so kalt sind wie der Taupunkt der Luft oder kälter, schlägt sich
Wasser nieder. Bei der Isotherme **Taupunkt** wählen; dann leuchten diese Stellen auf. Das Feld daneben bezieht auch Stellen
ein, die bis zu 10 K darüber liegen. Gerechnet wird mit **Lufttemperatur** und **Luftfeuchte** aus dem Reiter **Emission**
(Magnus-Formel, −45 bis 60 °C); dort steht auch der Taupunkt. Beispiel: 20 °C und 50 % ergeben 9,3 °C. Beide Werte müssen im
selben Raum gemessen sein. Schimmel kann schon einige Grad über dem Taupunkt wachsen.

**Standbild** (⏸ links oder Leertaste) hält nur die Anzeige an, um in Ruhe zu messen. Alarme, Verlauf, Protokoll, alle
Aufnahmen und die CAN-Ausgabe arbeiten mit dem Live-Bild weiter. **Foto**, Messbericht und Netzwerk-Stream zeigen das
angehaltene Bild.

---

## 6. Messwerkzeuge

![Messbereiche als Rechteck, Kreis und Polygon](images/messbereiche.png)

| Werkzeug | Setzen | Anzeige |
|---|---|---|
| **Punkt** | **+**, ins Bild klicken | Mittel aus 3 × 3 Pixeln |
| **Linie** | ╱, im Bild ziehen | Max, Mittel, Min entlang der Linie; Profil im Fenster **Auswertung** |
| **Rechteck** | ⬜, im Bild ziehen | Max, Mittel, Min |
| **Kreis** | ⬜ auf Kreis stellen, vom Mittelpunkt aus ziehen | Max, Mittel, Min |
| **Polygon** | ⬜ auf Polygon stellen, Ecken nacheinander anklicken | Max, Mittel, Min |
| **Differenz ΔT** | unter der Werkzeugliste zwei Werkzeuge wählen, **Hinzufügen** | erster Wert minus zweiter Wert |

- **Bereichsform wählen:** ⬜ lange drücken oder mit rechts anklicken.
- **Polygon abschließen:** erste Ecke anklicken, Doppelklick, Eingabetaste oder Rechtsklick. **Esc** bricht ab, die
  Rücktaste nimmt die letzte Ecke zurück. Möglich sind 3 bis 24 Ecken.
- Zusammen sind **16 Werkzeuge** möglich.

### 6.1 Ändern und löschen

1. ☝ **Auswählen** drücken und das Werkzeug anklicken.
2. Ziehen verschiebt es, die weißen Griffe ändern die Größe.
3. **Rechtsklick**, **Entf** oder 🗑 in der Liste löscht es.
4. **Strg+Z** macht rückgängig, **Strg+Y** stellt wieder her. Das gilt für Werkzeuge und Emissionswerte.

**Drehen und Spiegeln** (*nach Version 0.11.0 dazugekommen*): Wird das Live-Bild gedreht oder gespiegelt, bleiben alle Werkzeuge
auf ihrem Objekt; ein Punkt auf der Tasse bleibt auf der Tasse. Ein Standbild endet dabei. Geöffnete Aufnahmen erscheinen
immer so, wie sie gespeichert wurden, dort ändert sich nichts.

*Neu in Version 0.9.0:*

- **Pixelgenau verschieben:** Die **Pfeiltasten** bewegen das angeklickte Werkzeug um 1 Pixel, mit **Umschalt** um 10. Am
  Bildrand ist Schluss, die Größe bleibt.
- **Position eintragen:** In der Karte des angeklickten Werkzeugs stehen x und y als Zahlen, gezählt ab 0 von links oben. Beim
  Kreis kommt der Radius dazu, bei Rechteck und Linie der zweite Punkt.
- **Kopieren:** **Strg+C** und **Strg+V** oder **📋** in der Karte. Die Kopie liegt etwas versetzt daneben und übernimmt Form,
  Grenzen, Wartezeit, eigenen Emissionsgrad und Anzeige, bekommt aber eine eigene Farbe und einen freien Namen. Das geht auch
  von einem Programmfenster ins andere. Eine Differenz lässt sich nicht kopieren.

### 6.2 Angaben am Werkzeug

Im Reiter **Messwerte** hat jedes Werkzeug eine Karte:

| Angabe | Bedeutung |
|---|---|
| Name | frei änderbar, erscheint in Bild, Verlauf und Tabellen. Vorgegeben sind P, B, L, K, PG oder D mit einer Nummer, auf Englisch P, A, L, C, PG oder D |
| **Anzeige/Verlauf:** Max, Mittel, Min | was bei Linien und Bereichen gezeigt wird; mehrere möglich |
| **im Verlauf** | Kurve ein- oder ausblenden |
| **eigenes ε** | eigener Emissionsgrad, siehe [4.7](#47-verschiedene-materialien-im-selben-bild) |
| **Alarm >**, **Alarm <** | obere und untere Grenze, siehe [Alarme](#7-alarme) |
| **Alarm, wenn der Wert** steigt, fällt | Grenze für die Geschwindigkeit, siehe [7.3](#73-alarm-bei-schneller-änderung) |

Für **Differenz ΔT** zählt der Hauptwert. Bei Linien und Bereichen ist das der erste gewählte aus Max, Mittel, Min.

### 6.3 Messvorlagen

Eine Vorlage merkt sich alle Werkzeuge, Grenzen und Emissionswerte.

- **Speichern:** Reiter **Messwerte → Messvorlagen**, Namen eintragen, **Speichern**.
- **Laden:** **Laden** neben dem Namen. Das ersetzt die jetzigen Werkzeuge; **Strg+Z** holt sie zurück.
- **Löschen:** 🗑 und noch einmal **Wirklich löschen?**

---

## 7. Alarme

![Alarm mit rotem Werkzeug und Isotherme](images/alarm.jpg)

### 7.1 Grenze einstellen

1. Am Werkzeug **Alarm >** (zu warm) oder **Alarm <** (zu kalt) ankreuzen und die Temperatur eintragen.
2. Bei Linien und Bereichen daneben wählen, was **zählt**: Max, Mittel oder Min. Vorgabe ist Max.
   - Keine Stelle darf zu **heiß** werden: „Alarm >“ mit **Max**.
   - Keine Stelle darf zu **kalt** werden: „Alarm <“ mit **Min**.
3. Bei einem Alarm wird die Karte rot, oben im Bild steht **ALARM**.

**Wartezeit** (*neu in Version 0.9.0*): Unter den Grenzen steht **Alarm erst nach**, für jede eingeschaltete Grenze getrennt
von 0 bis 3600 s. Der Alarm kommt erst, wenn die Grenze so lange ohne Unterbrechung überschritten ist. Kurze Ausreißer, etwa
eine Hand im Bild, lösen dann nichts aus. Vorgabe ist 0 s: Alarm sofort. Beginn, Dauer und Spitzenwert im Alarmprotokoll
zählen ab der ersten Überschreitung, also einschließlich der Wartezeit. Kommt länger als 5 s kein Bild, beginnt sie von vorn.

### 7.2 Was geschehen soll

Unter **Messwerte → Alarme**:

| Wahl | Vorgabe | Wirkung |
|---|---|---|
| **Ton** | an | wiederholt sich alle drei Sekunden, bis der Wert wieder passt oder **Ton aus** gedrückt wird. Ein neuer Alarm ist wieder zu hören. **Ton testen** spielt ihn zur Probe. *Am Lautsprecher noch nicht geprüft* |
| **Foto** | aus | `alarm_….png` im Speicherort, höchstens alle zehn Sekunden eines |
| **Protokoll (CSV)** | aus | `alarme_….csv` mit einer Zeile je Alarm: Beginn, Ende, Dauer, Werkzeug, Grenze, Spitzenwert, Quelle und Foto |
| **Rohdaten mit Vorlauf** | aus | *neu in Version 0.9.0*: eigene Aufnahme je Alarm, siehe [7.4](#74-rohdaten-mit-vorlauf) |

- Ein Alarm endet, wenn der Wert eine Sekunde lang wieder innerhalb der Grenzen liegt.
- Ein laufender Alarm steht sofort im Protokoll. Die Spalte „Grenze“ nennt den Wert, wenn nicht das Maximum zählt, zum Beispiel
  „Mittel über“. Nach 2000 Alarmen beginnt eine neue Datei; ein dann noch laufender Alarm steht in beiden.
- Zählen für die beiden Grenzen verschiedene Werte, können beide Alarme gleichzeitig laufen.
- In geöffneten Aufnahmen werden Alarme nur angezeigt, mit Uhrzeit und Dauer der Aufnahme.

### 7.3 Alarm bei schneller Änderung

*Neu in Version 0.9.0.* Ein Bauteil, das plötzlich heiß wird, fällt so auf, bevor eine feste Grenze erreicht ist.

1. Das Werkzeug anklicken. In seiner Karte steht **Alarm, wenn der Wert**: **steigt**, **fällt** oder beides ankreuzen.
2. Die Grenze in K je Minute eintragen, 2 bis 1000. Vorgabe ist 10.
3. Daneben steht die gemessene Geschwindigkeit. Sie hilft, die Grenze passend zu wählen.

Gemessen wird der Hauptwert des Werkzeugs über 10 Sekunden, bei Grenzen unter 9 K/min länger (bei 3 K/min 30 s, bei 2 K/min
45 s). So lange dauert es auch nach dem Einschalten. Rauschen und Ausreißer, die kürzer als etwa ein Sechstel dieser Zeit sind,
zählen nicht. Der Alarm endet, wenn die Geschwindigkeit unter 80 % der Grenze fällt.

**Verschlusskorrektur:** Viele Kameras gleichen sich regelmäßig mit einem Verschluss ab (es klickt), und alle Werte springen
etwas. Das Programm erkennt, wenn sich das ganze Bild auf einmal ändert, und beginnt die Messung neu; ein laufender Alarm bleibt
dabei bestehen. Gleiches gilt, wenn die Kamera geschwenkt oder das Werkzeug verschoben wird. Korrigiert die Kamera öfter, als die
Messung dauert, kommt keine zustande: Bleibt **wird gemessen …** stehen, die Grenze höher wählen. *Mit simuliertem Rauschen und
simulierten Korrekturen geprüft, mit echter Kamera noch nicht.*

Nötig ist mindestens ein Bild je Sekunde, bei Intervall-Serien und langsamen Zeitraffern gibt es diesen Alarm daher nicht. Im
Alarmprotokoll steht in der Spalte „Grenze“ Anstieg oder Abfall und als Einheit K/min.

### 7.4 Rohdaten mit Vorlauf

*Neu in Version 0.9.0.* **Messwerte → Alarme → Rohdaten mit Vorlauf** speichert jeden Alarm als eigene Aufnahme
`alarm_….tcraw`, die schon vor dem Alarm beginnt.

![Alarm mit laufender Aufzeichnung und den Einstellungen dazu](images/alarm-vorlauf.jpg)

| Einstellung | Vorgabe | Bedeutung |
|---|---|---|
| **Vorlauf** | 30 s | 0 bis 60 s vor dem Alarm |
| **Nachlauf** | 10 s | 1 bis 600 s nach dem Ende des letzten Alarms |
| **höchstens** | 10 min | Länge nach Beginn des Alarms, 1 bis 240 min. Danach endet die Datei; erst ein neuer Alarm beginnt die nächste |

- **Arbeitsspeicher:** Der Vorlauf wird ständig bereitgehalten. Darunter steht, wie viel er belegt und wie viel es höchstens
  werden, bei 30 s etwa 70 MB. Mehr als etwa 150 MB nimmt das Programm nie; bei sehr großen oder schnellen Bildern wird der
  Vorlauf dann kürzer.
- **Mehrere Alarme** während der Aufnahme oder im Nachlauf kommen in dieselbe Datei. Beim Öffnen steht jeder als Marke im Verlauf.
- **Eine Wartezeit** am Werkzeug zählt nicht zum Vorlauf. Bei 20 s Wartezeit also mindestens 20 s Vorlauf wählen.
- **Eine laufende Rohdaten-Aufnahme** ist davon unabhängig, auch ihr Zeitraffer. Die Alarm-Datei enthält immer jedes Bild.
- **Wenig Platz:** Unter 200 MB endet die Datei ordentlich, und es beginnt keine neue. Der Alarm selbst läuft weiter.
- Drehen um 90°, **Trennen** und das Beenden des Programms schließen die Datei. Ohne Kamera endet sie nach dem Nachlauf.
- Im Alarmprotokoll nennt eine zusätzliche Spalte „Rohdaten“ die Datei.

> Das Programm ist kein Sicherheitssystem. Für Brand- oder Personenschutz darf es nicht die einzige Überwachung sein.

---

## 8. Temperaturverlauf und Protokoll

Unten laufen die Kurven aller Werkzeuge mit **im Verlauf** sowie Max, Min, Mittel und Mitte des Bildes. Ein Klick auf einen
Namen über den Kurven blendet ihn ein oder aus.

| Bedienung | Wirkung |
|---|---|
| **1 min** bis **1 h**, **alles** | Zeitausschnitt |
| Mausrad | vergrößert die Zeitachse an der Mausposition |
| Ziehen | verschiebt den Ausschnitt |
| Doppelklick oder **🔍 ✕** | zeigt wieder alles |
| **0,2 s** (Auswahl 0,1 bis 10 s) | Abstand der Messwerte |
| **⏸** | hält nur die Anzeige an |
| **📌** oder Taste **M** | setzt eine Marke mit Text |
| **Leeren** | löscht den Verlauf mit seinen Marken |
| **CSV-Export** | speichert den ganzen Verlauf |

Differenzen haben eine eigene Skala am rechten Rand.

**Lange Messungen** (*neu in Version 0.9.0*): Der Verlauf behält seinen Anfang. Die letzten 200 000 Werte je Kurve, bei 0,2 s
Abstand gut 11 Stunden, bleiben, wie sie gemessen wurden. Ist er doppelt so lang, werden die älteren verdichtet: Von jedem
Zeitabschnitt bleiben der kleinste und der größte Wert, auf den Abschnitt genau. Spitzen gehen also nicht verloren, was
dazwischen lag schon. Bei 0,2 s Abstand sind es nach zwei Tagen 4 s je Abschnitt, nach zwei Wochen 32 s. Zeigt die Maus auf einen
verdichteten Wert, steht es dabei. Im **CSV-Export** nennt dann die Spalte „Verdichtet auf [s]“ für jede Zeile die Länge des
Abschnitts, 0 heißt unverändert. Wer jeden Wert braucht, startet das **Protokoll**.

![Verlauf mit vier Marken und dem Feld für den Text](images/marken.jpg)

**Marken** (*neu in Version 0.9.0*) halten fest, wann etwas geschah, zum Beispiel „Heizung ein“. **📌** oder **M** setzt eine
Marke in diesem Augenblick, bei geöffneten Aufnahmen beim gezeigten Bild. Über dem Verlauf erscheint ein Feld für den Text;
**Eingabetaste** oder **Fertig** schließt es. Ein Klick auf das Schild einer Marke öffnet es wieder, **🗑** löscht die Marke.
Möglich sind 200 Marken. Sie stehen im **CSV-Export** in der letzten Spalte „Marke“ beim nächsten Messwert und im Messbericht
in der Zeichnung und einer Tabelle. Protokoll und Rohdaten enthalten sie nicht: Mit dem Verlauf sind auch die Marken weg.

**Export oder Protokoll?** Der **CSV-Export** speichert, was schon gemessen ist. Das **Protokoll** (oben oder Taste P) schreibt
ab jetzt laufend in eine Datei und eignet sich für lange Messungen. Den Abstand stellt **Aufnahme → Temperatur-Protokoll**
ein, Vorgabe 1 s; es wird nie verdichtet. Spalten, Einheit und Zahlenformat bleiben im Protokoll wie beim Start. Später hinzugefügte Werkzeuge stehen
erst im nächsten Protokoll.

---

## 9. Aufnehmen

![Reiter Aufnahme](images/reiter-aufnahme.jpg)

### 9.1 Was wofür?

| Funktion | Ergebnis | Geeignet für |
|---|---|---|
| **Rohdaten** | `.tcraw` mit allen Temperaturwerten je Bild, etwa 2,4 MB je Sekunde | alles, was später ausgewertet werden soll. **Im Zweifel diese Wahl** |
| **Foto** | PNG mit Beschriftung, dazu auf Wunsch Rohdaten und CSV-Tabelle | einzelne Befunde |
| **Intervall-Fotos** | Fotoserie in einem eigenen Ordner | langsame Vorgänge über Stunden |
| **Video** | AVI (MJPEG), dazu auf Wunsch Messwerte als CSV | Vorführen |
| **Protokoll** | CSV mit den Messwerten | lange Messungen ohne Bilder |
| **Rohdaten mit Vorlauf** | `alarm_….tcraw` je Alarm | seltene Ereignisse, siehe [7.4](#74-rohdaten-mit-vorlauf) |

Videos und Fotos ohne Rohdaten sind nur Bilder. Emissionsgrad und Messwerkzeuge lassen sich darin nicht mehr ändern.

### 9.2 Einstellungen im Reiter „Aufnahme“

| Einstellung | Vorgabe | Bemerkung |
|---|---|---|
| **Speicherort** | Dokumente\Wärmebild-Studio | **Ändern …** wählt, **Im Explorer öffnen** zeigt ihn. Darunter steht der freie Platz |
| **CSV für deutsches Excel** | an | Semikolon und Komma; für andere Programme ausschalten |
| **Beschriftung** | alles an | Messwerte, Farbskala, Datum und Max/Min/Mitte einzeln abschaltbar |
| **Foto: Größe** | 4× | 1024 × 768 Pixel; die Messwerte werden dadurch nicht genauer |
| **Foto: Rohdaten mitspeichern** | an | anlassen |
| **Foto: Temperatur-Tabelle** | aus | ein Wert je Pixel als CSV |
| **Intervall** | alle 10 s, Anzahl 0 | 0 heißt unbegrenzt |
| **Video: Größe** | 3× | mit Messwerten als CSV |
| **Rohdaten: Zeitraffer** | 0 s | 0 zeichnet jedes Bild auf, siehe unten |
| **Rohdaten verlustfrei verkleinern** | aus | *ab Version 0.11.0*, siehe unten |
| **Protokoll: Eintrag alle** | 1 s | bei Messungen über Tage 10 s oder mehr |

**Zeitraffer für Rohdaten** (*neu in Version 0.9.0*): **Ein Bild alle … s** nimmt nur in diesem Abstand ein Bild auf, das
erste sofort. Alles liegt in einer einzigen Datei, jedes Bild mit seiner Zeit. Mit 10 s braucht ein Tag etwa 850 MB, mit 60 s
etwa 140 MB. Was zwischen zwei Bildern geschieht, fehlt in der Datei; Alarme, Verlauf und Protokoll arbeiten weiter mit jedem
Bild. Der Abstand lässt sich nur vor der Aufnahme ändern. Beim Abspielen helfen die Geschwindigkeiten 60× und 600×.

**Rohdaten verlustfrei verkleinern** (*ab Version 0.11.0*): Neue Rohdaten brauchen weniger Platz, auch die von
Fotos, Intervall-Serien und Alarmen. Jeder Wert bleibt auf das Bit genau erhalten. Wie viel es bringt, hängt vom Rauschen der
Kamera ab, denn Rauschen lässt sich nicht verkleinern:

| Rauschen (Demo-Szene, künstlich, 1 σ) | Ersparnis |
|---|---|
| 0,04 K | 72 % |
| 0,1 K | 66 % |
| 0,2 K | 60 % |
| 0,5 K | 53 % |
| 1 K | 47 % |

*Mit Aufnahmen echter Kameras ist das noch nicht gemessen.* Die Dateien heißen weiter `.tcraw` und werden wie andere geöffnet.
**Programmversionen bis 0.10.1 können sie nicht lesen,** deshalb ist die Einstellung ab Werk aus. Die Angabe, wie viele Stunden
Platz haben, rechnet vor der Aufnahme ohne Ersparnis. Jedes Bild hat eine Prüfsumme: Ein beschädigtes wird gemeldet und
weggelassen, die übrigen bleiben lesbar. Fehlt das Ende der Datei, ist sie bis zu dieser Stelle lesbar.

**Video: jedes Bild** (*neu in Version 0.10.0*): Das Video enthält jedes Bild der Kamera, auch wenn das Fenster gerade
beschäftigt ist, und die Messwert-Datei zu jedem Bild eine Zeile. Uhrzeit und Geschwindigkeit richten sich nach der Zeit der
Aufnahme, nicht nach der des Zeichnens.

- **Größe und Beschriftung** gelten so, wie sie beim Start waren. Palette, Einheit und Werkzeuge lassen sich weiter ändern.
- **Nach dem Stoppen** schreibt das Programm wartende Bilder fertig. Dauert das länger als einen Moment, zeigt ein Hinweis über
  dem Bild, wie viele noch fehlen; eine neue Aufnahme kann schon beginnen. Beim Beenden wartet das Programm darauf.
- **Kommt der PC nicht nach,** warten Bilder von gut zehn Sekunden im Arbeitsspeicher, höchstens etwa 64 MB. Danach werden
  einzelne ausgelassen: Im Video bleibt dort das vorige Bild stehen, die Messwert-Zeile ist trotzdem da. Eine Meldung und die
  Anzeige **● REC** nennen das. Es hilft eine kleinere Videogröße.

### 9.3 Begleitdatei

Neben jeder Rohdaten-Datei liegt `….tcraw.txt` mit Startzeit, Emissionswerten, Messwerkzeugen und dem
[Abgleich](#49-abgleich-mit-mehreren-messpunkten). Beide Dateien zusammen aufheben. Fehlt sie, öffnet sich die Aufnahme mit den jetzigen Einstellungen.

### 9.4 Damit nichts verloren geht

- **Laufend gesichert:** Rohdaten und CSV-Dateien erreichen etwa jede Sekunde den Datenträger, Videos etwa alle zwei
  Sekunden. Nach einem Absturz fehlt höchstens der letzte Moment.
- **Nach einem Absturz** ergänzt der nächste Start unterbrochene Videos und verkleinerte Rohdaten, damit sie sich normal öffnen
  lassen, und nennt die Dateien.
- **Wenig Platz:** Unter 2 GB warnt das Programm. Unter 200 MB schließt es alle Aufnahmen ab und startet keine neuen;
  einzelne Fotos bleiben möglich.
- **Schreibfehler** beenden die betroffene Aufnahme mit einer Meldung im roten Streifen. Eine Intervall-Serie endet erst,
  wenn drei Fotos hintereinander scheitern.
- **Lange Videos** gehen vor 2 GB in `…_teil2.avi`, `…_teil3.avi` weiter.
- **Nichts wird überschrieben:** Gibt es den Namen schon, folgt `_2`, `_3` …
- **Eine Datei öffnen, während Aufnahmen laufen:** Sie warten und gehen mit dem nächsten Live-Bild weiter. Werte aus der
  geöffneten Datei gelangen nicht hinein.

---

## 10. Auswerten

### 10.1 Aufnahmen öffnen

**Öffnen** (Strg+O) oder Dateien und Ordner ins Fenster ziehen:

- **`.tcraw`**: Rohdaten-Aufnahme oder Foto. Mehrere zusammen oder ein ganzer Intervall-Ordner werden eine Serie.
- **`.csv`**: Temperatur-Tabelle. Das Programm fragt nach den Emissionswerten, mit denen sie gespeichert wurde. Wer sie nicht
  kennt, lässt die Vorgaben stehen; angezeigt werden dann genau die Werte der Tabelle.

**Übersicht der Aufnahmen** (*neu in Version 0.9.0*): **🗂** neben **Öffnen** oder **Aufnahme → Speicherort → Übersicht** zeigt alle
Rohdaten im Speicherort mit einem kleinen Bild, die neuesten zuerst. Dazu stehen Zeit, Größe, Dauer, kleinste und größte
Temperatur und die Zahl der Alarme. Ein Ordner mit Rohdaten, etwa eine Intervall-Serie, ist ein Eintrag. Das Feld oben sucht im
Namen, **Neu einlesen** holt inzwischen gespeicherte Dateien dazu. Das Bild stammt aus der Mitte der Aufnahme, bei Serien vom
ersten Foto; gerechnet wird mit den Emissionswerten der Begleitdatei. Bei unlesbaren Dateien steht der Grund. Videos und Fotos
ohne Rohdaten erscheinen nicht. **Öffnen** beendet wie sonst auch das Live-Bild.

![Übersicht der Aufnahmen mit Vorschaubildern](images/uebersicht.jpg)

Weichen die gespeicherten Einstellungen ab, fragt ein blauer Streifen: **Übernehmen** oder **Aktuelle behalten**.

**Wiedergabe:** Leertaste spielt ab und hält an, ⏮ ⏭ gehen von Bild zu Bild, ein Klick in den Verlauf springt zu dieser
Stelle. Emissionswerte, Palette und Werkzeuge lassen sich ändern; Temperaturen und Verlauf werden neu berechnet.

**Zurück zum Live-Bild:** **Trennen**, die Kamera unter **Quelle** wählen und **Verbinden**.

Beschädigte Dateien werden so weit wie möglich gelesen. Ein halbes letztes Bild wird weggelassen, unlesbare Dateien einer Serie
werden übersprungen und unter **Ereignisse** genannt.

**Große Serien** (*neu in Version 0.9.0*): Bis 2 GB liegt eine Serie im Arbeitsspeicher. Größere lassen sich ebenso öffnen;
ihre Bilder werden erst beim Anzeigen gelesen. Die Dateien dürfen deshalb nicht verschoben oder gelöscht werden, solange die
Serie offen ist. Der Verlauf braucht bei Tausenden Fotos nach jeder Änderung an Werkzeugen oder Emissionswerten einige Sekunden.

### 10.2 Bereichsanalyse

![Auswertung mit Kennzahlen und Histogramm](images/auswertung.jpg)

Oben rechts **Auswertung**, dann bei **Bereich** das ganze Bild oder ein Werkzeug wählen:

- Maximum, Minimum, Mittelwert, Median, Streuung (σ), Spannweite, Pixelzahl
- **Anteil über** einer einstellbaren Temperatur
- Histogramm: wie oft jede Temperatur vorkommt
- bei Linien das Temperaturprofil

Bei Kreis und Polygon zählen genau die Pixel innerhalb der Form. **Temperatur-Tabelle (CSV)** und **Rohbild speichern** legen
das gezeigte Bild ab.

### 10.3 Vergleichen

![Vergleich zweier Bilder](images/vergleich.jpg)

1. **Auswertung → Vergleichen …**
2. **Vergleichsaufnahme …** wählen oder vorher **Jetziges Bild merken** drücken.
3. Das Fenster zeigt das jetzige Bild minus Vergleichsbild: Rot ist wärmer, Blau kälter. Die Tabelle nennt beide Werte jedes
   Werkzeugs.
4. **fest ±** hält die Farben gleich, **Speichern (Bild und Tabelle)** legt das Ergebnis ab.

Beide Bilder werden mit den jetzigen Emissionswerten berechnet, jedes mit seinem eigenen
[Abgleich](#49-abgleich-mit-mehreren-messpunkten), und müssen gleich gedreht sein. Kamera und Objekt dürfen sich
dazwischen nicht bewegen.

### 10.4 Messbericht

![Fenster Messbericht](images/messbericht.jpg)

**Aufnahme → Messbericht …** oder im Fenster **Auswertung**. Titel, Messobjekt, Name und Bemerkungen sind freiwillig. Es entsteht
eine HTML-Datei mit Bild, Messwerten, Grenzen, Verlauf samt Marken und Alarmen. Sie öffnet sich ohne Internet in jedem Browser und
lässt sich dort drucken oder als PDF sichern. Die Angaben stehen nur im Bericht und werden sonst nirgends gespeichert.

**Mehrere Bilder in einem Bericht** (*neu in Version 0.9.0*):

1. Im Fenster **Messbericht** **➕ Gezeigtes Bild aufnehmen** drücken. Bild, Messwerte, Grenzen und Einstellungen sind damit
   festgehalten.
2. Weitermessen oder eine andere Aufnahme öffnen und das nächste Bild aufnehmen, bis zu 40. Das Fenster darf dazwischen
   geschlossen werden.
3. Jedem Bild eine Überschrift und eine Bemerkung geben, mit ⬆ ⬇ ordnen, mit 🗑 herausnehmen.
4. **Speichern und öffnen**. Vorn steht eine Übersicht mit Höchst- und Tiefstwert und dem Ergebnis der Grenzen, danach jedes
   Bild auf einem neuen Blatt.

Im Bericht stehen dann nur die aufgenommenen Bilder, nicht das gerade gezeigte. **Verlauf und Alarme anfügen** hängt beides an,
wie es beim Speichern zu sehen ist. Die Sammlung bleibt nach dem Speichern erhalten, geht aber beim Beenden des Programms
verloren; **Alle entfernen** leert sie. Sprache und Einheit gelten wie beim Aufnehmen.

### 10.5 Als Video oder Einzelbilder ausgeben

Bei geöffneter Aufnahme steht im Reiter **Aufnahme** der Abschnitt **Geöffnete Aufnahme ausgeben**. Jedes oder jedes n-te Bild
wird mit den jetzigen Farben, Werkzeugen und Emissionswerten ausgegeben. Die Uhrzeit im Bild ist die der Aufnahme.

### 10.6 Viele Aufnahmen auf einmal auswerten

*Neu in Version 0.9.0.* **Aufnahme → 📊 Viele Aufnahmen auswerten …** misst alle Rohdaten eines Ordners mit denselben
Messwerkzeugen und zeigt je Aufnahme eine Zeile.

![Tabelle mit einer Zeile je Aufnahme, zwei Dateien sind nicht lesbar](images/mehrfach.jpg)

1. **Ordner** wählen; vorgegeben ist der Speicherort. **mit Unterordnern** nimmt auch Intervall-Serien, jedes Foto wird eine Zeile.
2. **Messwerkzeuge**: die jetzigen oder eine [Messvorlage](#63-messvorlagen), jeweils mit ihren Emissionswerten. **Emissionswerte
   jeder Aufnahme verwenden** nimmt stattdessen die Werte aus den Begleitdateien, wo es welche gibt. Der
   [Abgleich](#49-abgleich-mit-mehreren-messpunkten) stammt immer aus der Begleitdatei.
3. **Auswerten**. Jedes Bild wird gelesen, eine Stunde Rohdaten braucht meist unter einer Minute. Man kann das Fenster schließen
   und weiterarbeiten. **Abbrechen** behält, was fertig ist.
4. **Als CSV speichern** schreibt `auswertung_….csv` in den Speicherort, in der eingestellten Einheit.

**Max** und **Min** sind der höchste und der niedrigste Wert aller Bilder, **Mittel** der Durchschnitt über alle Bilder. **Grenze
überschritten** nennt Werkzeuge, deren Alarmgrenze in mindestens einem Bild überschritten war; die Wartezeit und der Alarm bei
schneller Änderung zählen hier nicht. Beschädigte Dateien halten nichts auf: In ihrer Zeile steht der Grund. Fehlt nur das Ende
einer Aufnahme, wird der Rest ausgewertet und das vermerkt. Ein Klick auf einen Namen öffnet die Aufnahme.

---

## 11. Netzwerk-Stream und Fernsteuerung

Reiter **Aufnahme → Netzwerk-Stream**, oder oben **Stream**.

1. **nur dieser PC** oder **im Netzwerk** wählen (Vorgabe: im Netzwerk, Port 8080).
2. **Stream starten**. Beim ersten Mal fragt die Windows-Firewall nach.
3. Die angezeigte Adresse im Browser öffnen.

| Adresse | Inhalt |
|---|---|
| `/` | Live-Bild mit Beschriftung und Messwerten |
| `/stream.mjpg` | Videostream, zum Beispiel für VLC oder OBS |
| `/bild.jpg` | Einzelbild |
| `/werte.json` | Messwerte für eigene Auswertungen |
| `/steuerung` | Fernsteuerung (mit Passwort) |

**Fernsteuerung:** **Fernsteuerung im Browser erlauben** ankreuzen und ein Passwort mit mindestens 4 Zeichen setzen. Sie ändert
Palette, Temperaturbereich, Isotherme, Darstellung, Emissionswerte und Werkzeuge und startet Foto, Intervall, Video, Rohdaten
und Protokoll. Alarmgrenzen nimmt die Steuerseite immer in °C an.

**Sprache und Farben** beider Webseiten richten sich ab Version 0.8.0 nach dem Browser des Betrachters, nicht nach dem
Programm: Deutsch bei deutschem Browser, sonst Englisch, dazu hell oder dunkel.

> **Achtung:** Die Übertragung ist unverschlüsselt (HTTP), und zusehen kann jedes Gerät im selben Netz ohne Passwort. Nur in
> vertrauenswürdigen Netzen benutzen, nicht ins Internet weiterleiten und kein Passwort nehmen, das woanders gilt.

Höchstens 64 Verbindungen sind gleichzeitig möglich. Nach fünf falschen Passwörtern dauert jeder weitere Versuch zwei Sekunden.

---

## 12. CAN-Bus

![Reiter CAN](images/can-bus.png)

Sendet Messwerte zyklisch über einen PEAK PCAN-USB-Adapter, zum Beispiel synchron zu Fahrzeug-Messdaten. Nötig ist der
PEAK-Treiber mit PCAN-Basic.

1. Zuerst alle Messwerkzeuge setzen und benennen.
2. Reiter **CAN**: Kanal, Baudrate (5 kBit/s bis 1 MBit/s, Vorgabe 500), Basis-ID (Vorgabe 0x700), ID-Format und Zykluszeit
   (Vorgabe 100 ms) einstellen. Die Baudrate muss zum Bus passen, die IDs dürfen dort nicht belegt sein.
3. **DBC exportieren …** und die Datei im Messsystem einbinden.
4. **CAN-Ausgabe starten**. Die Statuszeile zählt die gesendeten Botschaften.

**Belegung:** je Botschaft vier Werte, signed 16 Bit, Intel, Faktor 0,1 °C. Zuerst Max, Min, Mitte und Mittel des Bildes, dann
jedes Werkzeug (Bereiche und Linien mit Max, Mittel, Min). `0x8000` bedeutet „kein Wert“. Eine Differenz belegt einen Wert in K.
Ohne Kamera, oder wenn sie 5 Sekunden lang kein Bild liefert, haben alle Werte `0x8000`.
Wer Werkzeuge hinzufügt, löscht oder umbenennt, muss die DBC-Datei neu exportieren; das Programm weist darauf hin.

---

## 13. Typische Aufgaben

### Bauteil auf einer Platine überwachen

1. Kamera nah heran und fest aufstellen, siehe [4.4](#44-abstand-und-größe-des-objekts).
2. Rechteck über das Bauteil, **Alarm >** mit **Max** und der zulässigen Temperatur.
3. Glänzt das Gehäuse, bei ausgeschaltetem Gerät einen matten Messfleck aufbringen.
4. **Rohdaten** und **Protokoll** starten, dann die Baugruppe einschalten.
5. Für die Dauerüberwachung statt durchgehender Rohdaten **Rohdaten mit Vorlauf** einschalten, siehe
   [7.4](#74-rohdaten-mit-vorlauf).

### Erwärmung beim Einschalten zeigen

1. Kalten Zustand abwarten, **Auswertung → Vergleichen … → Jetziges Bild merken**.
2. Gerät einschalten. Das Vergleichsfenster zeigt die Erwärmung in K.
3. **Speichern (Bild und Tabelle)**.

### Kalte Stellen an einer Außenwand finden

1. Innen und außen sollte ein deutlicher Unterschied herrschen, am besten 10 °C oder mehr.
2. Material **Putz**, reflektierte und Lufttemperatur auf Raumtemperatur.
3. **Isotherme** auf **alles unter** und eine Temperatur wenig unter dem Wandmittel stellen. Geht es um Feuchte, stattdessen
   **Taupunkt** wählen und im Reiter **Emission** die gemessene **Lufttemperatur** und **Luftfeuchte** eintragen.
4. Festen Temperaturbereich wählen, damit alle Räume gleich gefärbt sind, dann je Stelle ein Foto.

### Langzeitmessung über Nacht

1. Freien Platz im Reiter **Aufnahme** prüfen. Rohdaten brauchen fast 9 GB je Stunde, mit **Rohdaten verlustfrei
   verkleinern** deutlich weniger.
2. Meist genügen Rohdaten mit **Zeitraffer** 60 s (*neu in Version 0.9.0*) oder **Intervall-Fotos** alle 60 s
   mit Rohdaten, dazu das **Protokoll** alle 10 s.
3. In Windows den Ruhezustand abschalten.
4. Am nächsten Tag die Rohdaten-Datei oder den Intervall-Ordner ins Fenster ziehen.

### Zwei gleiche Teile vergleichen

1. Auf jedes Teil einen gleich großen Bereich legen.
2. **Differenz ΔT** aus beiden bilden.
3. An der Differenz **Alarm >** und **Alarm <** setzen, zum Beispiel +5 K und −5 K.

---

## 14. Einstellungen

Darstellung, Emissionswerte, Messwerkzeuge mit Grenzen, Speicherort und die Optionen für Aufnahme, Stream und CAN gelten beim
nächsten Start wieder. Sie stehen in `%APPDATA%\Waermebild-Studio\einstellungen.txt` auf diesem PC.

**Nicht gespeichert** werden das Passwort der Fernsteuerung und ob Stream, Fernsteuerung oder CAN-Ausgabe eingeschaltet waren.
Sie sind nach jedem Start aus.

**Zurücksetzen:** **Aufnahme → Einstellungen → Alles zurücksetzen …** stellt den Stand des ersten Starts her, auch die
Messwerkzeuge, Sprache und Design. Eigene Materialien bleiben erhalten. Während einer Aufnahme ist der Knopf gesperrt. Nur die Emissionswerte
setzt **Zurücksetzen (ε 0,95 · 22 °C · 1 m)** im Reiter **Emission** zurück.

Unbrauchbare Zeilen in der Datei werden übergangen. Eine ganz unlesbare Datei wird als `einstellungen_defekt.txt`
beiseitegelegt.

### 14.1 Sprache und Design

*Ab Version 0.8.0 enthalten.* Reiter **Bild**, ganz unten im Abschnitt **Oberfläche**:

| Einstellung | Auswahl | Vorgabe |
|---|---|---|
| **Sprache / Language** | Automatisch, Deutsch, English | Automatisch: Deutsch auf einem deutschen Windows, sonst Englisch |
| **Design** | System, Hell, Dunkel | Dunkel; *System* folgt der Einstellung von Windows |

![Reiter Bild mit dem Abschnitt Oberfläche im hellen Design](images/oberflaeche.jpg)

Beides wirkt sofort und gilt auch beim nächsten Start.

**Der Sprache folgen** alle Texte im Fenster, Meldungen, Hilfe, Messbericht und die Beschriftung von Fotos und Videos. Zahlen
erscheinen auf Deutsch als 36,5 und auf Englisch als 36.5; eingeben kann man immer beides. Das Datum lautet 31.12.2025 oder
2025-12-31.

**Gleich bleiben** CSV-Dateien, Alarmprotokoll, CAN-Signale und DBC-Datei, `/werte.json`, die Einstellungsdatei, Dateinamen und
der Ordner „Wärmebild-Studio“. Das Zahlenformat der CSV-Dateien hängt nur an **CSV für deutsches Excel**. Namen vorhandener
Werkzeuge und schon notierte Ereignisse ändern sich nicht.

Einblendungen im Wärmebild haben in beiden Designs dunkle Kästchen, damit sie auf jeder Farbe lesbar sind.

---

## 15. Tastenkürzel

| Taste | Wirkung |
|---|---|
| Leertaste | Standbild an/aus; bei geöffneten Aufnahmen abspielen/anhalten |
| F · V · I · R · P | Foto · Video · Intervall-Fotos · Rohdaten · Protokoll |
| M | Marke mit Text im Verlauf setzen |
| 1 · 2 · 3 · 4 | Auswählen · Punkt · Bereich · Linie |
| Pfeiltasten | angeklicktes Werkzeug um 1 Pixel verschieben, mit Umschalt um 10 |
| Strg+C · Strg+V | angeklicktes Werkzeug kopieren · einfügen |
| Entf · Esc | angeklicktes Werkzeug löschen · zurück zum Auswählen |
| Strg+Z · Strg+Y | rückgängig · wiederherstellen |
| Strg+O · F1 | Aufnahme öffnen · Hilfe |
| F11 | Vollbild an und aus, auch mit Esc beenden |
| Mausrad · + · − | Bild vergrößern und verkleinern |
| 0 | ganzes Bild zeigen |

Beim Tippen in einem Eingabefeld sind die Kürzel aus.

---

## 16. Hilfe bei Problemen

| Problem | Ursache und Lösung |
|---|---|
| Nur die Demo-Szene, keine Kamera | anderes Kabel oder anderen Anschluss probieren, **Suchen** drücken, unter **Quelle** wählen, **Verbinden** |
| Kamera wird nicht gefunden | anderes Programm benutzt sie: dort schließen. Sie muss 256 × 384 Bilder liefern |
| „seit … s kein Bild von der Kamera“ | Kabel prüfen, **Trennen** und **Verbinden** |
| Metall wird viel zu kalt angezeigt | Emissionsgrad zu hoch oder Spiegelung, siehe [4.1](#41-emissionsgrad-ε) und [4.2](#42-spiegelnde-flächen) |
| Statt einer Temperatur steht „–“ | Emissionsgrad zu klein oder reflektierte Temperatur zu hoch, siehe [4.3](#43-reflektierte-temperatur) |
| Kleines Bauteil zu kalt | weniger als 3 × 3 Pixel groß: näher heran, siehe [4.4](#44-abstand-und-größe-des-objekts) |
| Werte wandern nach dem Anstecken | Kamera einige Minuten warmlaufen lassen |
| Heißer Fleck wandert mit der Kamera | Spiegelung |
| Farben springen ständig | **Temperaturbereich der Farben** auf **Fest** |
| Zahlen in Excel in einer Spalte oder als Text | **CSV für deutsches Excel** umschalten und neu speichern |
| Kein weiteres Werkzeug möglich | 16 sind belegt: eines löschen |
| Alarm bei zu kalter Stelle bleibt aus | bei „Alarm <“ **Min** statt Max wählen |
| Alarm kommt bei jedem kurzen Ausreißer | **Alarm erst nach** auf einige Sekunden stellen, siehe [7.1](#71-grenze-einstellen) |
| Alarm bei schneller Änderung kommt nicht | steht dort dauernd **wird gemessen …**, die Grenze höher wählen, siehe [7.3](#73-alarm-bei-schneller-änderung) |
| Ein Teil des Bildes fehlt | es ist vergrößert: Taste **0** oder **🔍 … ✕** im Bild |
| Alarmton stört | **Messwerte → Alarme → Ton aus**, oder das Häkchen **Ton** entfernen |
| Eine Serie zeigt „wurde inzwischen geändert“ oder ist nicht mehr lesbar | Dateien wurden verschoben, gelöscht oder überschrieben: neu öffnen |
| Aufnahme endet von selbst | roten Streifen lesen: Datenträger voll oder entfernt |
| „Die Bilder sind verschieden groß“ | beide Aufnahmen gleich drehen |
| Stream nicht erreichbar | Firewall-Frage bestätigt? Beide Geräte im selben Netz? **im Netzwerk** gewählt? Port frei? |
| Fernsteuerung gesperrt | Passwort mit mindestens 4 Zeichen setzen |
| Die Oberfläche hat die falsche Sprache | Reiter **Bild** (englisch *Image*), ganz unten **Sprache / Language** |
| Aufnahmeknöpfe stehen in einer zweiten Zeile | das Fenster ist schmal: größer ziehen, siehe [2.1](#21-kleine-fenster) |
| CAN startet nicht | PEAK-Treiber mit PCAN-Basic installieren, Kanal prüfen |
| CAN meldet Sendefehler | Baudrate, Abschlusswiderstände und Verkabelung prüfen |
| Messsystem zeigt falsche CAN-Werte | DBC nach Änderungen an den Werkzeugen neu exportieren |

---

## 17. Häufige Fragen

**Wie genau ist die Anzeige?**
Das hängt von der Kamera ab; ihr Datenblatt nennt die Toleranz. Dazu kommen Fehler durch Emissionsgrad, Spiegelung und
Abstand. Eine Messreihe mit diesem Programm gegen ein Vergleichsthermometer steht noch aus.

**Kann ich den Emissionsgrad nach der Messung ändern?**
Ja, wenn Rohdaten (`.tcraw`) gespeichert sind. In einem reinen PNG oder Video nicht.

**Zeigt mir die Isotherme die Ursache?**
Nein, sie färbt nur Temperaturen ein. Auch eine Spiegelung kann sie einfärben.

**Läuft die Messung weiter, wenn ich ein Standbild ansehe?**
Ja, nur die Anzeige steht.

**Gehen Messwerte verloren, wenn der PC viel zu tun hat?**
Nein (*neu in Version 0.9.0*). Bilder, die inzwischen ankommen, werden nachgeholt und mit ihrer eigenen Zeit gemessen: für
Alarme, Verlauf, Protokoll und Rohdaten, *neu in Version 0.10.0* auch für Videos und deren Messwert-Datei
([9.2](#92-einstellungen-im-reiter-aufnahme)). Grenzen gibt es nur, wenn das Fenster lange stillsteht, zum Beispiel weil ein
Dateidialog offen bleibt: Nach mehr als zehn Sekunden können Bilder im Video fehlen, nach gut drei Minuten auch in allem
anderen. Das Programm meldet beides.

**Überträgt das Programm Daten ins Internet?**
Nein. Es gibt keine Telemetrie und keine Update-Prüfung. Nur Stream und CAN geben Werte weiter, und beide müssen von Hand
gestartet werden.

**Ist mein Bericht an einen Namen gebunden?**
Nur, wenn man ihn einträgt. Bilder und Tabellen enthalten Datum und Messwerte, aber keinen Benutzernamen.

Was noch kommen könnte, steht in den [Ideen für später](IDEEN.md) und im [Ablaufplan](../ABLAUFPLAN.md).

---

## 18. Dateien und Formate

| Datei | Inhalt |
|---|---|
| `foto_….png`, `intervall_…` | Fotos und Ordner der Intervall-Serien |
| `video_….avi`, `video_…_messwerte.csv` | Video und Messwerte jedes Bildes |
| `rohdaten_….tcraw`, `….tcraw.txt` | Rohdaten und Begleitdatei |
| `temperaturverlauf_….csv` | laufendes Protokoll |
| `verlauf_export_….csv` | CSV-Export des Verlaufs |
| `temperaturen_….csv`, `rohbild_….tcraw` | einzelnes Bild aus der Auswertung |
| `alarm_….png`, `alarme_….csv` | Alarm-Fotos und Alarmprotokoll |
| `alarm_….tcraw`, `….tcraw.txt` | Rohdaten eines Alarms mit Vorlauf |
| `bericht_….html`, `vergleich_…` | Messbericht und Vergleich |
| `aufnahme_….avi`, `bilder_…` | ausgegebene Aufnahme |
| `auswertung_….csv` | Tabelle über viele Aufnahmen |

**`.tcraw`** – Kopf: `TCRAW001`, Breite und Höhe (je u32, little-endian), 8 Byte reserviert. Danach je Bild die Zeit in ms
(f64) und die Rohwerte (u16, Kelvin × 64).

**`.tcraw`, verkleinert** (*ab Version 0.11.0*) – Kopf wie oben, aber `TCRAW002`. Danach je Bild: Länge der Daten
(u32), Art (u8: 0 = Rohwerte wie oben, 1 = gepackt), `WBF`, Zeit in ms (f64), CRC-32 über diese 16 Byte und die Daten (u32), die
Daten. Am Ende steht das Verzeichnis: je Bild Stelle in der Datei (u64) und Zeit (f64), dann Beginn des Verzeichnisses (u64),
Anzahl (u32), CRC-32 (u32), `WBSINDEX`. Jedes Bild ist für sich gepackt, das Verfahren steht in `src/pack.rs`.

**`.tcraw.txt`** – lesbarer Text: Startzeit, Emissionswerte, Messwerkzeuge und Abgleich (`abgleich = angezeigt>wahr …` in °C), bei Alarm-Aufzeichnungen auch die Alarme.

**Temperatur-Tabelle `.csv`** – eine Zeile pro Bildzeile, Werte in °C nach allen Korrekturen.

**Verlauf/Protokoll `.csv`** – Datum/Uhrzeit auf die Millisekunde, vergangene Millisekunden, je Messwert eine Spalte. Beim CSV-Export folgen
„Verdichtet auf [s]“, wenn ältere Werte verdichtet sind, und „Marke“, wenn Marken gesetzt sind.

**Selbst bauen:** siehe [README](../README.md#selbst-bauen).

---

## 19. Begriffe

| Begriff | Bedeutung |
|---|---|
| **Abgleich** | Ausgleich der Abweichung der Kamera an mehreren Temperaturen |
| **Botschaft** | ein Datenpaket auf dem CAN-Bus |
| **DBC** | Datei, die einem Messsystem die CAN-Botschaften erklärt |
| **Emissionsgrad ε** | wie gut eine Oberfläche Wärme abstrahlt, 0 bis 1 |
| **Histogramm** | Balkenbild, das zeigt, wie oft jede Temperatur vorkommt |
| **Isotherme** | eingefärbter Temperaturbereich im Bild |
| **K (Kelvin)** | Einheit für Temperaturunterschiede; 1 K Unterschied = 1 °C Unterschied |
| **Median** | mittlerer Wert, wenn man alle Pixel sortiert |
| **MJPEG** | Video aus einzelnen JPG-Bildern |
| **Offset** | fester Zuschlag auf alle Werte |
| **Palette** | Zuordnung von Temperaturen zu Farben |
| **Reflektierte Temperatur** | Temperatur dessen, was sich in der Fläche spiegelt |
| **Rohdaten** | unveränderte Messwerte der Kamera |
| **Streuung (σ)** | wie stark die Werte um den Mittelwert schwanken |
| **Taupunkt** | Temperatur, bei der aus der Luft Wasser ausfällt |
| **UVC** | Standard für USB-Kameras |
