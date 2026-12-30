# Bitcoin Genealogy Explorer – Fachliche Anforderungsspezifikation

## 1. Ziel der Anwendung

Die native Linux-Desktop-App macht die Abstammung der Zahlungseingänge einer Bitcoin-Mainnet-Adresse bis zu sämtlichen erreichbaren Coinbase-Transaktionen als interaktiven gerichteten Graphen nachvollziehbar. Jede dargestellte Beziehung muss anhand der Blockchain überprüfbar sein.

## 2. Grundlegende Anforderungen

Online-Analysen verwenden [Esplora oder electrs](#14-datenanbieter). Massgeblich sind der [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit), die [vollständige Input-Rückverfolgung](#32-rückverfolgung-der-herkunft) und die [schrittweise Bedienung ohne feste Tiefengrenze](#5-ablauf-einer-analyse). Eine Wallet-Verbindung ist nicht erforderlich.

## 3. Fachliche Rückverfolgungslogik

### 3.1 Ausgangspunkt der Analyse

Der Benutzer gibt eine gültige Bitcoin-Mainnet-Adresse ein. Ein primärer Klick auf das Adressfeld markiert den gesamten Inhalt, auch wenn das Feld bereits fokussiert ist, sodass er direkt ersetzt werden kann. Auch formal gültige Mainnet-Witness-Adressen mit unbekanntem Skripttyp werden anhand ihres exakten Ausgabeskripts untersucht. Ungültige Adressen, Adressen anderer Netze und Einschränkungen der Datenquelle werden unterschieden.

Layer 0 enthält jeden historischen, am [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) bestätigten Output mit exakt diesem Skript, auch mehrere derselben Transaktion und bereits ausgegebene Outputs. Reine Input-Treffer begründen keinen Ausgangspunkt. Für die Abdeckung gilt [Abschnitt 12.1](#121-vollständigkeit-der-adresshistorie).

### 3.2 Rückverfolgung der Herkunft

Für jeden Nicht-Coinbase-Output folgt die Anwendung allen Inputs seiner erzeugenden Transaktion zu den konkreten Vorgänger-Outputs, auch zu früheren Transaktionen desselben Blocks. Betrag, Alter, Skripttyp und vermutete wirtschaftliche Bedeutung dürfen keinen Input ausschliessen. Das [Abschlusskriterium](#122-vollständigkeit-der-abstammungspfade-und-gesamtstatus) gilt für alle erreichbaren Pfade.

### 3.3 Vollständige Abstammung statt Satoshi-Zuordnung

Bitcoin ordnet Inputs innerhalb einer Transaktion nicht verbindlich einzelnen Outputs zu. Jeder Output hat die vollständige [Abstammung](#32-rückverfolgung-der-herkunft) der Transaktion. Eine anteilige Zuordnung zu bestimmten Inputs entfällt.

### 3.4 Ende eines Suchpfades

Ein Coinbase-Output beendet den Pfad in jedem Layer, auch in Layer 0. Die Anwendung verfolgt enthaltene Gebühren nicht weiter und unterscheidet keine einzelnen Satoshis nach Blocksubvention und Gebühren.

## 4. Fachliches Graphmodell

### 4.1 Knoten

Jeder Knoten steht für genau einen historischen Transaktions-Output (TXO). Block-Hash, Transaktionsposition im Block und Output-Index identifizieren ihn eindeutig, selbst bei gleicher TXID und gleichem Index. Dieselbe Adresse kann zu mehreren Knoten gehören.

### 4.2 Kanten

Für jede eindeutig belegte Input-Referenz führt ein Pfeil vom untersuchten Output zum historischen Vorgänger. Verbinde jeden untersuchten Output der erzeugenden Transaktion mit allen aufgelösten Vorgängern. Kanten tragen keine hypothetischen Beträge.

Bei doppelter TXID muss die Quelle das ausgegebene Vorkommen im Kontext der ausgebenden Transaktion belegen. Ohne Nachweis bleibt die Referenz als «mehrdeutig» offen. Die erste Version rekonstruiert keine historischen Überschreibungen. Alle offenen Referenzen bleiben am Knoten sichtbar.

Unterscheide die tatsächliche Input-Anzahl (einschliesslich offener und Coinbase-Inputs), ausgehende Kanten (aufgelöste Referenzen) und alle anliegenden Kanten (ein- und ausgehend).

### 4.3 Gemeinsame Vorfahren

Treffen Pfade auf denselben historischen Output, teilen sie einen Knoten. Alle Verbindungen bleiben erhalten. Ein bereits untersuchter Output braucht keine erneute Rückverfolgung.

### 4.4 Layer

Der Layer ist die kürzeste bekannte Entfernung von einem beliebigen Ausgangsknoten in Kanten (Transaktionsschritten), unabhängig von Blockhöhe, Blockzeit und Alter. Ausgangsknoten bleiben auch bei längeren Pfaden in Layer 0. Der gerichtete azyklische Graph (DAG) erlaubt Kanten innerhalb eines Layers und über mehrere Layer hinweg.

## 5. Ablauf einer Analyse

1. [Eingegebene Adresse prüfen](#31-ausgangspunkt-der-analyse), [Lauf starten](#9-einzelne-analyseläufe), [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) bestimmen und Historie laden. Bekannte Ausgangs-Outputs dürfen als vorläufiger Layer 0 erscheinen.
2. Bei [ausreichender Abdeckung](#121-vollständigkeit-der-adresshistorie) den niedrigsten Layer mit offenen, bearbeitbaren Aufgaben anbieten. Sind frühere Aufgaben unauflösbar, darf der Benutzer ausdrücklich einen tieferen erreichbaren Layer wählen.
3. Auf Anforderung einen ganzen Layer oder nur die offenen Inputs eines gewählten Knotens untersuchen, Knoten und Kanten ergänzen, Coinbase-Endpunkte markieren und Statistiken aktualisieren. Für beide Aktionen gelten dieselben Voraussetzungen für Historie und Route sowie dieselben Regeln für Abbruch und Fortsetzung. Es gibt keine feste Tiefengrenze. Ein Layer ist vollständig verarbeitet, wenn alle zu untersuchenden Knoten erfolgreich verarbeitet sind.

Auch während eines Input-Abrufs sind Abbruch und Fortsetzung im selben Lauf möglich. Beim Fortsetzen nur offene Inputs untersuchen. Bei unverändertem Datenstand muss derselbe Graph wie bei einem ununterbrochenen Lauf entstehen. Nachträglich aufgelöste Referenzen erfordern eine Neuberechnung von Layern und Pfadstatistiken.

## 6. Graphische Darstellung

Der gerichtete Graph steht im Zentrum der Oberfläche. Ordne die Ausgangsknoten möglichst oben und die weiteren [Layer](#44-layer) nach unten an.

### 6.1 Visuelle Unterscheidung

Ausgangsknoten, Zwischenknoten und Coinbase-Endpunkte, Auswahl, [Untersuchungsstatus](#12-fehlerbehandlung-und-vollständigkeit) und offene Input-Referenzen müssen auch bei mehreren gleichzeitigen Eigenschaften eindeutig unterscheidbar sein.

Beschrifte Knoten mit verkürzter Adresse oder ersatzweise dem Ausgabeskript. Neben dem Output-Index stehen [lokales Datum und Uhrzeit](#131-anzeige-der-systemzeitzone) des bestätigenden Blocks oder «Zeit unbekannt». Bei höherem Zoom erscheinen BTC-Betrag des Outputs und Blockhöhe. Eine Markierung zeigt den Untersuchungszustand, die [Details](#7-informationen-zu-einzelnen-knoten) dessen Bezeichnung.

Ab Zoom 0,9 kennzeichnet ein neutrales Symbol neben der Blockhöhe auffällige [Transaktionsmuster](#72-klassifikation-von-transaktionsmustern). Die zugängliche Knotenbeschreibung nennt auffällige Muster unabhängig vom Zoom. Knotengrösse und Position bleiben erhalten.

Bei ausreichendem Zoom steht «Inputs» unter Nicht-Coinbase-Knoten neben den ausgehenden Pfeilen. Schon vor dem nächsten Schritt zählt die Anzeige ohne Zusatzabruf alle [Input-Referenzen](#42-kanten), auch offene und solche zu geladenen Outputs. Die Zahl neuer Knoten hängt von Auflösung und [Layer-Zuordnung](#44-layer) ab.

Eine zuschaltbare Ansicht kennzeichnet benachbarte Outputs desselben historischen Transaktionsvorkommens innerhalb eines Layers durch einen gemeinsamen Rahmen mit verkürzter TXID. Jeder Output bleibt einzeln auswählbar. Die Gruppierung ist anfangs aus.

### 6.2 Interaktionsmöglichkeiten

Unter jedem Knoten mit offenen Inputs steht die Symbolschaltfläche «Inputs untersuchen». Sie untersucht die offenen Inputs dieses Knotens und ergänzt seine direkten Vorgänger im Graphen. Sobald alle Inputs aufgelöst sind, verschwindet die Schaltfläche. Ist der Abruf nicht verfügbar, ist sie deaktiviert.

Der Graph lässt sich stufenlos zoomen und frei verschieben. Die Auswahl eines Knotens öffnet seine [Details](#7-informationen-zu-einzelnen-knoten). Beim Einpassen bleiben die schwebenden Bedienelemente frei.

Die Lupe neben «Statistik» öffnet ein an der Lupe ausgerichtetes, der verfügbaren Breite angepasstes Suchfeld mit Fokus. Die Suche vergleicht vollständige Mainnet-Adressen anhand des Ausgabeskripts und vollständige TXIDs in Anzeigereihenfolge. Sie aktualisiert bei Eingabe und Graphänderungen alle Treffer einzeln mit Output-Index, Blockhöhe, Transaktionsposition und Block-Hash als Kurzinfo. Enter wählt einen einzelnen Treffer, Escape schliesst die Suche. Die Auswahl zentriert den Treffer bei gleicher Zoomstufe.

Rechts unten im sichtbaren Graphenausschnitt schweben Schaltflächen für die Minimap sowie zum Verkleinern, Vergrössern und Einpassen des gesamten Graphen. Die Schaltflächen zeigen Symbole und haben zugängliche Namen sowie Kurzinfos.

Links unten im Graphenausschnitt schwebt die Symbolschaltfläche «Nach Transaktion gruppieren». Sie bleibt im geladenen Graphen sichtbar und ist ausgegraut, solange kein sichtbarer Layer benachbarte Outputs desselben Transaktionsvorkommens enthält. Eine Kurzinfo erläutert den deaktivierten Zustand.

Die Minimap ist beim Programmstart eingeschaltet und erscheint, sobald ein Graph sichtbar ist. Der Schalter «Minimap anzeigen» blendet sie ein oder aus und behält die Einstellung für die laufende Programmsitzung bei. Die Minimap zeigt die sichtbaren Layer in vereinfachter Form und markiert den aktuellen Ausschnitt mit einem Rahmen. Ein Klick zentriert die entsprechende Stelle bei gleicher Zoomstufe und erhält die Knotenauswahl.

Unter «Transaktion und Block» führen getrennte Links nach [Bestätigung](#15-datenschutz) zum gewählten Vorkommen und seinem Block im [eingestellten Explorer](#14-datenanbieter). Ist eine doppelte TXID dort mehrdeutig, biete nur den eindeutig zugehörigen Block an. Fehlt auch dieser, zeige die Einschränkung. Offline-Beispiele erhalten einen Hinweis.

Minimap und Hervorhebung lassen beim Umschalten Zoom, Ausschnitt und Auswahl unverändert. Gruppierung, Hervorhebung und Layerfilter erhalten Knotenpositionen und Abstammungsbeziehungen. Die Statistik berücksichtigt stets den gesamten Graphen.

Über «Layer filtern» in der Graph-Werkzeugleiste lassen sich einzelne Layer ausblenden und mit «Alle Layer anzeigen» wieder einblenden. Eine Kante ist nur sichtbar, wenn beide Endpunkte sichtbar sind. Neue Layer eines laufenden Graphen sind zunächst sichtbar. Die Graphsuche umfasst alle geladenen Outputs und blendet bei der Auswahl eines ausgeblendeten Treffers dessen Layer ein. Der Filter öffnet neben der Suche. Neue Läufe starten mit allen Layern sichtbar.

Der Schalter «Gemeinsame Vorfahren hervorheben» in der Graph-Werkzeugleiste hellt den Hintergrund sichtbarer Outputs auf, die von mindestens zwei verschiedenen Ausgangs-Outputs erreichbar sind. Knotenrolle, Untersuchungsstatus und Auswahl bleiben erkennbar. Solange der Schalter aktiv ist, berücksichtigt die Ansicht auch neu ermittelte gemeinsame Vorfahren. Ein neuer Lauf beginnt mit ausgeschalteter Hervorhebung. Der Schalter neben dem Filter meldet seinen Zustand. Die Markierung bleibt auch ohne Beschriftung sichtbar und gehört zum zugänglichen Knotennamen.

Beim Hinzufügen neuer Layer soll die bisherige Anordnung des Graphen möglichst stabil bleiben.

## 7. Informationen zu einzelnen Knoten

Die Details erscheinen neben dem Graphen (bis 400 logische Pixel breit) oder bei wenig Platz als Dialog. Bitcoin-Adresse, TXID, Ausgabeskript (Hex) und Block-Hash lassen sich jeweils vollständig kopieren.

- Ausgabeskript und Skripttyp, vollständige Adresse (ersatzweise Skriptdarstellung), Coinbase-Eigenschaft und [Ausgabestatus](#71-ausgabestatus).
- TXID, Position im Block, Input- und Output-Anzahl, Blockhöhe, Hash, Datum, Uhrzeit und Alter des Outputs.
- [Bekannte Pfade und Entfernungen zu den Ausgangsknoten](#83-pfadanalysen).

Oben stehen Output-Kennung, Layer, gegebenenfalls Graphrolle und Betrag in BTC und Satoshis. Zeige den nullbasierten Index mit bekannter Gesamtzahl als «Output #1 von 2», sonst allein. Zahlen verwenden Schweizer Tausendertrennzeichen und passende Einzahl oder Mehrzahl.

Aufklappbar sind «Output-Eigenschaften», «Transaktion und Block», gegebenenfalls [«Transaktionsmuster»](#72-klassifikation-von-transaktionsmustern), «Untersuchungsstatus», «Abstammungspfade» und «Technische Details». Für «Untersucht» gilt der [Untersuchungsstatus](#12-fehlerbehandlung-und-vollständigkeit). Ein Balken zeigt den Anteil aufgelöster an bekannten Input-Referenzen.

In der Übersicht steht der Adresstyp in einer eigenen Zeile direkt unter der verkürzten Adresse. Die Anzeige unterscheidet Legacy (P2PKH), P2SH, Native SegWit (P2WPKH oder P2WSH), Taproot (P2TR) und Pay-to-Anchor (P2A). Adressen mit unbekanntem Typ erhalten den Zusatz «Unbekannter Typ». Bei Outputs ohne zuordenbare Adresse erscheint die Skriptkennung allein.

### 7.1 Ausgabestatus

Die Anzeige benötigt keine zusätzlichen historischen Abfragen. Der Ausgabestatus bezieht sich auf den [Blockchain-Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit). Für Ausgangs-Outputs erscheint er in Layer 0 und in den Output-Details.

- **spent** bedeutet, dass eine bis zum Stichtag bestätigte Transaktion den Output nachweislich als Input verwendet hat. Der Nachweis kann aus der Adresshistorie oder einer eindeutig aufgelösten Graphkante stammen.
- **unspent** setzt eine vollständige Adresshistorie mit auswertbaren Input-Referenzen und ohne Hinweis auf eine Ausgabe dieses Outputs voraus.
- **unbekannt** bleibt der Status ohne ausreichenden Nachweis, etwa bei unvollständiger Historie oder mehrdeutigen historischen Referenzen.

Für andere Knoten zeigt die Detailansicht «Ausgabe belegt», sobald eine aufgelöste Graphkante die Ausgabe nachweist, und sonst «Ausgabestatus unbekannt».

### 7.2 Klassifikation von Transaktionsmustern

Alle Outputs desselben historischen Transaktionsvorkommens teilen ein Muster, sofern die Inputzahl und alle Outputs vorliegen. Coinbase und Transaktionen ohne Inputs bleiben ohne Muster. Auch offene Inputs zählen. Relevant sind nur positive Outputs ohne OP_RETURN. OP_RETURN zählt separat als Datenausgabe.

Für relevante Outputs gilt die erste passende Regel.

1. **Betragsgleiche Outputs** ab fünf Inputs, wenn mindestens 30 % der relevanten Outputs denselben Betrag und zusammen mindestens fünf verschiedene Ausgabeskripte haben.
2. **Aufteilung** bei weniger als sechs Inputs und mindestens fünf relevanten Outputs, von denen mindestens 80 % denselben Betrag haben.
3. **Sammelzahlung** ab zehn relevanten Outputs, bei sechs oder mehr Inputs zusätzlich mindestens drei relevante Outputs pro Input.

Unter passenden Betragsgruppen gewinnt die grösste, bei Gleichstand die mit mehr unterschiedlichen Skripten und zuletzt die mit dem kleinsten Betrag. Trifft keine der drei Regeln zu, entscheidet die Anzahl der Inputs und relevanten Outputs.

| Inputs | Ein relevanter Output | Zwei | Drei oder mehr |
| --- | --- | --- | --- |
| 1–3 | Einzelausgabe | Standardzahlung | Mehrfachzahlung |
| 4–5 | Kleine Konsolidierung | Standardzahlung | Mehrfachzahlung |
| 6–9 | Kleine Konsolidierung | Zahlung mit vielen Inputs | Komplexe Transaktion |
| Ab 10 | Konsolidierung | Zahlung mit vielen Inputs | Komplexe Transaktion |

Einzelausgabe und Standardzahlung erscheinen nur in den Details und ohne Erklärungen. Bei OP_RETURN tritt «Datenausgabe» an ihre Stelle. Ohne relevante Outputs erscheint nur bei OP_RETURN ein Muster («Datenausgabe»). Bei anderen Mustern wird sie zusätzlich ausgewiesen. Alle Muster ausser Einzelausgabe und Standardzahlung gelten im [Graphen](#61-visuelle-unterscheidung) als auffällig.

Der anfangs geöffnete Detailabschnitt nennt Muster, Inputzahl, gesamte und gegebenenfalls relevante Outputzahl sowie vorhandene OP_RETURN-Outputs. Bei einer passenden Betragsgruppe zeigt er Anzahl, Betrag und Skriptvielfalt der Gruppe, sonst bei mehreren relevanten Outputs die Zahl verschiedener Skripte und Beträge. Nur auffällige Muster erhalten getrennte «Mögliche Erklärungen» ohne Wahrscheinlichkeiten oder Zuschreibung eines tatsächlichen Zwecks. Bei kleiner Konsolidierung sind dies «Zusammenführung kleiner Guthaben» und «Zahlung ohne Wechselgeld».

## 8. Statistische Auswertungen

«Statistik» wechselt im breiten Fenster den Inhalt der Seitenleiste und öffnet im schmalen einen scrollbaren Dialog. Der aktive Schalter ist wie die Graphsuche blaugrau. Ein segmentierter Balken zeigt die Verteilung der bekannten Outputs mit absoluten Zahlen.

### 8.1 Allgemeine Kennzahlen

- Anzahl historischer Ausgangs-Outputs und darunter «davon ausgegeben» mit der Anzahl belegter Ausgaben. «Noch verfügbar» zeigt in einer eigenen Zeile die Summe in BTC der am Stichtag als `unspent` belegten Ausgangs-Outputs. Fehlt bei einem dieser Outputs der Betrag, ist die Summe nicht verfügbar. Fälle mit unbekanntem [Ausgabestatus](#71-ausgabestatus) werden separat gezählt, falls vorhanden. «Teilweise ausgegeben» erscheint, sobald sowohl `spent` als auch `unspent` vorkommen.
- Gesamtbetrag historischer Zahlungseingänge, unbekannt bei fehlendem Ausgangsbetrag.
- Anzahl entdeckter Outputs, unterschiedlicher Transaktionsvorkommen im Block, identifizierbarer unterschiedlicher Adressen und Kanten des Output-Graphen.
- Anzahl vollständig untersuchter, noch nicht untersuchter und nicht auflösbarer Knoten sowie offener Input-Referenzen je betroffenem Output. Coinbase-Endpunkte zählen separat von untersuchten Outputs.
- Getrennte Anzahlen erreichter Coinbase-Outputs, unterschiedlicher Coinbase-Transaktionsvorkommen und Coinbase-Blöcke.
- Layer des laufenden Schritts und tiefster erreichter Layer.

### 8.2 Coinbase-Herkunft

Die Übersicht stellt älteste und jüngste erreichte Coinbase mit Blockzeit, Höhe und Alter nebeneinander. Massgeblich sind bekannte Blockzeiten, bei Gleichstand die Höhe. Die niedrigste und höchste Blockhöhe berücksichtigen auch Vorkommen ohne Zeitstempel. Bei Lücken erscheint die Anzahl mit bekannter Zeit. Ohne Coinbase entfallen Extrem- und Alterswerte. Das Alter jedes Ursprungs verwendet den [festen Bezugspunkt](#10-blockchain-stichtag-und-reproduzierbarkeit) und das Format der Output-Details.

Die Verteilungen nach UTC-Jahr und Halving-Epoche zählen jedes historische Coinbase-Transaktionsvorkommen einmal. Fehlt der Blockzeitstempel, zählt das Vorkommen unter «Jahr unbekannt» und wird anhand seiner Blockhöhe weiterhin einer Halving-Epoche zugeordnet.

In der Analyse-Statistik stehen die Transaktions- und Blockzahlen sowie die Verteilungen im aufklappbaren Bereich «Coinbase-Herkunft». Jede Verteilungsgruppe zeigt ihre Anzahl und als Balken ihren Anteil an den bisher erreichten Coinbase-Transaktionsvorkommen. Die Gruppen sind aufsteigend nach Jahr bzw. erster Blockhöhe sortiert.

### 8.3 Pfadanalysen

Ermittle für jeden betrachteten Knoten einschliesslich Coinbase den kürzesten und längsten bekannten Abstammungspfad, exakte Pfadanzahlen insgesamt und je Ausgangs-Output, die Anzahl erreichender Ausgangsknoten und gemeinsame Vorfahren.

Ein Pfad besteht aus Ausgangsknoten und geordneter Kantenfolge. Die leere Folge zählt als eigener Pfad der Länge null. Unterschiedliche Ausgänge zählen getrennt. Auch jenseits des 64-Bit-Bereichs müssen exakte Anzahlen ohne Auflistung oder Speicherung sämtlicher Pfade möglich sein. Es gelten der [Vollständigkeitsstatus](#122-vollständigkeit-der-abstammungspfade-und-gesamtstatus) und die [Interpretation der Beträge](#84-interpretation-der-beträge).

### 8.4 Interpretation der Beträge

Output-Beträge sind anzeigbare Blockchain-Daten. Summen historischer Outputs oder Zahlungseingänge können dieselben Werte mehrfach enthalten und belegen weder unterschiedliche Bitcoins noch das heutige Guthaben. Auch Pfadanzahlen erlauben keine wirtschaftliche Zuordnung. Einzelnen Coinbase-Ursprüngen dürfen weder absolute noch prozentuale Beträge zugerechnet werden.

## 9. Einzelne Analyseläufe

Pro Sitzung sind unabhängige Läufe für gleiche oder andere Adressen möglich. «Analyse starten» heisst nach dem ersten Lauf «Neue Analyse starten». Ungültige Eingaben lassen die bisherige Analyse samt Adresse sichtbar. Bei sichtbaren Ergebnissen verlangen Klick und Enter nach gültiger Eingabe eine Bestätigung des Verlusts. Die Warnung zeigt bei einem Adresswechsel die bisherige und die neue Adresse. «Verwerfen und neu starten» ist die primäre Aktion im Warnungsdialog. «Abbrechen» und Escape erhalten den gesamten Stand. Erst beim tatsächlichen Start verwirft die App Graph, Auswahl und Ansichtsposition und zeigt den Aufbau ab Layer 0. Bei Fehler oder Abbruch zeigt sie den Zustand und die Teilergebnisse des gestarteten Laufs.

Die Anwendung führt keine Sammlung früherer Analysen und speichert Analysen beim Beenden nicht.

## 10. Blockchain-Stichtag und Reproduzierbarkeit

Beim Start speichert der Lauf den Startzeitpunkt als Altersbezugspunkt sowie Höhe und Hash des laut Quelle neuesten bestätigten Mainnet-Blocks. Nur bis einschliesslich dieses Blocks bestätigte Transaktionen zählen. Beim Blättern für Layer 0 neuere Treffer überspringen und ältere Seiten weiterlesen.

Beide Bezugspunkte bleiben beim Fortsetzen fest. Spätere Eingänge erfordern einen [neuen Lauf](#9-einzelne-analyseläufe). Die Anwendung setzt den Fortbestand des Stichtagsblocks voraus und prüft keine Reorganisationen.

## 11. Sonderfälle

Die Rückverfolgung umfasst auch folgende Bitcoin-Sonderfälle.

- Mehrere Inputs oder Outputs, auch bei Coinbase, mehrere Zahlungen an dieselbe Adresse, Adresswiederverwendung, Selbstzahlungen, Wechselgeld und CoinJoin.
- Legacy, SegWit, Taproot, gültige unbekannte Witness-Typen, Multisignatur, historische Pay-to-Public-Key-Outputs und Skripte ohne eindeutige Adresse.
- Gemeinsame Vorfahren, Ausgaben im selben Block, mehrfache TXIDs sowie unvollständige oder widersprüchliche Quelldaten.

Für alle Fälle gelten [dieselben Input-Regeln](#32-rückverfolgung-der-herkunft) und [Output-Details](#7-informationen-zu-einzelnen-knoten).

## 12. Fehlerbehandlung und Vollständigkeit

Unterscheide «Noch nicht untersucht», «Untersuchung läuft», «Erfolgreich untersucht», «Coinbase-Endpunkt erreicht», «Vorübergehend nicht abrufbar» und «Nicht eindeutig auflösbar».

Bei Fehler oder Abbruch bleiben ermittelte Daten erhalten. Fehlgeschlagene Schritte sind wiederholbar. Offene Inputs bleiben auch nach Untersuchung tieferer Layer sichtbar und erneut bearbeitbar. Fehlende Daten, Abfrage- oder Netzausfälle und offene Inputs gelten weder als Erfolg noch als Endpunkt.

Warnungen vor Datenverlust oder Datenweitergabe benennen die Auswirkung, den betroffenen Kontext und die bestätigende Aktion. Fehler erscheinen beim betroffenen Feld oder Arbeitsschritt. Dort wird, soweit möglich, der nächste Schritt zum Beheben oder Wiederholen gezeigt. Ein vom Nutzer ausgelöster Abbruch erscheint als Statusmeldung.

Ein Nicht-Coinbase-Knoten ist vollständig untersucht, wenn alle Inputs seiner Transaktion eindeutig als Kanten erfasst sind. Für Coinbase gilt das [Pfadende](#34-ende-eines-suchpfades).

### 12.1 Vollständigkeit der Adresshistorie

Ermittle die Historie zum [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) im Rahmen der Quelle vollständig und prüfe die Konsistenz. Jeder erneute Abruf beginnt einen [neuen Lauf](#9-einzelne-analyseläufe). Unterscheide laufende und unterbrochene Abrufe von drei Abdeckungsergebnissen.

- **Vollständig gemäss Datenquelle.** Die Quelle bietet eine vollständige Abfrage für den Umfang an. Sie wurde erfolgreich ohne erkennbare Lücken abgeschlossen.
- **Vollständigkeit nicht überprüfbar.** Lücken, Widersprüche oder Quellenbeschränkungen verhindern den Nachweis. Weise bekannte Einschränkungen aus.
- **Unabhängig anhand der Blockchain verifiziert.** Die Abdeckung ist unabhängig von der Quelle nachgewiesen.

Nur die erste oder dritte Einstufung erlaubt reguläre Rückverfolgung oder «Keine historischen Treffer». Scheitert der Stichtag, entfällt der Historienabruf. Eine leere Antwort allein genügt nicht. Bei widersprüchlichen Daten oder Abbruch bleiben geprüfte Outputs auswählbar und ein erneuter Abruf möglich. Für den Prototyp ist keine unabhängige Verifikation erforderlich.

### 12.2 Vollständigkeit der Abstammungspfade und Gesamtstatus

Weise die Pfadabdeckung für bekannte Ausgangsknoten separat aus. Sie ist vollständig, wenn alle erreichbaren Nicht-Coinbase-Knoten untersucht sind, keine offenen Referenzen bleiben und alle Pfade an Coinbase-Outputs enden. Eine vollständig leere Historie hat keine Pfade.

Der Gesamtabschluss erfordert zusätzlich [ausreichende Historienabdeckung](#121-vollständigkeit-der-adresshistorie). Einstufung und Quellenbeschränkungen bleiben sichtbar. Bis zum Abschluss sind sämtliche Statistiken als vorläufig zu kennzeichnen.

## 13. Performance und Benutzerfreundlichkeit

- Die Oberfläche bleibt bedienbar. «Abbrechen» ist während des gesamten Abrufs von Historie und Inputs verfügbar.
- Der Historienbalken startet bei 0 % ohne separate Anzeigen für Stichtag, Skriptstatistiken und Seiten. Er zeigt die bisher gefundenen Ausgangs-Outputs und ab bekannter Gesamtzahl den Anteil geladener Blocklisten. Seitenübergreifend zählt und lädt die App jede Blockliste nur einmal.
- Während der Untersuchung eines Layers oder Knotens bleibt der Fortschrittsbalken bis zum Abschluss oder Abbruch sichtbar und zählt jeden abgeschlossenen Input-Versuch bezogen auf die anfangs offenen Inputs. Bei bekannter Gesamtzahl startet er bei 0 %, sonst zeigt er nur die laufende Anzahl. Cache-Treffer zählen sofort ohne erneuten Abruf. Weise nach Fehler oder Abbruch noch offene bearbeitete Inputs aus. Scheitert eine Input-Liste, zählt ihre bekannte Anzahl als bearbeitet und offen. Bei unbekannter Anzahl den betroffenen Output separat ausweisen.
- Redundante Datenabfragen werden möglichst vermieden.
- Esplora lädt unabhängige Blocklisten der Adresshistorie und Vorgängerdaten eines Layer-Schritts mit bis zu drei gleichzeitigen Anfragen. Abrufe mit fachlichen Abhängigkeiten warten auf die benötigte Antwort.
- Electrum bündelt Abrufe für bis zu vier Historieneinträge beziehungsweise offene Inputs auf einer Verbindung. Ein Layer-Schritt verwendet pro Gruppe soweit möglich denselben Tip zur Höhenberechnung und prüft jeden Blockhash. Bei Abweichungen versucht die App den betreffenden Vorgänger einzeln erneut. Bereits verifizierte Outputs und bekannte Blockheader werden wiederverwendet. Lehnt der Server JSON-RPC-Batches ab, fragt die App einzeln ab.
- Jede Antwort mit HTTP 429 sowie eine Antwort mit HTTP 503 und gültigem [`Retry-After`](https://www.rfc-editor.org/rfc/rfc9110.html#name-retry-after) lösen eine Drosselung aus. Laufende Anfragen dürfen abschliessen. Wiederhole nur die betroffene Anfrage einmal nach der angegebenen Wartezeit (Sekunden oder HTTP-Datum). Bei 429 ohne gültige Angabe gelten zwei Sekunden. Die Wartezeit bleibt abbrechbar.
- Ab der Drosselung erfolgen weitere Abrufe desselben eingerichteten Anbieters seriell mit mindestens 500 ms Pause nach jeder Antwort. Erneute Drosselung kann die Pause verlängern. Fehlgeschlagene Abrufe bleiben offen. Endet die Seitennavigation mit 429 oder 503, folgen keine Blocklistenabrufe.
- Grosse Graphen bleiben navigierbar. Vereinfachte Darstellungen dürfen keine Beziehungen verlieren. Auch bei praktischen Grenzen öffentlicher Quellen darf die App Knoten oder Pfade weder wegen ihrer Anzahl noch ihrer Tiefe stillschweigend ausschliessen.

### 13.1 Anzeige der Systemzeitzone

Beim Start ermittelt die App die Systemzeitzone für Graph, Output-Details und Coinbase-Statistik. Blockdatum und Uhrzeit (`HH:MM`, 24 Stunden) berücksichtigen den jeweiligen Sommer- oder Winterzeitversatz. Die Einstellungen zeigen die Zone schreibgeschützt und kennzeichnen gegebenenfalls UTC als Ersatz bei fehlender Systemzone. Für Jahresgruppen gelten [UTC-Grenzen](#82-coinbase-herkunft).

## 14. Datenanbieter

Beim Programmstart ist «Direkte Verbindung» mit Blockstream (`https://blockstream.info/api/`) aktiv. Das Adressfeld ist leer. Der erste Online-Abruf für eine Analyse erfolgt erst nach Start und [Bestätigung](#15-datenschutz).

Unter «Einstellungen / API-Abrufe» stehen für die Sitzung drei Optionen zur Wahl.

- **Direkte Verbindung.** Blockstream oder ein eigener Anbieter im Internet oder LAN. Eine numerische private IP in der URL wird automatisch als LAN-Ziel verwendet.
- **Über Tor.** Blockstream oder ein eigener externer Anbieter über den konfigurierten SOCKS-Endpunkt. Für [zulässige Ziele](#141-adressen-und-routenbindung) und [Einrichtung](#142-tor-einrichten) gelten die folgenden Regeln.
- **Offline-Beispieldaten.** Die App verwendet lokale Beispieldaten und füllt das Adressfeld bei «Übernehmen» mit der Taproot-Beispieladresse. Eine [zweite Beispieladresse](../README.md#offline-ausprobieren) deckt die auffälligen Transaktionsmuster ab. Andere gültige Adressen haben im Beispiel keine überprüfbare Abdeckung.

«Eigener Anbieter» akzeptiert [Host und Port oder eine API-URL](../README.md#eigenen-datenanbieter-anbinden). Erst nach Freigabe prüft die App am angegebenen Ziel mit [server.version](https://electrum-protocol.readthedocs.io/en/latest/protocol-methods.html#server-version) auf Electrum 1.4. Ohne erfolgreiche Aushandlung prüft sie den Esplora-Stichtag unter `/` und bei fehlendem Endpunkt oder ungültiger Antwort unter `/api`. Ein expliziter URL-Pfad legt die Esplora-Basis fest. Die erkannte API bleibt für Historie und Layer gebunden.

Bei electrs prüft die App das Mainnet über den Genesis-Hash, die Historie über den Skriptstatus und die Blockpositionen über Merkle-Beweise zu den gelieferten Blockheadern. Für Vorgänger benötigt sie die ausführliche Transaktionsantwort von electrs mit Blockhash und Bestätigungen.

Bricht die Verbindung beim Lesen der Skripthistorie ab, erneuert die App beim Wiederaufbau das Skript-Abo und liest den Status und die Historie erneut ein.

«Übernehmen» validiert ohne Netzwerkzugriff. Fehler erscheinen im Dialog und lassen die bisherige Konfiguration bestehen. Letzte bestätigte eigene URL und SOCKS-Endpunkt bleiben beim Umschalten erhalten.

«Blockchain-Explorer» ist eine eigene Auswahl in den Einstellungen. mempool.space ist der Standard und der einzige angebotene Explorer. Die Auswahl gilt nach «Übernehmen» für [Explorer-Links](#62-interaktionsmöglichkeiten) der laufenden Programmsitzung, auch im bereits geöffneten Lauf.

### 14.1 Adressen und Routenbindung

Eigene API-URLs dürfen keine Zugangsdaten, Query oder Fragmente enthalten. Normalisiere IP-Literale einschliesslich IPv4-gemappter IPv6-Adressen. Privat bezeichnet IPv4 nach RFC 1918 oder IPv6-ULA (`fc00::/7`).

- Direkt gilt System-DNS für Namen. Numerische LAN-Ziele verwenden die angegebene IP ohne DNS.
- Tor akzeptiert als SOCKS-Endpunkt nur numerische Loopback- oder private IPv4-/IPv6-Adressen und Ports 1–65535. API-Namen gehen ausschliesslich an SOCKS. Interne Ziele wie Loopback, private IPs, `localhost` oder Namen unter `.local` sind ausgeschlossen. Für LAN-APIs auf die direkte Verbindung verweisen.
- Keine Umgebungsproxies, `NO_PROXY`-Ausnahmen, Weiterleitungen oder Ausweichrouten. HTTPS prüft Zertifikate und Zielnamen. Bei Fehlern den betroffenen Schritt anzeigen und Wiederholung auf derselben Route anbieten.

Stichtag, Historie, Layer und Wiederholungen verwenden Anbieter und Route des Laufs. Der Kopf zeigt diesen Anbieter und den ermittelten Stichtag. Anbieterwechsel auf derselben Route greifen erst beim nächsten Lauf. Gleichwertige Endpunktschreibweisen ändern die Route nicht.

Analyse und Tor-Prüfung schliessen sich bis zum tatsächlichen Auftragsende aus, auch nach Abbruchanforderung. Ein Wechsel von Modus, SOCKS- oder LAN-Endpunkt ist währenddessen und bei ausstehender Startbestätigung gesperrt. Nach einem Wechsel bleiben Graph und Auswahl sichtbar. Ignoriere verspätete Ergebnisse. Weitere Abrufe für einen alten Online-Graphen erfordern selbst nach A → B → A einen bestätigten neuen Lauf.

### 14.2 Tor einrichten

Bei «Über Tor» stehen die Felder «Tor SOCKS-Adresse (siehe README)» und «SOCKS-Port» unter den Angaben zum API-Anbieter. Die Feldbeschriftung verweist für die Einrichtung auf die [README](../README.md#tor-einbinden). Die App betreibt Tor nicht selbst und öffnet aus dem Dialog keine externen Links.

Ist der SOCKS-Endpunkt nachweislich unerreichbar, nennt die Meldung Adresse und Port. Bei der [manuellen Tor-Prüfung](#144-manuelle-tor-prüfung) erscheint diese Meldung in der [Statuszeile](#143-socks-status).

### 14.3 SOCKS-Status

Die feste Statuszeile am unteren Fensterrand zeigt links den aktuellen Zustand der Anwendung. Am rechten Rand steht eine runde LED mit gewölbter Linse, Lichtreflex und dunkler Fassung. Sie füllt die normale Zeilenhöhe bis auf einen schmalen Rand aus und hat einen Tooltip und einen zugänglichen Namen. Im Tor-Modus stehen links von der LED die zustandsabhängige Meldung und die passende Aktion. Die Anzeige bleibt ohne Graph und bei 500 × 360 Pixeln lesbar und erzeugt keine Hintergrundanfragen.

| Zustand | LED | Meldung | Aktion |
| --- | --- | --- | --- |
| Kein Tor-Modus aktiv | Grau | – | – |
| Noch keine Verbindung oder Prüfung | Gelb | Tor-Verbindung noch nicht geprüft | Jetzt prüfen |
| SOCKS-Verbindung wird aufgebaut | Gelb | SOCKS-Verbindung wird aufgebaut… | – |
| SOCKS erreichbar, Tor-Ausgang ungeprüft | Grün | SOCKS-Verbindung erreichbar · Tor-Ausgang nicht geprüft | Jetzt prüfen |
| Tor-Prüfung läuft | Gelb | Tor-Verbindung wird geprüft… | – (bei bestehender Sperre mit Zusatz «· Analyse gesperrt») |
| Tor-Ausgang bestätigt | Grün | Tor-Verbindung bestätigt | – |
| Tor-Prüfung fehlgeschlagen | Gelb | Tor-Prüfung fehlgeschlagen | Erneut prüfen |
| Tor-Ausgang nicht erkannt | Rot | Online-Analyse für diesen SOCKS-Endpunkt gesperrt | Erneut prüfen |
| Sperre, letzte Prüfung fehlgeschlagen | Rot | Online-Analyse für diesen SOCKS-Endpunkt gesperrt | Erneut prüfen (Details im LED-Tooltip) |
| SOCKS-Aufbau fehlgeschlagen | Rot | SOCKS Adresse:Port nicht erreichbar oder Verbindungsaufbau über SOCKS fehlgeschlagen | Erneut prüfen |
| SOCKS-Zustand nicht bestimmbar | Gelb | SOCKS-Zustand nicht bestimmbar | Erneut prüfen |

«Jetzt prüfen» und «Erneut prüfen» starten die manuelle Prüfung; bei grüner LED entfällt «Erneut prüfen». Bei bestätigtem Tor-Ausgang bleibt die Statuszeile daher ohne Aktion. Aktionen sind während eines laufenden Auftrags oder einer ausstehenden Startbestätigung deaktiviert. Lange Meldungen werden bei 500 × 360 Pixeln einzeilig gekürzt, wobei LED und Aktion sichtbar und bedienbar bleiben und der Volltext im Tooltip erscheint. Der Tooltip der LED nennt SOCKS-Endpunkt, Verbindungsbeobachtung und Prüfstatus.

Massgeblich ist folgende Rangfolge: Ein laufender Prüfauftrag färbt die LED gelb und geht einer bestehenden Sperre vor. Ohne laufenden Prüfauftrag hat eine Sperre Vorrang und färbt die LED rot. Andernfalls geht eine auffällige SOCKS-Beobachtung dem Prüfbefund vor: Fehlgeschlagener Aufbau färbt rot, laufender Aufbau und unbestimmter Zustand gelb. Bei geantworteter oder noch ungeprüfter SOCKS-Verbindung zeigt ein erfolgreicher Prüfbefund grün und eine fehlgeschlagene Prüfung gelb. Ein negativer Prüfbefund sperrt die Analyse und färbt die LED rot, auch wenn die SOCKS-Verbindung geantwortet hat. Die Meldung «SOCKS Adresse:Port nicht erreichbar» erscheint nur bei eindeutigem Befund eines unerreichbaren Proxys; andere Aufbaufehler wie TLS- oder Zielablehnung nennen «Verbindungsaufbau über SOCKS fehlgeschlagen». Für die Beobachtung gelten folgende Begriffe:

- «SOCKS-Verbindung noch nicht geprüft»: Noch kein Verbindungsversuch für diese Route abgeschlossen.
- «SOCKS-Verbindung wird aufgebaut»: Erster Versuch oder erneuter Aufbau nach Verbindungsfehler.
- «SOCKS-Verbindung erfolgreich»: HTTP-Antwort über SOCKS empfangen, auch bei HTTP-Fehler oder späterem Body-Timeout. Bei Electrum zählt der abgeschlossene Verbindungsaufbau einschliesslich eines allfälligen TLS-Handshakes.
- «Verbindungsaufbau über SOCKS fehlgeschlagen»: Eindeutiger Aufbaufehler, Ursache kann auch TLS sein.
- «SOCKS-Zustand nicht bestimmbar»: Fehler ohne eindeutig beobachtete Phase.

Pro paralleler Abrufgruppe zählt das Ergebnis jeder Anfrage nach ihrer möglichen Wiederholung. Am Gruppenende hat ein verbleibender eindeutiger Aufbaufehler Vorrang vor empfangenen Antworten. Bleiben alle Ergebnisse mehrdeutig, erscheint Gelb. Wird die Gruppe abgebrochen, bleibt der zuletzt veröffentlichte Zustand sichtbar. Einen unerreichbaren Proxy nur bei eindeutigem Befund melden.

### 14.4 Manuelle Tor-Prüfung

«Tor-Verbindung prüfen» steht unter «API-Abrufe» bei übernommenem Tor-Modus ohne unübernommene Netzwerkänderungen zur Verfügung. Ein Klick startet eine HTTPS-GET-Anfrage an `check.torproject.org/api/ip` über die [eingestellte Tor-Route](#141-adressen-und-routenbindung). Die Anfrage enthält keine Analysedaten. [Tor Check API](https://lists.torproject.org/mailman3/hyperkitty/list/tor-dev%40lists.torproject.org/message/X7TS4C3C4X2EGVEJJJ3XKT4JSMTLWANY/)

| Prüfstatus | Meldung | Wirkung auf die Online-Analyse |
| --- | --- | --- |
| Noch nicht gestartet | «Tor-Prüfung noch nicht ausgeführt» | Keine Sperre durch Tor Check |
| Laufend | «Tor-Prüfung läuft» | Es gilt die [gegenseitige Startsperre](#141-adressen-und-routenbindung) |
| `IsTor: true` | «Tor-Prüfung erfolgreich» | Hebt eine Sperre für diesen SOCKS-Endpunkt auf |
| `IsTor: false` | «Tor-Ausgang nicht erkannt» | Sperrt Start, erneuten Abruf und Fortsetzen über diesen SOCKS-Endpunkt |
| Timeout, HTTP-Fehler oder ungültige Antwort | «Tor-Prüfung fehlgeschlagen» | Bestehender Sperrstatus gilt weiter |

Nur ein boolesches Feld `IsTor` in einer erfolgreich gelesenen Antwort liefert einen positiven oder negativen Befund. Das Ergebnis beschreibt die einzelne Prüfanfrage. Die Prüfung ist freiwillig und ändert Modus und Anbieterwahl nicht. Sie lässt sich in den Einstellungen oder direkt über die [Statuszeile](#143-socks-status) starten, sofern kein Analyseauftrag läuft oder aussteht. Prüfergebnis und Analysesperre gelten getrennt pro [kanonischem SOCKS-Endpunkt](#141-adressen-und-routenbindung) für die Sitzung. Bei einer Sperre «Online-Analyse für diesen SOCKS-Endpunkt gesperrt» anzeigen und die Wiederholungsprüfung anbieten; Korrekturen sind über die Einstellungen erreichbar. Das gilt auch nach einem Prüffehler oder einem Wechsel zwischen Tor-Endpunkten und der Rückkehr zum selben Endpunkt. Beim Übernehmen von «Direkte Verbindung» oder Offline-Beispieldaten wird der Tor-Zustand samt Prüfergebnissen und Sperren verworfen; eine spätere Rückkehr zu Tor beginnt ungeprüft und ungesperrt. Bei direkter Verbindung und Offline-Beispieldaten verschwinden Prüfmeldung, Aktion und Sperrhinweis.

## 15. Datenschutz

Die Anwendung benötigt ausschliesslich öffentlich verfügbare Blockchain-Informationen.

Private Schlüssel, Seed-Phrasen oder andere vertrauliche Wallet-Informationen dürfen weder erforderlich sein noch abgefragt werden.

Vor der ersten Datenübermittlung an den [eingestellten Anbieter](#14-datenanbieter) erscheint pro Verbindungsart ein Hinweis. Er nennt den Anbieter und erklärt, dass ihm die abgefragten Adressen und Transaktions-IDs sowie bei direkter Verbindung die IP-Adresse bekannt werden können. Der Hinweis zeigt die API-Basis-URL und die gewählte Verbindungsart. Seine Bestätigung gilt je Endpunkt und Verbindungsart für die Sitzung. Bei einem Neustart mit sichtbaren Ergebnissen folgt er der Verlustwarnung. Bis zur Bestätigung bleibt die Analyse erhalten. Offline entfällt der Hinweis.

Jede Aktivierung eines Explorer-Links öffnet in allen Verbindungsarten den modalen Dialog «Externen Link öffnen», unabhängig davon, wann der Graph geladen wurde. Er zeigt die Zieladresse und nennt die aufgerufenen Transaktions- oder Blockdaten. Die Netzwerkeinstellungen des Browsers gelten für den Aufruf, und die Website kann die IP-Adresse des Browsers erfahren.

Erst «Im Browser öffnen» übergibt die angezeigte URL einmal an den Standardbrowser. «Abbrechen» und Escape schliessen den Dialog ohne Übergabe. Die App ruft das Ziel zur Vorbereitung nicht ab. [Tor Project zu Browsereinstellungen](https://support.torproject.org/about-tor/using-and-sharing/torifying/)

Die bereits ermittelten Daten des aktuellen Laufs bleiben auch ohne Netzwerkverbindung untersuchbar. Für Schritte, die zusätzliche Daten benötigen, gelten die [Regeln zur Fehlerbehandlung](#12-fehlerbehandlung-und-vollständigkeit).

## 16. Nicht Bestandteil der Anwendung

Die erste Version schliesst folgende Funktionen aus. Für Abstammung, Stichtag und Bedienung gelten zusätzlich die Grenzen aus [Abschnitt 3](#3-fachliche-rückverfolgungslogik), [Abschnitt 10](#10-blockchain-stichtag-und-reproduzierbarkeit) und [Abschnitt 5](#5-ablauf-einer-analyse).

- Ordinal Theory, FIFO, LIFO, proportionale Verteilung, Taint-Analysen und Risikobewertungen von Bitcoins oder Adressen.
- Annahmen über Besitzer oder Wallet-Zusammengehörigkeit, Identifizierung, Wallet-Clustering und heuristische Wechselgelderkennung einzelner Outputs.
- Erstellen, Signieren oder Übermitteln von Transaktionen sowie Verwaltung privater Schlüssel.
