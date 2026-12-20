# Bitcoin Genealogy Explorer – Fachliche Anforderungsspezifikation

## 1. Ziel der Anwendung

Die native Linux-Desktop-App macht die Abstammung der Zahlungseingänge einer Bitcoin-Mainnet-Adresse bis zu sämtlichen erreichbaren Coinbase-Transaktionen als interaktiven gerichteten Graphen nachvollziehbar. Jede dargestellte Beziehung muss anhand der Blockchain überprüfbar sein.

## 2. Grundlegende Anforderungen

Die erste Version nutzt für Online-Analysen eine [Esplora-API](#14-datenanbieter). Massgeblich sind der [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit), die [vollständige Input-Rückverfolgung](#32-rückverfolgung-der-herkunft) und die [schrittweise Bedienung ohne feste Tiefengrenze](#5-ablauf-einer-analyse). Eine Wallet-Verbindung ist nicht erforderlich.

## 3. Fachliche Rückverfolgungslogik

### 3.1 Ausgangspunkt der Analyse

Der Benutzer gibt eine gültige Bitcoin-Mainnet-Adresse ein. Auch formal gültige Mainnet-Witness-Adressen mit unbekanntem Skripttyp werden anhand ihres exakten Ausgabeskripts untersucht. Ungültige Adressen, Adressen anderer Netze und Einschränkungen der Datenquelle werden unterschieden.

Layer 0 enthält jeden historischen, am [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) bestätigten Output mit exakt diesem Skript, auch mehrere derselben Transaktion und bereits ausgegebene Outputs. Reine Input-Treffer begründen keinen Ausgangspunkt. Für die Abdeckung gilt [Abschnitt 12.1](#121-vollständigkeit-der-adresshistorie).

### 3.2 Rückverfolgung der Herkunft

Für jeden Nicht-Coinbase-Output folgt die Anwendung allen Inputs seiner erzeugenden Transaktion zu den konkreten Vorgänger-Outputs, auch zu früheren Transaktionen desselben Blocks. Betrag, Alter, Skripttyp und vermutete wirtschaftliche Bedeutung dürfen keinen Input ausschliessen. Das [Abschlusskriterium](#122-vollständigkeit-der-abstammungspfade-und-gesamtstatus) gilt für alle erreichbaren Pfade.

### 3.3 Vollständige Abstammung statt Satoshi-Zuordnung

Bitcoin ordnet Inputs innerhalb einer Transaktion nicht verbindlich einzelnen Outputs zu. Bei Inputs A (0.6 BTC) und B (0.4 BTC), Outputs X (0.5 BTC) und Y (0.49 BTC) und 0.01 BTC Gebühren verfolgt die Anwendung für X sowohl A als auch B vollständig zurück. Sie weist X keinen Anteil aus A oder B zu.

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
3. Pro Anforderung genau einen Layer untersuchen, Knoten und Kanten ergänzen, Coinbase-Endpunkte markieren und Statistiken aktualisieren. Es gibt keine feste Tiefengrenze. Ein Layer ist vollständig verarbeitet, wenn alle zu untersuchenden Knoten erfolgreich verarbeitet sind.

Auch während eines Input-Abrufs sind Abbruch und Fortsetzung im selben Lauf möglich. Beim Fortsetzen nur offene Inputs untersuchen. Nachträglich aufgelöste Referenzen erfordern eine Neuberechnung von Layern und Pfadstatistiken.

## 6. Graphische Darstellung

Der gerichtete Graph steht im Zentrum der Oberfläche. Ordne die Ausgangsknoten möglichst oben und die weiteren [Layer](#44-layer) nach unten an.

### 6.1 Visuelle Unterscheidung

Ausgangsknoten, Zwischenknoten und Coinbase-Endpunkte, Auswahl, [Untersuchungsstatus](#12-fehlerbehandlung-und-vollständigkeit) und offene Input-Referenzen müssen auch bei mehreren gleichzeitigen Eigenschaften eindeutig unterscheidbar sein.

Beschrifte Knoten mit verkürzter Adresse oder ersatzweise dem Ausgabeskript. Neben dem Output-Index stehen [lokales Datum und Uhrzeit](#131-anzeige-der-systemzeitzone) des bestätigenden Blocks oder «Zeit unbekannt». Bei höherem Zoom erscheinen BTC-Betrag des Outputs und Blockhöhe. Eine Markierung zeigt den Untersuchungszustand, die [Details](#7-informationen-zu-einzelnen-knoten) dessen Bezeichnung.

Ab Zoom 0,9 zeigt ein neutrales Symbol neben der Blockhöhe das sichtbare [Transaktionsmuster](#72-klassifikation-von-transaktionsmustern). Die zugängliche Knotenbeschreibung nennt das Muster unabhängig vom Zoom. Knotengrösse und Position bleiben erhalten.

Bei ausreichendem Zoom steht «Inputs» unter Nicht-Coinbase-Knoten neben den ausgehenden Pfeilen. Schon vor dem nächsten Schritt zählt die Anzeige ohne Zusatzabruf alle [Input-Referenzen](#42-kanten), auch offene und solche zu geladenen Outputs. Die Zahl neuer Knoten hängt von Auflösung und [Layer-Zuordnung](#44-layer) ab.

Eine zuschaltbare Ansicht kennzeichnet benachbarte Outputs desselben historischen Transaktionsvorkommens innerhalb eines Layers durch einen gemeinsamen Rahmen mit verkürzter TXID. Jeder Output bleibt einzeln auswählbar. Die Gruppierung ist anfangs aus. Umschalten erhält die Positionen.

### 6.2 Interaktionsmöglichkeiten

Der Graph lässt sich stufenlos zoomen und frei verschieben. Die Auswahl eines Knotens öffnet seine [Details](#7-informationen-zu-einzelnen-knoten). Beim Einpassen bleiben die schwebenden Bedienelemente frei.

Die Lupe neben «Statistik» öffnet ein an der Lupe ausgerichtetes, der verfügbaren Breite angepasstes Suchfeld mit Fokus. Die Suche vergleicht vollständige Mainnet-Adressen anhand des Ausgabeskripts und vollständige TXIDs in Anzeigereihenfolge. Sie aktualisiert bei Eingabe und Graphänderungen alle Treffer einzeln mit Output-Index, Blockhöhe, Transaktionsposition und Block-Hash als Kurzinfo. Enter wählt einen einzelnen Treffer, Escape schliesst die Suche. Die Auswahl zentriert den Treffer bei gleicher Zoomstufe.

Rechts unten im sichtbaren Graphenausschnitt schweben Schaltflächen für die Minimap sowie zum Verkleinern, Vergrössern und Einpassen des gesamten Graphen. Die Schaltflächen zeigen Symbole und haben zugängliche Namen sowie Kurzinfos.

Links unten im Graphenausschnitt schwebt die Symbolschaltfläche «Nach Transaktion gruppieren». Sie bleibt im geladenen Graphen sichtbar und ist ausgegraut, solange kein sichtbarer Layer benachbarte Outputs desselben Transaktionsvorkommens enthält. Eine Kurzinfo erläutert den deaktivierten Zustand.

Die Minimap ist beim Programmstart eingeschaltet und erscheint, sobald ein Graph sichtbar ist. Der Schalter «Minimap anzeigen» blendet sie ein oder aus und behält die Einstellung für die laufende Programmsitzung bei. Die Minimap zeigt die sichtbaren Layer in vereinfachter Form und markiert den aktuellen Ausschnitt mit einem Rahmen. Ein Klick zentriert die entsprechende Stelle bei gleicher Zoomstufe und erhält die Knotenauswahl.

Unter «Transaktion und Block» öffnen getrennte Links erst bei Aktivierung das gewählte Vorkommen und seinen Block im [eingestellten Explorer](#14-datenanbieter). Ist eine doppelte TXID dort mehrdeutig, biete nur den eindeutig zugehörigen Block an. Fehlt auch dieser, zeige die Einschränkung. Offline-Beispiele erhalten einen Hinweis.

Filter dürfen ausschliesslich die Darstellung beeinflussen und nicht die zugrunde liegenden Abstammungsbeziehungen verändern.

Über «Layer filtern» in der Graph-Werkzeugleiste lassen sich einzelne Layer ausblenden und mit «Alle Layer anzeigen» wieder einblenden. Sichtbare Knoten behalten ihre Position. Eine Kante ist nur sichtbar, wenn beide Endpunkte sichtbar sind. Neue Layer eines laufenden Graphen sind zunächst sichtbar. Die Graphsuche umfasst alle geladenen Outputs und blendet bei der Auswahl eines ausgeblendeten Treffers dessen Layer ein. Der Filter öffnet neben der Suche. Neue Läufe starten mit allen Layern sichtbar.

Der Schalter «Gemeinsame Vorfahren hervorheben» in der Graph-Werkzeugleiste hellt den Hintergrund sichtbarer Outputs auf, die von mindestens zwei verschiedenen Ausgangs-Outputs erreichbar sind. Knotenrolle, Untersuchungsstatus und Auswahl bleiben erkennbar. Solange der Schalter aktiv ist, berücksichtigt die Ansicht auch neu ermittelte gemeinsame Vorfahren. Ein neuer Lauf beginnt mit ausgeschalteter Hervorhebung. Der Schalter neben dem Filter meldet seinen Zustand. Die Markierung bleibt auch ohne Beschriftung sichtbar und gehört zum zugänglichen Knotennamen.

Beim Hinzufügen neuer Layer soll die bisherige Anordnung des Graphen möglichst stabil bleiben.

## 7. Informationen zu einzelnen Knoten

Die Details erscheinen neben dem Graphen (bis 400 logische Pixel breit) oder bei wenig Platz als Dialog. Zeige verfügbare Daten und kennzeichne mögliche Erklärungen gemäss [Abschnitt 7.2](#72-klassifikation-von-transaktionsmustern) als solche. Bitcoin-Adresse, TXID, Ausgabeskript (Hex) und Block-Hash lassen sich jeweils vollständig kopieren.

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

Die Engine klassifiziert vollständige Transaktionen unabhängig von Netzwerk und Oberfläche nach den [Klassifikationsregeln](TRANSACTION_PATTERNS.md#3-klassifikationsalgorithmus). Die Datenversorgung übernimmt das optionale Muster bei der Adresshistorie und bei der Auflösung von Vorgänger-Outputs aus vollständigen Transaktionsdaten ohne zusätzliche Abfragen. Geschwister-Outputs desselben historischen Transaktionsvorkommens verwenden das Muster gemeinsam. Der Graph zeigt das sichtbare Muster gemäss [Abschnitt 6.1](#61-visuelle-unterscheidung). Anteile werden exakt ganzzahlig verglichen. Unter mehreren passenden Betragsgruppen entscheidet zuerst die Gruppengrösse, dann die Zahl unterschiedlicher Skripte und zuletzt der kleinste Satoshi-Betrag.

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

Pro Sitzung sind unabhängige Läufe für gleiche oder andere Adressen möglich. «Analyse starten» heisst nach dem ersten Lauf «Neue Analyse starten». Bei sichtbaren Ergebnissen verlangt die App nach gültiger Eingabe eine Bestätigung des Verlusts. Die Warnung hebt «Verwerfen und neu starten» rot hervor. «Abbrechen» erhält den gesamten Stand. Erst beim tatsächlichen Start verwirft die App Graph, Auswahl und Ansichtsposition und zeigt den Aufbau ab Layer 0. Bei Fehler oder Abbruch zeigt sie den Zustand und die Teilergebnisse des gestarteten Laufs.

Die Anwendung führt keine Sammlung früherer Analysen und speichert Analysen beim Beenden nicht.

## 10. Blockchain-Stichtag und Reproduzierbarkeit

Beim Start speichert der Lauf den Startzeitpunkt als Altersbezugspunkt sowie Höhe und Hash des laut Quelle neuesten bestätigten Mainnet-Blocks. Nur bis einschliesslich dieses Blocks bestätigte Transaktionen zählen. Beim Blättern für Layer 0 neuere Treffer überspringen und ältere Seiten weiterlesen.

Beide Bezugspunkte bleiben beim Fortsetzen fest. Spätere Eingänge erfordern einen [neuen Lauf](#9-einzelne-analyseläufe). Die Anwendung setzt den Fortbestand des Stichtagsblocks voraus und prüft keine Reorganisationen.

## 11. Sonderfälle

Für die Abnahme gelten insbesondere folgende Bitcoin-Sonderfälle.

- Mehrere Inputs oder Outputs, auch bei Coinbase, mehrere Zahlungen an dieselbe Adresse, Adresswiederverwendung, Selbstzahlungen, Wechselgeld und CoinJoin.
- Legacy, SegWit, Taproot, gültige unbekannte Witness-Typen, Multisignatur, historische Pay-to-Public-Key-Outputs und Skripte ohne eindeutige Adresse.
- Gemeinsame Vorfahren, Ausgaben im selben Block, mehrfache TXIDs sowie unvollständige oder widersprüchliche Quelldaten.

Für alle Fälle gelten [dieselben Input-Regeln](#32-rückverfolgung-der-herkunft) und [Output-Details](#7-informationen-zu-einzelnen-knoten).

## 12. Fehlerbehandlung und Vollständigkeit

Unterscheide «Noch nicht untersucht», «Untersuchung läuft», «Erfolgreich untersucht», «Coinbase-Endpunkt erreicht», «Vorübergehend nicht abrufbar» und «Nicht eindeutig auflösbar».

Bei Fehler oder Abbruch bleiben ermittelte Daten erhalten. Fehlgeschlagene Schritte sind wiederholbar. Offene Inputs bleiben auch nach Untersuchung tieferer Layer sichtbar und erneut bearbeitbar. Fehlende Daten, Abfrage- oder Netzausfälle und offene Inputs gelten weder als Erfolg noch als Endpunkt.

Ein Nicht-Coinbase-Knoten ist vollständig untersucht, wenn alle Inputs seiner Transaktion eindeutig als Kanten erfasst sind. Für Coinbase gilt das [Pfadende](#34-ende-eines-suchpfades).

### 12.1 Vollständigkeit der Adresshistorie

Ermittle die Historie zum [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) im Rahmen der Quelle vollständig und prüfe die Konsistenz. Jeder erneute Abruf beginnt einen [neuen Lauf](#9-einzelne-analyseläufe). Unterscheide laufende und unterbrochene Abrufe von drei Abdeckungsergebnissen.

- **Vollständig gemäss Datenquelle.** Die Quelle bietet eine vollständige Abfrage für den Umfang an. Sie wurde erfolgreich ohne erkennbare Lücken abgeschlossen.
- **Vollständigkeit nicht überprüfbar.** Lücken, Widersprüche oder Quellenbeschränkungen verhindern den Nachweis. Weise bekannte Einschränkungen aus.
- **Unabhängig anhand der Blockchain verifiziert.** Die Abdeckung ist unabhängig von der Quelle nachgewiesen.

Nur die erste oder dritte Einstufung erlaubt reguläre Rückverfolgung oder «Keine historischen Treffer». Eine leere Antwort allein genügt nicht. Für den Prototyp ist keine unabhängige Verifikation erforderlich.

### 12.2 Vollständigkeit der Abstammungspfade und Gesamtstatus

Weise die Pfadabdeckung für bekannte Ausgangsknoten separat aus. Sie ist vollständig, wenn alle erreichbaren Nicht-Coinbase-Knoten untersucht sind, keine offenen Referenzen bleiben und alle Pfade an Coinbase-Outputs enden. Eine vollständig leere Historie hat keine Pfade.

Der Gesamtabschluss erfordert zusätzlich [ausreichende Historienabdeckung](#121-vollständigkeit-der-adresshistorie). Einstufung und Quellenbeschränkungen bleiben sichtbar. Bis zum Abschluss sind sämtliche Statistiken als vorläufig zu kennzeichnen.

## 13. Performance und Benutzerfreundlichkeit

- Die Oberfläche bleibt bedienbar. «Abbrechen» ist während des gesamten Historien- und Layer-Abrufs verfügbar.
- Der Historienbalken startet bei 0 % ohne separate Anzeigen für Stichtag, Skriptstatistiken und Seiten. Er zeigt die bisher gefundenen Ausgangs-Outputs und ab bekannter Gesamtzahl den Anteil geladener Blocklisten.
- Der Layer-Balken zählt jeden Input-Versuch bezogen auf die anfangs offenen Inputs. Bei bekannter Gesamtzahl startet er bei 0 %, sonst zeigt er nur die laufende Anzahl. Cache-Treffer zählen sofort ohne erneuten Abruf. Weise nach Fehler oder Abbruch noch offene bearbeitete Inputs aus. Scheitert eine Input-Liste, zählt ihre bekannte Anzahl als bearbeitet und offen. Bei unbekannter Anzahl den betroffenen Output separat ausweisen.
- Redundante Datenabfragen werden möglichst vermieden.
- Esplora lädt unabhängige Blocklisten der Adresshistorie und Vorgängerdaten eines Layer-Schritts mit bis zu drei gleichzeitigen Anfragen. Abrufe mit fachlichen Abhängigkeiten warten auf die benötigte Antwort.
- Jede Antwort mit HTTP 429 sowie eine Antwort mit HTTP 503 und gültigem [`Retry-After`](https://www.rfc-editor.org/rfc/rfc9110.html#name-retry-after) lösen eine Drosselung aus. Laufende Anfragen dürfen abschliessen. Wiederhole nur die betroffene Anfrage einmal nach der angegebenen Wartezeit (Sekunden oder HTTP-Datum). Bei 429 ohne gültige Angabe gelten zwei Sekunden. Die Wartezeit bleibt abbrechbar.
- Ab der Drosselung erfolgen weitere Abrufe desselben eingerichteten Anbieters seriell mit mindestens 500 ms Pause nach jeder Antwort. Erneute Drosselung kann die Pause verlängern. Fehlgeschlagene Abrufe bleiben offen. Endet die Seitennavigation mit 429 oder 503, folgen keine Blocklistenabrufe.
- Grosse Graphen bleiben navigierbar. Vereinfachte Darstellungen dürfen keine Beziehungen verlieren. Auch bei praktischen Grenzen öffentlicher Quellen darf die App Knoten oder Pfade weder wegen ihrer Anzahl noch ihrer Tiefe stillschweigend ausschliessen.

### 13.1 Anzeige der Systemzeitzone

Beim Start ermittelt die App die Systemzeitzone für Graph, Output-Details und Coinbase-Statistik. Blockdatum und Uhrzeit (`HH:MM`, 24 Stunden) berücksichtigen den jeweiligen Sommer- oder Winterzeitversatz. Die Einstellungen zeigen die Zone schreibgeschützt und kennzeichnen gegebenenfalls UTC als Ersatz bei fehlender Systemzone. Für Jahresgruppen gelten [UTC-Grenzen](#82-coinbase-herkunft).

## 14. Datenanbieter

Beim Programmstart ist «Direkte Verbindung» mit Blockstream (`https://blockstream.info/api/`) aktiv. Das Adressfeld ist leer. Der erste Online-Abruf für eine Analyse erfolgt erst nach Start und [Bestätigung](#15-datenschutz).

Unter «Einstellungen / API-Abrufe» stehen für die Sitzung drei Optionen zur Wahl.

- **Direkte Verbindung.** Blockstream oder eine eigene HTTP(S)-Esplora-URL im Internet oder LAN. Eine numerische private IP in der URL wird automatisch als LAN-Ziel verwendet.
- **Über Tor.** Blockstream oder eine eigene externe HTTP(S)-Esplora-URL über den konfigurierten SOCKS-Endpunkt. Für [zulässige Ziele](#141-adressen-und-routenbindung) und [Einrichtung](#142-tor-einrichten) gelten die folgenden Regeln.
- **Offline-Beispieldaten.** Die App verwendet lokale Beispieldaten und füllt das Adressfeld bei «Übernehmen» mit der Taproot-Beispieladresse. Die Adresse `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4` kann manuell für Musterbeispiele eingegeben werden. Andere gültige Adressen haben im Beispiel keine überprüfbare Abdeckung.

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

Bei «Über Tor» stehen die Felder «SOCKS-Adresse» und «SOCKS-Port» unter den Angaben zum API-Anbieter. «Tor einrichten» klappt die Hilfe auf. Der Dienst wird separat betrieben.

- **Lokaler Dienst.** Das Paket `tor` gemäss der Anleitung für die Linux-Distribution installieren, den Dienst starten und den SOCKS-Port prüfen. Die Vorgabe ist `127.0.0.1:9050`. Der Installationslink nutzt die [Browser-Aktion](#15-datenschutz). [Tor Project zur Installation](https://support.torproject.org/little-t-tor/getting-started/installing/)
- **Tor Browser.** Den Browser geöffnet und mit Tor verbunden halten. Unter «Einstellungen → Verbindung → Tor-Protokoll anzeigen» den TCP-SOCKS-Endpunkt ablesen, falls vorhanden. Ein Unix-Socket genügt dieser Version nicht. [Tor-Protokoll](https://support.torproject.org/tor-browser/encountering-issues/troubleshooting/) · [Tor-Browser-Konfiguration](https://archives.seul.org/or/commits/Nov-2024/msg00125.html)
- **Dienst im LAN.** IP und Port beim Betreiber erfragen. Der SOCKS-Port muss für diesen Rechner über ein vertrauenswürdiges Netz oder VPN erreichbar sein. Die Strecke zum Proxy liegt ausserhalb des Tor-Netzes und SOCKS verschlüsselt sie nicht selbst. Zieladressen und bei HTTP auch Inhalte können dort sichtbar sein. Den Port nur für berechtigte Rechner freigeben. [Tor-Handbuch zu `SocksPort` und `SocksPolicy`](https://manpages.debian.org/unstable/tor/torrc.5.en.html)

Ist der SOCKS-Endpunkt nachweislich unerreichbar, nennt die Fehlermeldung Adresse und Port und bietet «Einstellungen öffnen» an. Der Hinweis verweist bei Loopback auf den laufenden Dienst und im LAN zusätzlich auf Erreichbarkeit und Zugriffsfreigabe.

### 14.3 SOCKS-Status

Die feste Statuszeile am unteren Fensterrand zeigt ganz rechts eine runde SOCKS-LED mit gewölbter Linse, Lichtreflex und dunkler Fassung. Sie füllt die normale Zeilenhöhe bis auf einen schmalen Rand aus und hat einen Tooltip und einen zugänglichen Namen. Im Tor-Modus steht daneben die separate Meldung zur manuellen Prüfung und bei Bedarf der Sperrhinweis. Die Anzeige bleibt ohne Graph und bei 500 × 360 Pixeln lesbar und erzeugt keine Hintergrundanfragen.

| LED | Meldung | Beobachtung |
| --- | --- | --- |
| Grau | Tor ausgeschaltet | Kein Tor-Modus aktiv |
| Gelb | SOCKS-Verbindung noch nicht geprüft | Noch kein Verbindungsversuch für diese Route abgeschlossen |
| Gelb | SOCKS-Verbindung wird aufgebaut | Erster Versuch oder erneuter Aufbau nach Verbindungsfehler |
| Grün | SOCKS-Verbindung erfolgreich | HTTP-Antwort über SOCKS empfangen, auch bei HTTP-Fehler oder späterem Body-Timeout |
| Rot | Verbindungsaufbau über SOCKS fehlgeschlagen | Eindeutiger Aufbaufehler, Ursache kann auch TLS sein |
| Gelb | SOCKS-Zustand nicht bestimmbar | Fehler ohne eindeutig beobachtete Phase |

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

Nur ein boolesches Feld `IsTor` in einer erfolgreich gelesenen Antwort liefert einen positiven oder negativen Befund. Das Ergebnis beschreibt die einzelne Prüfanfrage. Die Prüfung ist freiwillig und ändert Modus und Anbieterwahl nicht. Prüfergebnis und Analysesperre gelten getrennt pro [kanonischem SOCKS-Endpunkt](#141-adressen-und-routenbindung) für die Sitzung. Bei einer Sperre zusätzlich «Online-Analyse für diesen SOCKS-Endpunkt gesperrt» anzeigen und Korrektur oder Wiederholungsprüfung anbieten. Das gilt auch nach einem Prüffehler, Anbieterwechsel oder Rückkehr zum selben Endpunkt. Ein bisher ungeprüfter Endpunkt ist ungesperrt. Bei direkter Verbindung und Offline-Beispieldaten verschwinden Prüfmeldung und Sperrhinweis.

## 15. Datenschutz

Die Anwendung benötigt ausschliesslich öffentlich verfügbare Blockchain-Informationen.

Private Schlüssel, Seed-Phrasen oder andere vertrauliche Wallet-Informationen dürfen weder erforderlich sein noch abgefragt werden.

Vor der ersten Datenübermittlung an den [eingestellten Anbieter](#14-datenanbieter) erscheint pro Verbindungsart ein Hinweis. Er nennt den Anbieter und erklärt, dass ihm die abgefragten Adressen und Transaktions-IDs sowie bei direkter Verbindung die IP-Adresse bekannt werden können. Der Hinweis zeigt die API-Basis-URL. Seine Bestätigung gilt je Endpunkt und Verbindungsart für die Sitzung. Bei einem Neustart mit sichtbaren Ergebnissen folgt er der Verlustwarnung. Bis zur Bestätigung bleibt die Analyse erhalten. Offline entfällt der Hinweis.

Die aktuell übernommene Verbindungsart bestimmt den Warnhinweis für Explorer- und Tor-Installationslinks. Der Standardbrowser verwendet seine eigenen Netzwerkeinstellungen.

- Ohne aktiven Tor-Modus öffnet die erste Aktivierung das Ziel im Standardbrowser.
- Im Tor-Modus öffnet jede erste Aktivierung den modalen Dialog «Externen Link öffnen», unabhängig davon, wann der Graph geladen wurde. Er zeigt den konkreten Link und erklärt, dass die Netzwerkeinstellungen des Browsers gelten und die Website die IP-Adresse des Browsers erfahren kann. Bei Explorer-Links nennt er zusätzlich die aufgerufenen Transaktions- oder Blockdaten.
- Bei aktivem Tor übergibt erst die Aktivierung des Links im Dialog die URL einmal an den Browser. «Abbrechen» und Escape schliessen den Dialog ohne Übergabe. Die App ruft das Ziel zur Vorbereitung nicht ab. [Tor Project zu Browsereinstellungen](https://support.torproject.org/about-tor/using-and-sharing/torifying/)

Die bereits ermittelten Daten des aktuellen Laufs bleiben auch ohne Netzwerkverbindung untersuchbar. Für Schritte, die zusätzliche Daten benötigen, gelten die [Regeln zur Fehlerbehandlung](#12-fehlerbehandlung-und-vollständigkeit).

## 16. Nicht Bestandteil der Anwendung

Die erste Version schliesst folgende Funktionen aus. Für Abstammung, Stichtag und Bedienung gelten zusätzlich die Grenzen aus [Abschnitt 3](#3-fachliche-rückverfolgungslogik), [Abschnitt 10](#10-blockchain-stichtag-und-reproduzierbarkeit) und [Abschnitt 5](#5-ablauf-einer-analyse).

- Ordinal Theory, FIFO, LIFO, proportionale Verteilung, Taint-Analysen und Risikobewertungen von Bitcoins oder Adressen.
- Annahmen über Besitzer oder Wallet-Zusammengehörigkeit, Identifizierung, Wallet-Clustering und heuristische Wechselgelderkennung einzelner Outputs.
- Erstellen, Signieren oder Übermitteln von Transaktionen sowie Verwaltung privater Schlüssel.

## 17. Fachliche Abnahmekriterien

Alle fachlichen Regeln sind verbindlich. Die folgenden Fälle konkretisieren die Abnahme. Prüfe auch die [Sonderfälle](#11-sonderfälle).

| Testfall | Erwartetes Verhalten |
|---|---|
| 5 Inputs und 5 gleich hohe Outputs an 5 verschiedene Skripte | Betragsgleiche Outputs haben Vorrang vor Aufteilung. |
| 2 Inputs, 2 positive Outputs und ein OP_RETURN-Output | Standardzahlung mit sichtbarem Merkmal Datenausgabe. |
| 10 Inputs und 30 relevante Outputs mit unterschiedlichen Beträgen | Sammelzahlung. |
| Ungültige Zeichenfolge, gültige Testnet-Adresse und gültige unbekannte Mainnet-Witness-Adresse im Offline-Modus | Nur die dritte Eingabe erreicht die Datenquelle. Die Meldungen unterscheiden Formatfehler, falsches Netz und fehlende Abdeckung. |
| Leere Historienseite bei einem laut Skriptstatistik bestätigten Treffer | Die App meldet «Vollständigkeit der Historie nicht überprüfbar», sperrt die Rückverfolgung und bietet einen erneuten Abruf an. |
| Abbruch beim Laden von Layer 0 | Geprüfte Outputs bleiben auswählbar, Rückverfolgung gesperrt. Scheitert bereits der Stichtag, Grund anzeigen und keine Historie abfragen. |
| Zwei Historienseiten mit Treffern in den Blöcken A und B bzw. B und C | Der [Fortschritt](#13-performance-und-benutzerfreundlichkeit) zählt drei Blocklisten. Für B erfolgt ein Abruf. |
| Drei parallele Anfragen, zwei Erfolge und einmal HTTP 429 ohne `Retry-After` | Die vierte Anfrage wiederholt nach frühestens zwei Sekunden nur den gedrosselten Abruf. Beide Erfolge bleiben erhalten. |
| Erster Layer-Schritt im Offline-Referenzgraph | Bei zwei Outputs mit je zwei Inputs zählt der [Fortschritt](#13-performance-und-benutzerfreundlichkeit) vier Versuche. Der Balken verschwindet nach Abschluss oder Abbruch. |
| Gemäss Quelle vollständige Historie mit abgeschlossenen Pfaden | Beide Vollständigkeitsangaben sind sichtbar. Im Prototyp ist der Abschluss mit ausgewiesenen Quelleneinschränkungen auch ohne unabhängige Verifikation möglich |
| Unabhängig verifizierte Historie bei offenen Abstammungspfaden | Die Verifikation ist sichtbar. Die Pfade und die Analyse bleiben unvollständig |
| Zwei Ausgangs-Outputs über 30’000 und 20’000 Satoshis, der erste nachweislich ausgegeben, der zweite verfügbar | Vor dem ersten Layer-Schritt zeigt die [Statistik](#81-allgemeine-kennzahlen) «Teilweise ausgegeben», eine Ausgabe, 0.0005 BTC historische Eingänge und 0.0002 BTC noch verfügbar. |
| Ausgabe nach dem Stichtag oder unvollständige Historie | Spätere Ausgaben werden für diesen Lauf ignoriert. Bei unvollständiger Historie bleiben belegte Ausgaben sichtbar und nicht belegte Ausgaben unbekannt. |
| 26 bestätigte Transaktionen an dieselbe Adresse auf zwei Seiten, davon eine Transaktion mit zwei passenden Outputs | Layer 0 enthält 27 Knoten aus 26 Transaktionen. |
| Eine Transaktion mit drei Inputs, davon einer mehrdeutig | Für den betroffenen Output erscheinen drei Inputs, zwei ausgehende Kanten und eine offene Referenz. |
| Zwei Ausgangs-Outputs mit genau einem gemeinsamen Vorgänger und keinen weiteren Inputs | Nach einem Schritt enthält der Graph drei Knoten und zwei Kanten. |
| Zwei untersuchte Outputs einer Transaktion mit drei Inputs | Zwei eigenständige Output-Knoten mit insgesamt sechs Kanten zu den drei Vorgänger-Outputs. Die tatsächliche Input-Anzahl der Transaktion ist drei |
| Input-Anzahl vor einem Layer-Schritt | Beide Ausgangs-Outputs im Offline-Referenzgraph zeigen vor dem ersten Schritt «2 Inputs», obwohl der Graph noch keine Kanten hat. Die neu geladenen Outputs zeigen vor dem zweiten Schritt «1 Input». Die Coinbase erscheint als Endpunkt. |
| Offline-Referenzgraph mit zwei Ausgangs-Outputs, zwei gemeinsamen Vorgänger-Outputs und einem Coinbase-Output | Die Coinbase hat vier bekannte Pfade, je zwei Pfade mit zwei Schritten von jedem Ausgangs-Output. Jeder Ausgangs-Output hat einen eigenen Pfad mit null Schritten. Für den Coinbase-Output zeigt die Detailansicht einen tatsächlichen Transaktions-Input, null Kanten zu Vorgänger-Outputs und zwei anliegende Graphkanten |
| Statistik des Offline-Referenzgraphs | Die Übersicht zeigt nach dem Laden 2 Outputs, 1 Transaktionsvorkommen und 0 Kanten. Nach den Layer-Schritten zeigt sie erst 4 Outputs, 2 Transaktionsvorkommen und 4 Kanten, dann 5 Outputs, 3 Transaktionsvorkommen und 6 Kanten. Mit abgeschlossener Rückverfolgung entfällt «Vorläufig» |
| Suche nach der TXID der Ausgangs-Outputs im Offline-Referenzgraph | Vor und nach dem ersten Layer-Schritt gibt es zwei Treffer mit den Indizes 0 und 1. |
| Layer 1 im Offline-Referenzgraph ausblenden | Die zwei Ausgangs-Outputs und der Coinbase-Output bleiben an ihrer Position sichtbar. Die sechs Kanten sind ausgeblendet. Die Statistik zählt weiterhin fünf Outputs und sechs Kanten. Die Auswahl eines Suchtreffers aus Layer 1 blendet ihn wieder ein und zentriert den Treffer bei gleicher Zoomstufe |
| Auffälliges Transaktionsmuster bei Zoom 0,89 und 0,9 | Bei 0,89 fehlt das Symbol, bei 0,9 erscheint es neben der Blockhöhe. Die zugängliche Beschreibung nennt auf beiden Zoomstufen das Muster. Die logische Knotengrösse bleibt unverändert und die zoomabhängigen Beschriftungen bleiben lesbar. Unauffällige Transaktionen ohne Datenausgabe zeigen kein Symbol. |
| Offline-Sammelzahlung mit 2 Inputs, 11 Outputs insgesamt, 10 relevanten Outputs und einem OP_RETURN-Output | Die Details in Seitenansicht und schmalem Dialog nennen «Sammelzahlung», beide Outputzahlen und «Datenausgabe · 1 OP_RETURN-Output». Der Detailabschnitt steht offen nach «Transaktion und Block» und nennt mögliche Erklärungen gesondert. |
| Transaktionsgruppierung bei einzelnem Ausgangs-Output | [Schalter](#62-interaktionsmöglichkeiten) erst nach Entstehung einer sichtbaren Gruppe aktiv. Einzelne Auswahl bleibt möglich. |
| Minimap bei kleinem Graphen | [Ein- und Ausblenden](#62-interaktionsmöglichkeiten) erhält Zoom, Position und Auswahl. |
| Navigation mit der Minimap | Rahmen folgt Verschieben, Zoomen und Einpassen. [Zentrierung](#62-interaktionsmöglichkeiten) auch bei Klick ausserhalb des Ausschnitts prüfen. |
| Gemeinsame Vorfahren im Offline-Referenzgraph hervorheben | In Layer 0 ist kein Output markiert. Nach dem ersten Untersuchungsschritt sind beide Vorgänger-Outputs markiert, nach dem zweiten zusätzlich die Coinbase. Bei ausgeblendetem Layer 1 bleibt nur die Markierung an der Coinbase sichtbar. Das Umschalten der Hervorhebung erhält Auswahl, Zoom, Positionen, Kanten und Kennzahlen |
| Ausgangsknoten ist gleichzeitig Vorfahre | Ein Knoten in Layer 0, sämtliche Kanten bleiben erhalten. Der eigene Null-Kanten-Pfad und die Pfade anderer Ausgangsknoten werden gezählt |
| Ausgabe innerhalb desselben Blocks | Die Kante führt zum Output der früheren Transaktion im selben Block. Der Layer ergibt sich aus der Pfadlänge |
| In Layer 0 bis 65 liegen jeweils zwei Outputs derselben Transaktion. Jede dieser Transaktionen verwendet beide Outputs des Folgelayers, die letzte nur den Coinbase-Output in Layer 66. | Die Coinbase in Layer 66 hat 73’786’976’294’838’206’464 Pfade von zwei Ausgangs-Outputs. Kürzester und längster Pfad haben je 66 Schritte. |
| Ein einziger Ausgangs-Output aus einer Coinbase bei vollständiger Historie | Schon vor dem ersten Layer-Schritt gibt es einen Endpunkt, einen Pfad der Länge null und keine offene Aufgabe. |
| CoinJoin, Wechselgeld, Multisignatur, Pay-to-Public-Key und unbekannte Skripttypen | [Alle Inputs](#32-rückverfolgung-der-herkunft), bei fehlender Adresse [Skriptanzeige](#7-informationen-zu-einzelnen-knoten). |
| Auswahl eines Outputs im Graphen | Die Übersicht in den [Output-Details](#7-informationen-zu-einzelnen-knoten) zeigt den Adresstyp unter der verkürzten Adresse, sofern eine Adresse zuordenbar ist. Für den zweiten Ausgangs-Output des Offline-Referenzgraphs steht oben «Output #1 von 2» |
| Doppelte TXID | [Identität](#41-knoten), [offene Mehrdeutigkeit](#42-kanten) und [Explorer-Ersatzlink](#62-interaktionsmöglichkeiten) mit und ohne eindeutigen Block prüfen. Kein Link zum anderen Vorkommen. |
| Vorgänger ausserhalb von Layer 0 mit einer eingehenden Graphkante und zwei eigenen offenen Inputs | Die Details zeigen «Ausgabe belegt». Die offenen Inputs betreffen seine Herkunft. |
| Kein Ausgabenachweis bis zum Stichtag | Unbestätigte oder spätere Ausgaben und vorübergehende Sperren belegen keine Ausgabe. Bei mehrdeutiger historischer Überschreibung bleibt der Status unbekannt. |
| Bearbeitbare Aufgaben in Layer 1 und 3, Layer 0 abgeschlossen | Die App bietet Layer 1 an. |
| Nicht auflösbare Aufgabe mit weiteren erreichbaren Vorfahren | Eine ausdrückliche Anforderung erlaubt die Untersuchung eines tieferen Layers. Die übersprungene Aufgabe bleibt im aktuellen Lauf offen und erneut untersuchbar. Die Analyse bleibt unvollständig |
| Später aufgelöster Input legt einen kürzeren Pfad frei | Die Anwendung bestimmt die betroffenen Layer und Pfadstatistiken neu und berücksichtigt die neue Zuordnung bei der Auswahl des nächsten Layers |
| Stichtag bei Höhe 100, erste Seite ausschliesslich mit neueren Treffern, zweite Seite mit je einem passenden Output aus Block 100 und 99 | Nur die beiden Outputs der zweiten Seite erscheinen in Layer 0. |
| Ein Quellenabruf für einen Input liefert einen Treffer oberhalb der Stichtagshöhe oder ohne Bestätigung | Der Input bleibt offen. Der Treffer erzeugt weder Knoten noch Kante. |
| Neustart mit gleicher oder anderer Adresse | [Neuer Analysestand](#9-einzelne-analyseläufe) mit eigenem Stichtag und Altersbezugspunkt. Auch nach Fehler oder Abbruch nur Ergebnisse des neuen Laufs zeigen. |
| Sichtbare Ergebnisse | Ungültige Eingabe bleibt neben der bisherigen Analyse samt Adresse sichtbar. Bei gültiger Eingabe öffnen Klick und Enter die [Warnung](#9-einzelne-analyseläufe). Abbrechen und Escape erhalten die Ansicht. |
| App nach einem Offline-Lauf schliessen und erneut öffnen | Die [Startvorgaben](#14-datenanbieter) gelten wieder. Weder Beispieladresse noch Graph sind sichtbar. |
| Nach dem Offline-Wechsel eine gültige Mainnet-Adresse ausserhalb der beiden Beispieladressen eingeben | Die App meldet fehlende Abdeckung und bietet keinen Layer-Schritt an. |
| Offline-Musteradresse laden | Zehn Ausgangs-Outputs aus neun Transaktionen decken alle vorgesehenen sichtbaren Muster ab. Zwei Transaktionen enthalten einen OP_RETURN-Output. Bei der Sammelzahlung kommt er zum sichtbaren Muster hinzu, beim Einzeltransfer ist er allein sichtbar. |
| Fortsetzen einer unterbrochenen Untersuchung im selben Lauf | Teilergebnisse und offene Referenzen bleiben erhalten. Der Altersbezugspunkt bleibt gleich. Für einen unveränderten Datenstand bleiben Alterswerte und Zeitverteilungen identisch |
| Blockierter Esplora-Abruf in einem Layer-Schritt | Der Fortschrittsbalken bleibt sichtbar und der Input-Zähler bleibt bis zum Ende des Bearbeitungsversuchs gleich. Nach Abbruch und Fortsetzen ergibt sich derselbe Graph wie im ununterbrochenen Lauf |
| Zeitliche Gruppierung der Coinbase-Ergebnisse | UTC-Jahresgrenzen und Halving-Grenzen nach Blockhöhe liefern die erwarteten Gruppen. Die Coinbase des Offline-Referenzgraphs erscheint nach dem zweiten Layer-Schritt einmal unter 2024 und einmal in der Epoche ab Block 840’000 |
| Systemzeitzone `Pacific/Honolulu` | Die Einstellungen zeigen die Zeitzone schreibgeschützt. Der Graph zeigt für den Coinbase-Output `19.04.2024 14:09` und für die Ausgangs-Outputs `20.04.2024 06:59`. In den Coinbase-Details und in der Statistik erscheint `14:09` |
| Coinbase-Extremwerte bei fehlenden oder nicht mit der Blockhöhe ansteigenden Zeitstempeln | Die zeitlichen Extremwerte verwenden die bekannten Blockzeiten. Alle erreichten Coinbase-Vorkommen gehen in die Blockhöhengrenzen ein. Im Offline-Referenzgraph stimmen nach dem zweiten Layer-Schritt beide zeitlichen Extremwerte überein und beide Blockhöhengrenzen zeigen 840’000 |
| Wechsel von Anbieter A zu B auf derselben Route während eines Layer-Schritts | Nach Abbruch und Fortsetzen gehen offene Anfragen weiter an A. B erhält erst beim nächsten Lauf die Stichtagsanfrage. |
| Erster Wechsel zu einer neuen Online-API bei sichtbarem Graphen | Nach bestätigter Verlustwarnung den [Datenschutzhinweis](#15-datenschutz) abbrechen. Die neue API erhält keine Anfrage, Auswahl und Graph bleiben erhalten. |
| Standard-Explorer bei eindeutigem Online-Vorkommen | Transaktionslink und Blocklink führen zu `mempool.space/tx/<TXID>` bzw. `mempool.space/block/<Block-Hash>`. |
| Direkt geladener Graph nach Wechsel zu Tor | Explorer-Link aktivieren und Escape drücken. Der Browser erhält keine URL. Bei erneutem Öffnen und Bestätigen erhält er genau eine URL. |
| Netzunterbrechung während einer Programmsitzung | Bereits ermittelte Daten sind untersuchbar. Fehlende Netzwerkdaten bleiben als offen erkennbar |

### 17.1 Netzwerk und Browser

Prüfe die [Einrichtung](#142-tor-einrichten) für Dienst, Browser und LAN sowie die Statusanzeige ohne Graph. Bediene die App in Standardgrösse und bei 500 × 360 Pixeln.

| Bereich | Prüffälle |
| --- | --- |
| [Adressprüfung und Routing](#141-adressen-und-routenbindung) | Provider- und Modusmatrix, Ablehnung privater Ziele im Tor-Modus und direkte Aufrufe öffentlicher oder privater Ziele. Alternative IPv6-Schreibweisen und IPv4-Mapping. Tatsächliche IPv4- und IPv6-SOCKS-Verbindungen, auch zu einem LAN-Listener. HTTP und HTTPS mit Zielhostname im SOCKS-Request. Sämtliche Esplora-Abrufe inklusive Wiederholungen sowie lokale DNS-Aktivität beobachten. Bei Endpunktausfall, gesetztem Umgebungsproxy, `NO_PROXY` und Redirect keine Verbindung ausserhalb der gewählten Route. |
| [Routenwechsel](#141-adressen-und-routenbindung) | Verzögerte Worker-Fertigmeldung nach Abbruch, beidseitige Startsperre, verspätete Ergebnisse, A → B → A und reiner Anbieterwechsel. Kein Neustart allein durch äquivalente Endpunkt-Schreibweise. |
| [SOCKS-LED](#143-socks-status) | HTTP-Fehler, Body-Timeout nach Antwortheadern, wiederverwendete Verbindung, Aufbau- und TLS-Fehler, mehrdeutiger Timeout, gemischte Batch-Ergebnisse in verschiedener Reihenfolge, erfolgreicher Retry und Abbruch. |
| [Tor-Prüfung](#144-manuelle-tor-prüfung) | Injizierter HTTPS-Testdienst über SOCKS. Methode, Pfad und fehlende Analysedaten prüfen. Alle Antworten der Statustabelle, einschliesslich Fehler nach negativem Befund und erfolgreicher Wiederholungsprüfung. Sperre bei Start, Retry und Fortsetzen sowie nach Rückkehr zum selben Endpunkt prüfen. |
| [Browser-Aktion](#15-datenschutz) | Seitenleiste, Detaildialog und Einrichtungshilfe mit Maus, Tastatur, Mittelklick und Modifikatortasten. URL-Übergaben beim ersten Klick, beim Dialog-Link und bei Abbruch erfassen. |

Unter Linux je einen echten lokalen und einen im Testnetz erreichbaren Tor-Dienst verwenden. Den App-Prozess auf den jeweiligen SOCKS-Endpunkt als ausgehendes Ziel beschränken, Tor Check auslösen, einen Esplora-Lauf bis zum ersten Layer-Schritt durchführen und den Fehler nach Abschalten des Dienstes prüfen.

Den gleichen Esplora-Ablauf bei direkter Verbindung mit einem privaten Test-Endpunkt prüfen. Den ausgehenden Zugriff auf diesen Endpunkt beschränken und den Serverausfall ohne Fallback testen.
