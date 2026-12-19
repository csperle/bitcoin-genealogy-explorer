# Bitcoin Genealogy Explorer – Fachliche Anforderungsspezifikation

**Stand:** fachlich abgestimmt. Den Implementierungsstand führt [STATUS.md](STATUS.md).

## 1. Ziel der Anwendung

Entwickle eine native Desktop-App, welche die historische Abstammung von Bitcoins einer beliebigen Bitcoin-Adresse bis zu sämtlichen erreichbaren Coinbase-Transaktionen zurückverfolgt und als interaktiven gerichteten Graphen visualisiert.

Die Anwendung soll es ermöglichen, die Entstehungs- und Transaktionsgeschichte von Bitcoins über sämtliche beteiligten Vorgängertransaktionen hinweg zu untersuchen.

Dabei sollen ausschliesslich objektiv nachvollziehbare Beziehungen aus der Bitcoin-Blockchain verwendet werden. Es sollen keine Annahmen über die Zuordnung einzelner Satoshis, die Identität von Besitzern oder die Zusammengehörigkeit von Wallets getroffen werden.

## 2. Grundlegende Anforderungen

- Native Desktop-Anwendung.
- Unterstützung des Bitcoin Mainnet.
- Verwendung einer öffentlichen Blockchain-API für die erste Version.
- Ausschliessliche Berücksichtigung von Transaktionen, die am [Blockchain-Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) bestätigt sind.
- Berücksichtigung historischer Transaktions-Outputs unabhängig von ihrem [Ausgabestatus](#71-ausgabestatus).
- Vollständige Rückverfolgung aller beteiligten Transaktions-Inputs.
- Coinbase-Outputs als reguläre Endpunkte der Rückverfolgung.
- Ausschliessliche Darstellung als gerichteter Graph.
- Layerweise Rückverfolgung auf ausdrückliche Benutzeranforderung.
- Keine grundsätzlich festgelegte maximale Suchtiefe.
- Keine Notwendigkeit zur Eingabe privater Schlüssel oder zur Verbindung mit einer Wallet.

## 3. Fachliche Rückverfolgungslogik

### 3.1 Ausgangspunkt der Analyse

Der Benutzer gibt eine gültige Bitcoin-Mainnet-Adresse ein. Auch formal gültige Mainnet-Witness-Adressen mit unbekanntem Skripttyp werden anhand ihres exakten Ausgabeskripts untersucht. Ungültige Adressen, Adressen anderer Netze und Einschränkungen der Datenquelle werden unterschieden.

Die Anwendung ermittelt sämtliche historischen, bestätigten Transaktionen, welche mindestens einen Output enthalten, der dem Ausgabeskript der eingegebenen Bitcoin-Adresse entspricht.

Alle entsprechenden Outputs bilden die Ausgangspunkte der Analyse und werden dem Layer 0 zugeordnet.

Dabei gelten folgende Regeln:

- Es werden sämtliche historischen Zahlungseingänge berücksichtigt.
- Es spielt keine Rolle, ob die jeweiligen Outputs bereits ausgegeben wurden.
- Mehrere Outputs derselben Transaktion werden separat berücksichtigt.
- Transaktionen, in denen die gesuchte Adresse ausschliesslich auf der Input-Seite vorkommt, begründen keine neuen Ausgangspunkte.
- Für die Ermittlung gilt der [Vollständigkeitsmassstab der Adresshistorie](#121-vollständigkeit-der-adresshistorie).

### 3.2 Rückverfolgung der Herkunft

Für jeden untersuchten Output wird die Transaktion betrachtet, durch welche dieser Output entstanden ist.

Bei einer Nicht-Coinbase-Transaktion werden sämtliche Inputs untersucht. Jeder Input verweist auf einen konkreten Output einer vorhergehenden Transaktion. Die erzeugende Transaktion des Vorgänger-Outputs kann im selben Block an einer früheren Position stehen.

Diese vorhergehenden Outputs bilden die nächsten Knoten des Abstammungsgraphen.

Der Vorgang wird wiederholt, bis sämtliche erreichbaren Nicht-Coinbase-Outputs vollständig untersucht sind und die verbleibenden Pfadenden an Coinbase-Outputs liegen.

Es dürfen keine Inputs aufgrund ihres Betrags, ihres Alters, ihres Skripttyps oder einer vermuteten wirtschaftlichen Bedeutung ausgeschlossen werden.

### 3.3 Vollständige Abstammung statt Satoshi-Zuordnung

Bitcoin definiert keine verbindliche Zuordnung einzelner Inputs zu einzelnen Outputs innerhalb einer Transaktion.

Deshalb verwendet die Anwendung das Modell der vollständigen Transaktionsabstammung.

Beispiel:

Eine Transaktion besteht aus:

- Input A: 0.6 BTC
- Input B: 0.4 BTC
- Output X: 0.5 BTC
- Output Y: 0.49 BTC
- Transaktionsgebühren: 0.01 BTC

Wird Output X untersucht, werden sowohl Input A als auch Input B vollständig zurückverfolgt.

Es wird keine Aussage darüber getroffen, welcher Anteil von Output X tatsächlich aus Input A oder Input B stammt.

Zuordnungsmethoden wie FIFO, LIFO oder proportionale Verteilung werden nicht verwendet.

### 3.4 Ende eines Suchpfades

Sobald ein Output einer Coinbase-Transaktion erreicht wird, endet der entsprechende Suchpfad.

Coinbase-Transaktionen werden als reguläre Endpunkte der Abstammung betrachtet.

Die in einer Coinbase enthaltenen Transaktionsgebühren werden nicht weiter zurückverfolgt. Es erfolgt keine Unterscheidung der Herkunft einzelner Satoshis aus Blocksubventionen und Transaktionsgebühren.

Eine Coinbase kann bereits im Layer 0 oder in jedem beliebigen weiteren Layer auftreten.

## 4. Fachliches Graphmodell

### 4.1 Knoten

Jeder Knoten repräsentiert einen konkreten historischen Transaktions-Output (TXO).

Eine Bitcoin-Adresse allein ist kein eindeutiger Knoten, da dieselbe Adresse im Laufe ihrer Geschichte beliebig viele unterschiedliche Outputs empfangen kann.

Ein historischer Output wird durch Block-Hash, Transaktionsposition im Block und Output-Index eindeutig identifiziert. Historische Vorkommen mit identischer Transaktions-ID und identischem Output-Index bleiben unterscheidbar.

Dieselbe Adresse darf mehrfach im Graphen erscheinen, sofern es sich um unterschiedliche Outputs handelt.

Derselbe historische Output darf hingegen nur einmal im Graphen vorkommen.

### 4.2 Kanten

Eine gerichtete Kante repräsentiert die Abstammungsbeziehung zwischen einem untersuchten Output und einem Vorgänger-Output, der als Input in der erzeugenden Transaktion verwendet wurde.

Die Pfeilrichtung entspricht der Rückverfolgungsrichtung von der Gegenwart in die Vergangenheit.

Jede Kante muss einer tatsächlich in der Blockchain dokumentierten Input-Referenz entsprechen, deren historischer Vorgänger eindeutig aufgelöst ist. Bei mehrfach vorkommenden TXIDs muss die Datenquelle das ausgegebene Vorkommen im Kontext der ausgebenden Transaktion eindeutig belegen können. Reicht der Beleg dafür nicht aus, bleibt die Referenz als «mehrdeutig» sichtbar und offen. Für die erste Version ist keine eigene Rekonstruktion historischer Überschreibungen vorgesehen. Andere offene Referenzen bleiben am betroffenen Knoten ebenfalls sichtbar.

Jeder untersuchte Output einer Transaktion ist mit allen aufgelösten Vorgänger-Outputs dieser Transaktion verbunden. Die tatsächlichen Transaktions-Inputs umfassen auch offene Inputs und den Coinbase-Input. Die Kanten zu Vorgänger-Outputs zählen die aufgelösten Input-Referenzen des ausgewählten Outputs. Die Gesamtzahl anliegender Graphkanten umfasst die ein- und ausgehenden Kanten des ausgewählten Outputs.

Den Kanten werden keine hypothetischen Bitcoin-Beträge zugeordnet.

### 4.3 Gemeinsame Vorfahren

Mehrere Suchpfade können auf denselben historischen Output treffen.

In diesem Fall wird der betreffende Knoten nicht erneut angelegt. Stattdessen werden sämtliche Verbindungen zu diesem gemeinsamen Knoten dargestellt.

Ein bereits untersuchter Output muss nicht erneut zurückverfolgt werden.

Die Graphstruktur muss sämtliche tatsächlich bestehenden Abstammungsbeziehungen erhalten.

### 4.4 Layer

Layer 0 enthält sämtliche ermittelten Ausgangsknoten. Der Layer eines Outputs entspricht der kürzesten bekannten Entfernung von einem beliebigen Ausgangsknoten, gemessen in Abstammungskanten. Jede Kante steht für einen Transaktionsschritt. Ein Ausgangsknoten hat die Entfernung null, auch wenn andere Ausgangsknoten ihn über längere Pfade erreichen.

Blockhöhe, Blockzeit und Alter sind von der Layer-Zugehörigkeit unabhängig.

Verbindungen zwischen nicht unmittelbar aufeinanderfolgenden Layern sowie Verbindungen innerhalb desselben Layers sind zulässig.

Die gesamte Abstammungsstruktur bildet einen gerichteten azyklischen Graphen (DAG) und keinen klassischen Baum.

## 5. Ablauf einer Analyse

1. Der Benutzer gibt eine Bitcoin-Adresse ein.
2. Die Anwendung überprüft die Gültigkeit der Adresse.
3. Die Anwendung legt den [Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) fest und ermittelt die Adresshistorie. Bereits ermittelte Ausgangs-Outputs dürfen als vorläufiger Layer 0 dargestellt werden.
4. Sobald die Ermittlung den [Vollständigkeitsmassstab der Adresshistorie](#121-vollständigkeit-der-adresshistorie) erfüllt, kann der Benutzer die layerweise Rückverfolgung anfordern.
5. Die Anwendung untersucht die offenen Aufgaben des angeforderten Layers, ergänzt aufgelöste Knoten und Kanten, kennzeichnet Coinbase-Endpunkte und aktualisiert die Statistiken.
6. Als Nächstes wird standardmässig der niedrigste Layer mit offenen, bearbeitbaren Aufgaben angeboten. Der Benutzer kann ausdrücklich mit einem tieferen erreichbaren Layer fortfahren, auch wenn Aufgaben in früheren Layern nicht auflösbar sind. Übersprungene Aufgaben bleiben offen und können erneut untersucht werden.

Es erfolgt keine automatische Rückverfolgung über mehrere Layer hinweg.

Der Benutzer kann laufende Untersuchungen auch während eines Input-Abrufs unterbrechen und im aktuellen Lauf fortsetzen. Bereits aufgelöste Inputs bleiben erhalten. Beim Fortsetzen werden nur die noch offenen Inputs erneut untersucht.

Ein Layer gilt erst dann als vollständig verarbeitet, wenn sämtliche zu untersuchenden Knoten dieses Layers erfolgreich verarbeitet wurden.

Nach der nachträglichen Auflösung offener Referenzen werden die Layer-Zugehörigkeiten und Pfadstatistiken anhand des ergänzten Graphen neu bestimmt.

## 6. Graphische Darstellung

Der gerichtete Graph bildet das zentrale Element der Benutzeroberfläche.

Die Ausgangsknoten sollen sich grundsätzlich oben befinden. Die Darstellung soll sich mit zunehmender Pfadlänge nach unten entwickeln. Die Anordnung orientiert sich an den [Layern](#44-layer).

### 6.1 Visuelle Unterscheidung

Folgende Elemente sollen eindeutig unterscheidbar sein:

- Ausgangsknoten der untersuchten Adresse.
- Historische Zwischenknoten.
- Coinbase-Endpunkte.
- Noch nicht untersuchte Knoten.
- Vollständig untersuchte Knoten.
- Knoten mit fehlenden oder nicht auflösbaren Informationen.
- Offene Input-Referenzen an den betroffenen Knoten.
- Ausgewählte Knoten.

Ein Knoten kann gleichzeitig mehrere dieser Eigenschaften besitzen.

Die verkürzte Bitcoin-Adresse dient als Hauptbeschriftung. Für Outputs ohne Adresse übernimmt das Ausgabeskript diese Funktion. Neben dem Output-Index stehen Datum und Uhrzeit des bestätigenden Blocks in der [Anzeigezeitzone](#131-anzeige-der-systemzeitzone). Fehlt der Zeitstempel, steht dort «Zeit unbekannt». Bei höherer Zoomstufe sind auch BTC-Betrag und Blockhöhe sichtbar. Der angezeigte BTC-Betrag gehört zum jeweiligen Output. Eine Markierung am Knoten signalisiert den Untersuchungszustand. Die genaue Bezeichnung steht in den [Output-Details](#7-informationen-zu-einzelnen-knoten).

Die Anzeige «Inputs» steht bei ausreichender Zoomstufe unterhalb von Nicht-Coinbase-Knoten neben den ausgehenden Pfeilen. Sie erscheint bereits vor dem nächsten Untersuchungsschritt. Gezählt werden die [Input-Referenzen auf Vorgänger-Outputs](#42-kanten), auch wenn sie noch offen sind oder auf bereits geladene Outputs verweisen. Die Anzeige erfordert keine zusätzlichen Datenabrufe. Wie viele neue Knoten tatsächlich im nächsten Layer erscheinen, ergibt sich erst aus Auflösung und [Layer-Zuordnung](#44-layer).

Eine zuschaltbare Ansicht kennzeichnet benachbarte Outputs desselben historischen Transaktionsvorkommens innerhalb eines Layers durch einen gemeinsamen Rahmen mit verkürzter TXID. Jeder Output bleibt einzeln auswählbar.

### 6.2 Interaktionsmöglichkeiten

Die Graphansicht soll folgende Funktionen bereitstellen:

- Stufenloses Vergrössern und Verkleinern.
- Freies Verschieben des sichtbaren Graphenausschnitts.
- Auswahl einzelner Knoten.
- Anzeige detaillierter Knoteninformationen.
- Suche nach vollständigen Adressen und Transaktions-IDs innerhalb des geladenen Graphen. Jeder passende Output erscheint einzeln. Die Auswahl eines Treffers zentriert den Knoten bei gleicher Zoomstufe.
- Hervorhebung gemeinsamer Vorfahren.
- Filterung der sichtbaren Layer.
- Übersicht beziehungsweise Minimap zur Navigation in grossen Graphen.
- Anpassung des sichtbaren Graphenausschnitts.
- Öffnen des ausgewählten historischen Transaktionsvorkommens oder seines Blocks in einem externen Blockchain-Explorer.

Rechts unten im sichtbaren Graphenausschnitt schweben Schaltflächen für die Minimap sowie zum Verkleinern, Vergrössern und Einpassen des gesamten Graphen. Die Schaltflächen zeigen Symbole und haben zugängliche Namen sowie Kurzinfos.

Links unten im Graphenausschnitt schwebt die Symbolschaltfläche «Nach Transaktion gruppieren». Sie bleibt im geladenen Graphen sichtbar und ist ausgegraut, solange kein sichtbarer Layer benachbarte Outputs desselben Transaktionsvorkommens enthält. Eine Kurzinfo erläutert den deaktivierten Zustand.

Die Minimap ist beim Programmstart eingeschaltet und erscheint, sobald ein Graph sichtbar ist. Der Schalter «Minimap anzeigen» blendet sie ein oder aus und behält die Einstellung für die laufende Programmsitzung bei. Die Minimap zeigt die sichtbaren Layer in vereinfachter Form und markiert den aktuellen Ausschnitt mit einem Rahmen. Ein Klick zentriert die entsprechende Stelle bei gleicher Zoomstufe und erhält die Knotenauswahl.

Wenn der Explorer bei einer mehrfach vorkommenden TXID das ausgewählte Vorkommen nicht eindeutig öffnen kann, öffnet die Anwendung stattdessen den eindeutig identifizierbaren zugehörigen Block. Ist auch dieser nicht eindeutig zu öffnen, zeigt die Anwendung die Einschränkung an. Jeder angebotene Link muss zum ausgewählten Transaktionsvorkommen oder zu dessen Block führen.

Die Output-Details unter «Transaktion und Block» bieten je einen Link zum eindeutig identifizierbaren Transaktionsvorkommen und zu seinem Block. Die Links öffnen den in den [Einstellungen gewählten Explorer](#14-datenanbieter) erst beim Anklicken. Für synthetische Offline-Beispieldaten zeigt die Anwendung einen Hinweis.

Filter dürfen ausschliesslich die Darstellung beeinflussen und nicht die zugrunde liegenden Abstammungsbeziehungen verändern.

Über «Layer filtern» in der Graph-Werkzeugleiste lassen sich einzelne Layer ausblenden und mit «Alle Layer anzeigen» wieder einblenden. Sichtbare Knoten behalten ihre Position. Eine Kante ist nur sichtbar, wenn beide Endpunkte sichtbar sind. Neue Layer eines laufenden Graphen sind zunächst sichtbar. Die Graphsuche umfasst alle geladenen Outputs und blendet bei der Auswahl eines ausgeblendeten Treffers dessen Layer ein.

Der Schalter «Gemeinsame Vorfahren hervorheben» in der Graph-Werkzeugleiste hellt den Hintergrund sichtbarer Outputs auf, die von mindestens zwei verschiedenen Ausgangs-Outputs erreichbar sind. Knotenrolle, Untersuchungsstatus und Auswahl bleiben erkennbar. Solange der Schalter aktiv ist, berücksichtigt die Ansicht auch neu ermittelte gemeinsame Vorfahren. Ein neuer Lauf beginnt mit ausgeschalteter Hervorhebung.

Beim Hinzufügen neuer Layer soll die bisherige Anordnung des Graphen möglichst stabil bleiben.

## 7. Informationen zu einzelnen Knoten

Für jeden Transaktions-Output sollen, soweit verfügbar, folgende Informationen angezeigt werden:

- Vollständige Bitcoin-Adresse.
- Transaktions-ID.
- Transaktionsposition im Block.
- Output-Index.
- Betrag in BTC.
- Betrag in Satoshis.
- Ausgabeskript.
- Skripttyp.
- Blockhöhe.
- Block-Hash.
- Blockdatum und Blockzeit.
- Alter des Outputs.
- Coinbase-Eigenschaft.
- Ausgabestatus gemäss [Abschnitt 7.1](#71-ausgabestatus).
- Anzahl der Inputs der erzeugenden Transaktion.
- Anzahl der Outputs der erzeugenden Transaktion.
- Zugehörigkeit zu einem Layer.
- Untersuchungsstatus.
- Zugehörigkeit zu den bisher ermittelten Abstammungspfaden.
- Entfernung zu den Ausgangsknoten.

Falls einem Output keine eindeutige Bitcoin-Adresse zugeordnet werden kann, soll stattdessen eine geeignete Darstellung des Ausgabeskripts erfolgen.

Fehlende Informationen dürfen nicht durch Vermutungen ersetzt werden.

Die Übersicht oben zeigt die Output-Kennung, den Layer, gegebenenfalls die Rolle im Graphen und den Betrag in BTC und Satoshis. Bei bekannter Gesamtzahl der Outputs der erzeugenden Transaktion erscheint der nullbasierte Index etwa als «Output #1 von 2». Bei fehlender Gesamtzahl erscheint nur der Index. Weitere Angaben stehen in den aufklappbaren Bereichen «Output-Eigenschaften», «Transaktion und Block», «Untersuchungsstatus», «Abstammungspfade» und «Technische Details». «Untersucht» kennzeichnet die abgeschlossene Rückverfolgung der Inputs. Ein Balken zeigt den Anteil der aufgelösten Inputs an den bekannten Input-Referenzen des Outputs. Zahlen verwenden Schweizer Tausendertrennzeichen und passende Einzahl- oder Mehrzahlformen.

In der Übersicht steht der Adresstyp in einer eigenen Zeile direkt unter der verkürzten Adresse. Die Anzeige unterscheidet Legacy (P2PKH), P2SH, Native SegWit (P2WPKH oder P2WSH), Taproot (P2TR) und Pay-to-Anchor (P2A). Adressen mit unbekanntem Typ erhalten den Zusatz «Unbekannter Typ». Bei Outputs ohne zuordenbare Adresse erscheint die Skriptkennung allein.

### 7.1 Ausgabestatus

Der Ausgabestatus bezieht sich auf den [Blockchain-Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit). Für Ausgangs-Outputs erscheint er in Layer 0 und in den Output-Details.

- **spent** bedeutet, dass eine bis zum Stichtag bestätigte Transaktion den Output nachweislich als Input verwendet hat. Der Nachweis kann aus der Adresshistorie oder einer eindeutig aufgelösten Graphkante stammen.
- **unspent** setzt eine vollständige Adresshistorie mit auswertbaren Input-Referenzen und ohne Hinweis auf eine Ausgabe dieses Outputs voraus.
- **unbekannt** bleibt der Status ohne ausreichenden Nachweis, etwa bei unvollständiger Historie oder mehrdeutigen historischen Referenzen.

Für andere Knoten zeigt die Detailansicht «Ausgabe belegt», sobald eine aufgelöste Graphkante die Ausgabe nachweist, und sonst «Ausgabestatus unbekannt». Historische Outputs werden unabhängig vom Ausgabestatus berücksichtigt.

## 8. Statistische Auswertungen

Die Anwendung soll neben dem Graphen eine statistische Übersicht über die bisher ermittelte Transaktionsabstammung bereitstellen.

### 8.1 Allgemeine Kennzahlen

- Anzahl historischer Ausgangs-Outputs und darunter «davon ausgegeben» mit der Anzahl belegter Ausgaben. «Noch verfügbar» zeigt in einer eigenen Zeile die Summe in BTC der am Stichtag als `unspent` belegten Ausgangs-Outputs. Fehlt bei einem dieser Outputs der Betrag, ist die Summe nicht verfügbar. Fälle mit unbekanntem [Ausgabestatus](#71-ausgabestatus) werden separat gezählt, falls vorhanden. «Teilweise ausgegeben» erscheint, sobald sowohl `spent` als auch `unspent` vorkommen.
- Gesamtbetrag der historischen Zahlungseingänge.
- Anzahl entdeckter Transaktions-Outputs.
- Anzahl unterschiedlicher Transaktionen.
- Anzahl unterschiedlicher identifizierbarer Bitcoin-Adressen.
- Anzahl der Graphverbindungen.
- Anzahl vollständig untersuchter Knoten.
- Anzahl noch nicht untersuchter Knoten.
- Anzahl nicht auflösbarer Knoten.
- Anzahl offener Input-Referenzen.
- Anzahl erreichter Coinbase-Outputs.
- Anzahl unterschiedlicher erreichter Coinbase-Transaktionen.
- Anzahl unterschiedlicher erreichter Coinbase-Blöcke.
- Aktueller Untersuchungs-Layer.
- Tiefster bisher erreichter Layer.

Unterschiedliche Transaktionen werden anhand ihres konkreten Blockvorkommens gezählt. Die Anzahl der Graphverbindungen zählt die Kanten des Output-Graphen.

Die Übersicht zählt Coinbase-Endpunkte separat von untersuchten Outputs. Offene Input-Referenzen werden je betroffenem Output gezählt. Fehlt der Betrag eines ermittelten Ausgangs-Outputs, bleibt der Gesamtbetrag unbekannt. Der aktuelle Untersuchungs-Layer bezeichnet den Layer eines laufenden Untersuchungsschritts.

### 8.2 Coinbase-Herkunft

Für die bisher erreichten Coinbase-Transaktionen sollen folgende Informationen ausgewertet werden:

- Älteste erreichte Coinbase.
- Jüngste erreichte Coinbase.
- Niedrigste erreichte Coinbase-Blockhöhe.
- Höchste erreichte Coinbase-Blockhöhe.
- Zeitliche Verteilung der Coinbase-Transaktionen.
- Verteilung nach Jahren.
- Verteilung nach Bitcoin-Halving-Epochen.
- Alter der einzelnen Coinbase-Ursprünge.

Die zeitlichen Auswertungen verwenden die Zeitstempel der zugehörigen Blöcke. Jahre werden nach UTC abgegrenzt. Das Alter wird relativ zum [festen zeitlichen Bezugspunkt des Analysestands](#10-blockchain-stichtag-und-reproduzierbarkeit) berechnet. Die Zuordnung zu Halving-Epochen erfolgt nach Blockhöhe. Ohne erreichte Coinbase entfallen Extrem- und Alterskennzahlen.

Die älteste und die jüngste Coinbase werden nach Blockzeit bestimmt, bei gleicher Blockzeit nach Blockhöhe. Vorkommen ohne Zeitstempel zählen für die niedrigste und höchste Blockhöhe. Sobald Zeitstempel fehlen, zeigt die Übersicht, für wie viele erreichte Vorkommen die Blockzeit bekannt ist.

Die Anzahl der Coinbase-Outputs, Coinbase-Transaktionen und Coinbase-Blöcke muss getrennt ausgewiesen werden.

Die Verteilungen nach UTC-Jahr und Halving-Epoche zählen jedes historische Coinbase-Transaktionsvorkommen einmal. Fehlt der Blockzeitstempel, zählt das Vorkommen unter «Jahr unbekannt» und wird anhand seiner Blockhöhe weiterhin einer Halving-Epoche zugeordnet.

In der Analyse-Statistik stehen die Transaktions- und Blockzahlen sowie die Verteilungen im aufklappbaren Bereich «Coinbase-Herkunft». Jede Verteilungsgruppe zeigt ihre Anzahl und als Balken ihren Anteil an den bisher erreichten Coinbase-Transaktionsvorkommen.

### 8.3 Pfadanalysen

Für einzelne Knoten und insbesondere für Coinbase-Endpunkte sollen folgende Informationen ermittelt werden können:

- Kürzester bekannter Abstammungspfad von einem Ausgangsknoten zum betrachteten Knoten.
- Längster bisher bekannter Abstammungspfad.
- Anzahl unterschiedlicher bekannter Abstammungspfade insgesamt und je Ausgangs-Output.
- Anzahl der Ausgangsknoten, die einen bestimmten Vorfahren erreichen.
- Gemeinsame Vorfahren unterschiedlicher Ausgangsknoten.

Ein Pfad wird durch seinen Ausgangsknoten und die geordnete Folge seiner Graphkanten bestimmt. Die leere Kantenfolge zählt als Pfad der Länge null vom Ausgangsknoten zu sich selbst. Erreichen mehrere Ausgangsknoten denselben Vorfahren, werden ihre Pfade separat gezählt.

Pfadanzahlen müssen für den bisher ermittelten Graphen exakt bestimmbar sein, auch wenn sich die Pfade nicht einzeln materialisieren, auflisten oder darstellen lassen. Für ihren Vollständigkeitsstatus gilt [Abschnitt 12](#12-fehlerbehandlung-und-vollständigkeit). Die Pfadanzahlen treffen keine Aussage über die wirtschaftliche Zuordnung von Bitcoin-Beträgen.

### 8.4 Interpretation der Beträge

Die Beträge der einzelnen Outputs sind objektive Blockchain-Daten und dürfen angezeigt werden.

Die Summe sämtlicher historischer Outputs darf jedoch nicht als Menge unterschiedlicher Bitcoins interpretiert werden, da dieselben wirtschaftlichen Werte über mehrere Transaktionen hinweg wiederholt auftreten können.

Auch der Gesamtbetrag historischer Zahlungseingänge entspricht nicht notwendigerweise dem heutigen Guthaben oder der Menge unterschiedlicher empfangener Bitcoins.

Es dürfen keine prozentualen oder absoluten Bitcoin-Beträge einzelnen Coinbase-Ursprüngen zugerechnet werden, da eine solche Zuordnung mit der gewählten Herkunftsmethode nicht eindeutig möglich ist.

## 9. Einzelne Analyseläufe

Der Benutzer kann innerhalb einer Programmsitzung nacheinander eigenständige Analysen für dieselbe oder für andere Adressen starten. Die Schaltfläche heisst vor dem ersten Lauf «Analyse starten» und danach «Neue Analyse starten». Sind bereits Ergebnisse sichtbar, weist die Anwendung nach erfolgreicher Adressvalidierung auf deren Verlust hin und verlangt eine Bestätigung. Bricht der Benutzer den Dialog ab, behält er den bisherigen Analysestand samt Ansicht. Erst beim tatsächlichen Start verwirft die Anwendung den bisherigen Graphen samt Auswahl und Ansichtsposition. Die Ansicht zeigt den Aufbau des neuen Graphen von Layer 0 an. Bei einem Abbruch oder Fehler des gestarteten Laufs zeigt sie dessen Zustand und die bereits ermittelten Ergebnisse.

Die Anwendung führt keine Sammlung früherer Analysen und speichert Analysen beim Beenden nicht.

## 10. Blockchain-Stichtag und Reproduzierbarkeit

Beim Start jedes Analyselaufs verwendet die Anwendung den von der Datenquelle zu diesem Zeitpunkt gemeldeten neuesten bestätigten Mainnet-Block als Stichtagsblock. Die Analyse umfasst den Verlauf bis einschliesslich dieses Blocks.

Dazu werden mindestens folgende Informationen festgehalten:

- Zeitpunkt des Analysestarts als Bezugspunkt für Altersangaben und Altersstatistiken.
- Blockhöhe des Stichtagsblocks.
- Block-Hash des Stichtagsblocks.

Der Stichtag und der Bezugspunkt für Altersangaben bleiben beim Fortsetzen desselben Laufs fest. Die Anwendung setzt voraus, dass der Stichtagsblock bestehen bleibt, und prüft keine Blockchain-Reorganisationen. Bei der Seitennavigation der Adresshistorie überspringt sie für Layer 0 Transaktionen oberhalb der Stichtagshöhe und liest die relevanten älteren Seiten. Wer spätere Zahlungseingänge einbeziehen möchte, startet einen [neuen Lauf](#9-einzelne-analyseläufe) für dieselbe Adresse.

## 11. Sonderfälle

Die Anwendung muss insbesondere folgende Bitcoin-spezifische Situationen korrekt berücksichtigen:

- Transaktionen mit mehreren Inputs.
- Transaktionen mit mehreren Outputs.
- Mehrere Outputs an dieselbe Adresse innerhalb einer Transaktion.
- Wiederverwendung von Bitcoin-Adressen.
- Transaktionen an die eigene Adresse.
- Wechselgeld-Outputs.
- CoinJoin-Transaktionen.
- Gemeinsame Vorfahren unterschiedlicher Suchpfade.
- Coinbase-Transaktionen mit mehreren Outputs.
- Legacy-Adressen.
- SegWit-Adressen.
- Taproot-Adressen.
- Formal gültige Mainnet-Witness-Adressen mit unbekanntem Skripttyp.
- Ausgaben früherer Transaktionen desselben Blocks.
- Multisignatur-Skripte.
- Historische Pay-to-Public-Key-Outputs.
- Outputs ohne eindeutig zuordenbare Adresse.
- Historisch doppelt vorkommende Transaktions-IDs.
- Unvollständige oder widersprüchliche Daten der Blockchain-Datenquelle.

Für sämtliche Ausgabeskripte gilt die gleiche [Input-Rückverfolgung](#32-rückverfolgung-der-herkunft). Ausgabeskript und Skripttyp beschreiben den Output in der [Detailansicht](#7-informationen-zu-einzelnen-knoten). Auch bei CoinJoin-Transaktionen und Wechselgeld-Outputs werden sämtliche Inputs der erzeugenden Transaktion zurückverfolgt.

## 12. Fehlerbehandlung und Vollständigkeit

Die Anwendung muss zwischen folgenden Zuständen unterscheiden können:

- Noch nicht untersucht.
- Untersuchung läuft.
- Erfolgreich untersucht.
- Coinbase-Endpunkt erreicht.
- Vorübergehend nicht abrufbar.
- Nicht eindeutig auflösbar.

Offene Inputs bleiben im aktuellen Lauf sichtbar und erneut untersuchbar, auch wenn der Benutzer spätere Layer untersuchen lässt. Ein fehlender Datensatz, eine fehlgeschlagene Abfrage, eine unterbrochene Internetverbindung oder ein nicht aufgelöster Input zählen weder als regulärer Endpunkt noch als erfolgreiche Untersuchung.

Fehlgeschlagene Untersuchungen sollen wiederholt werden können.

Bei einem Fehler oder einer unterbrochenen Untersuchung bleiben bereits erfolgreich ermittelte Daten im aktuellen Lauf erhalten.

Ein Nicht-Coinbase-Knoten ist vollständig untersucht, sobald alle Inputs seiner erzeugenden Transaktion eindeutig aufgelöst und als Kanten erfasst sind. Ein nachgewiesener Coinbase-Endpunkt benötigt keine weitere Untersuchung.

### 12.1 Vollständigkeit der Adresshistorie

Die Anwendung ermittelt die Adresshistorie am festen [Blockchain-Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) vollständig im Rahmen der Möglichkeiten der verwendeten Datenquelle und prüft die Abfrageergebnisse auf Konsistenz. Erkennt sie Lücken oder Widersprüche, die den Abdeckungsnachweis verhindern, weist sie die Vollständigkeit als nicht überprüfbar aus. Jeder erneute Abruf erfolgt in einem [neuen Analyselauf](#9-einzelne-analyseläufe) mit dem dann neuesten von der Datenquelle gemeldeten Stichtagsblock.

Die Anwendung unterscheidet den laufenden oder unterbrochenen Abruf von folgenden Ergebnissen zur Abdeckung am Stichtag:

- **Vollständig gemäss Datenquelle.** Die Quelle stellt eine vollständige Abfrage für den vorgesehenen Umfang bereit und diese wurde für den Stichtag erfolgreich und ohne festgestellte Lücken abgeschlossen.
- **Vollständigkeit nicht überprüfbar.** Einschränkungen oder Widersprüche der vorliegenden Daten verhindern eine Aussage über die Abdeckung am Stichtag. Die bekannten Einschränkungen werden ausgewiesen.
- **Unabhängig anhand der Blockchain verifiziert.** Die Abdeckung wurde unabhängig von der Aussage der Datenquelle anhand der Blockchain überprüft.

Die erste oder dritte Einstufung erfüllt den Massstab für den Beginn der regulären Rückverfolgung. Für den Prototyp genügt beim Abschluss eine gemäss Datenquelle vollständige Historie. Eine unabhängige Verifikation anhand der gesamten Blockchain ist dafür nicht erforderlich. «Keine historischen Treffer» setzt eine der beiden Vollständigkeitseinstufungen voraus. Eine leere Antwort allein genügt dafür nicht.

### 12.2 Vollständigkeit der Abstammungspfade und Gesamtstatus

Die Vollständigkeit der Pfade wird separat für die bisher ermittelten Ausgangsknoten ausgewiesen. Sie setzt voraus, dass sämtliche von ihnen erreichbaren Nicht-Coinbase-Knoten vollständig untersucht wurden, alle Endpunkte des ermittelten Graphen Coinbase-Outputs sind und keine offenen oder nicht auflösbaren Input-Referenzen bestehen.

Eine Analyse ist vollständig abgeschlossen, wenn die Adresshistorie den Massstab aus [Abschnitt 12.1](#121-vollständigkeit-der-adresshistorie) erfüllt und die Abstammungspfade vollständig ermittelt wurden. Die Einstufung der Adresshistorie und ihre Quellenbeschränkungen bleiben beim Abschluss sichtbar. Bei einer vollständigen leeren Adresshistorie gibt es keine Abstammungspfade zu untersuchen.

Sämtliche statistischen Auswertungen einer unvollständigen Analyse werden als vorläufig gekennzeichnet.

## 13. Performance und Benutzerfreundlichkeit

Die Anwendung muss berücksichtigen, dass sich bei der historischen Rückverfolgung sehr grosse Graphen ergeben können.

Daraus ergeben sich folgende Anforderungen:

- Die Benutzeroberfläche bleibt während laufender Untersuchungen bedienbar.
- Nach dem Start der Adresshistorie erscheint ein Fortschrittsbalken bei 0 %. Kurze Abrufe für Stichtag, Skriptstatistiken und Historienseiten erhalten keine eigenen Ladeanzeigen. Sobald die Anzahl benötigter Blocklisten feststeht, zeigt der Balken die geladenen Blocklisten im Verhältnis zur Gesamtzahl. Die Anzeige weist auch die bisher gefundenen Ausgangs-Outputs aus. «Abbrechen» bleibt während des gesamten Abrufs verfügbar.
- Der Fortschrittsbalken eines Layer-Schritts zählt bearbeitete Inputs im Verhältnis zu den zu Beginn offenen Inputs dieses Layers. Wenn die Gesamtzahl beim Start bekannt ist, beginnt er bei 0 %. Solange die Gesamtzahl fehlt, zeigt er die laufende Anzahl bearbeiteter Inputs ohne Prozentwert. Nach jedem Input-Versuch rückt der Zähler weiter. Ein bereits eindeutig aufgelöster Vorgänger aus dem Cache zählt sofort und benötigt keinen erneuten Vorgängerabruf. Die Anzeige weist bearbeitete Inputs aus, die wegen eines Fehlers oder Abbruchs offen bleiben. Scheitert der Abruf einer Input-Liste, zählt ihre bekannte Anzahl als bearbeitet und offen. Fehlt ihre Anzahl, weist die Anzeige den betroffenen Output separat aus. «Abbrechen» bleibt während des Abrufs verfügbar.
- Laufende Untersuchungen können unterbrochen werden.
- Beim Fortsetzen oder Wiederholen eines Schritts in derselben Analyse werden bereits aufgelöste Inputs beibehalten.
- Redundante Datenabfragen werden möglichst vermieden.
- Esplora lädt unabhängige Blocklisten der Adresshistorie und Vorgängerdaten eines Layer-Schritts mit bis zu drei gleichzeitigen Anfragen. Abrufe mit fachlichen Abhängigkeiten warten auf die benötigte Antwort.
- Bei HTTP 429 oder HTTP 503 mit gültigem `Retry-After` wartet der Abruf und verwendet danach für denselben eingerichteten Anbieter einen verzögerten seriellen Modus. Er berücksichtigt `Retry-After`, wiederholt die betroffene Anfrage einmal und bleibt auch während der Wartezeit abbrechbar. Gibt es weiterhin einen Fehler, bleibt der betroffene Abruf offen.
- Umfangreiche Graphen bleiben navigierbar.
- Die sichtbare Darstellung kann bei grossen Graphen vereinfacht werden.
- Eine vereinfachte Darstellung darf nicht zum Verlust ermittelter Abstammungsbeziehungen führen.
- Die Anwendung darf keine Knoten oder Suchpfade stillschweigend aufgrund ihrer Anzahl oder Tiefe ausschliessen.

Die Anwendung soll auf eine vollständige Rückverfolgung ausgelegt sein, auch wenn diese aufgrund der öffentlichen Datenquelle nicht bei jeder Adresse praktisch erreichbar ist.

### 13.1 Anzeige der Systemzeitzone

Die Desktop-App ermittelt beim Start die Systemzeitzone. Sie zeigt Blockdaten und Uhrzeiten im Graphen, in den Output-Details und in der Coinbase-Statistik in dieser Zeitzone an. Uhrzeiten erscheinen im 24-Stunden-Format `HH:MM`. Bei der Umrechnung berücksichtigt die App Sommer- und Winterzeit am jeweiligen Zeitstempel. Die Einstellungen zeigen die verwendete Zeitzone schreibgeschützt an. Kann die Systemzeitzone nicht ermittelt werden, verwendet die Anzeige UTC und kennzeichnet die Ersatzzeitzone in den Einstellungen. Für die Coinbase-Jahresverteilung gelten die [UTC-Jahresgrenzen](#82-coinbase-herkunft).

## 14. Datenanbieter

Beim Programmstart ist «Direkte Verbindung» mit Blockstream (`https://blockstream.info/api/`) aktiv. Das Adressfeld ist leer. Der erste Abruf erfolgt nach dem Start einer Analyse und der Bestätigung des Datenschutzhinweises.

Unter «Einstellungen / API-Abrufe» übernimmt der Benutzer für die Sitzung eine von drei Optionen:

- **Direkte Verbindung.** Blockstream oder eine eigene HTTP(S)-Esplora-URL im Internet oder LAN. Eine numerische private IP in der URL wird automatisch als LAN-Ziel verwendet.
- **Über Tor.** Blockstream oder eine eigene externe HTTP(S)-Esplora-URL über den konfigurierten SOCKS-Endpunkt. Private und andere offensichtlich interne API-Ziele werden abgelehnt. Die SOCKS-Felder und «Tor einrichten» erscheinen bei dieser Auswahl.
- **Offline-Beispieldaten.** Die App verwendet lokale Beispieldaten und füllt das Adressfeld bei «Übernehmen» mit der Taproot-Beispieladresse.

Eine ungültige Eingabe lässt die bisherige Einstellung bestehen. «Übernehmen» validiert die [Adressregeln](TOR-PLAN.md#21-adressen-und-http-client) ohne Netzwerkabruf. Stichtag, Historie, Layer-Schritte und erneute Abrufe bleiben an Anbieter und Route des [Online-Laufs](#9-einzelne-analyseläufe) gebunden. Ein Anbieterwechsel auf derselben Route gilt ab dem nächsten Lauf. Ein Routenwechsel setzt den Abschluss ausstehender Aufträge voraus und lässt den bisherigen Graphen samt Auswahl sichtbar. Weitere Abrufe für diesen Online-Graphen erfordern einen bestätigten neuen Lauf. Ein eindeutig unerreichbarer SOCKS-Endpunkt wird mit Adresse, Port und Zugang zu den Einstellungen angezeigt. [Umsetzungsstand](archive/2026-12-19.md#tor-paket-2)

Die [Statuszeile](TOR-PLAN.md#3-statuszeile) zeigt rechts die SOCKS-LED mit Tooltip und zugänglichem Namen. Im Tor-Modus stehen daneben das Ergebnis der [freiwilligen Tor-Prüfung](TOR-PLAN.md#31-manuelle-tor-prüfung) und gegebenenfalls die Analysesperre. «Tor-Verbindung prüfen» verwendet die übernommene Tor-Route ohne Analysedaten. Prüfung und Analyse schliessen sich bei ausstehenden Aufträgen aus. Ein negativer Befund sperrt weitere Online-Abrufe über den kanonischen SOCKS-Endpunkt in dieser Sitzung, bis eine erfolgreiche Wiederholungsprüfung ihn freigibt. Prüffehler erhalten die bestehende Sperre. [Umsetzungsstand](archive/2026-12-19.md#tor-paket-3)

«Blockchain-Explorer» ist eine eigene Auswahl in den Einstellungen. mempool.space ist der Standard und der einzige angebotene Explorer. Die Auswahl gilt nach «Übernehmen» für [Explorer-Links](#62-interaktionsmöglichkeiten) der laufenden Programmsitzung, auch im bereits geöffneten Lauf.

## 15. Datenschutz

Die Anwendung benötigt ausschliesslich öffentlich verfügbare Blockchain-Informationen.

Private Schlüssel, Seed-Phrasen oder andere vertrauliche Wallet-Informationen dürfen weder erforderlich sein noch abgefragt werden.

Vor der ersten Datenübermittlung an den [eingestellten Anbieter](#14-datenanbieter) erscheint pro Verbindungsart ein Hinweis. Er nennt den Anbieter und erklärt, dass ihm die abgefragten Adressen und Transaktions-IDs sowie bei direkter Verbindung die IP-Adresse bekannt werden können.

Explorer-Links und der Installationslink der Tor-Hilfe öffnen den Standardbrowser. Bei übernommenem Tor-Modus zeigt die App zuerst «Externen Link öffnen» mit der konkreten URL und einem Hinweis auf die Netzwerkeinstellungen und sichtbare IP-Adresse des Browsers. Bei Explorer-Links nennt der Dialog auch die übertragenen Transaktions- oder Blockdaten. Nur der Link im Dialog übergibt das Ziel an den Browser. [Browser-Aktion](TOR-PLAN.md#4-warnhinweis-für-externe-browser-links)

Die bereits ermittelten Daten des aktuellen Laufs bleiben auch ohne Netzwerkverbindung untersuchbar. Für Schritte, die zusätzliche Daten benötigen, gelten die [Regeln zur Fehlerbehandlung](#12-fehlerbehandlung-und-vollständigkeit).

## 16. Nicht Bestandteil der Anwendung

Folgende Funktionen sind ausdrücklich nicht Bestandteil der ersten Version:

- Individuelle Rückverfolgung einzelner Satoshis.
- Ordinal Theory.
- FIFO- oder LIFO-Herkunftsmodelle.
- Proportionale Zuordnung von Bitcoin-Beträgen.
- Taint-Analysen.
- Risikobewertung von Bitcoins oder Adressen.
- Identifizierung von Wallet-Besitzern.
- Wallet-Clustering.
- Heuristische Wechselgelderkennung.
- Weiterverfolgung von Transaktionsgebühren über Coinbase-Transaktionen hinaus.
- Berücksichtigung unbestätigter Transaktionen.
- Automatische Rückverfolgung sämtlicher Layer ohne Benutzeranforderung.
- Erstellung, Signierung oder Übermittlung von Bitcoin-Transaktionen.
- Verwaltung privater Schlüssel.

## 17. Fachliche Abnahmekriterien

Die Anwendung gilt als fachlich erfolgreich implementiert, wenn insbesondere folgende Testfälle korrekt funktionieren:

| Testfall | Erwartetes Verhalten |
|---|---|
| Ungültige Adresse oder Adresse eines anderen Netzes | Verständliche, unterscheidbare Fehlermeldung |
| Formal gültige Mainnet-Witness-Adresse mit unbekanntem Skripttyp | Suche anhand des exakten Ausgabeskripts. Eine Beschränkung der Quelle erscheint getrennt von der Adressvalidierung |
| Adresse ohne Transaktionshistorie | Leere Analyse bei vollständig ermittelter oder unabhängig verifizierter Historie |
| Leere oder lückenhafte Antwort mit nicht überprüfbarer Abdeckung | Adresshistorie bleibt nicht überprüfbar. Die reguläre Rückverfolgung bleibt gesperrt |
| Widersprüchliche Ergebnisse bei der Ermittlung der Adresshistorie | Die Anwendung weist die Vollständigkeit als nicht überprüfbar aus. Ein neuer Lauf ermittelt die Abdeckung mit dem dann neuesten von der Datenquelle gemeldeten Stichtagsblock |
| Unterbrochene Ermittlung von Layer 0 mit Teilerfolgen | Bereits ermittelte Ausgangs-Outputs des aktuellen Laufs bleiben darstellbar. Die reguläre Rückverfolgung startet erst nach vollständiger Ermittlung gemäss Abschnitt 12.1 |
| Esplora-Historie über mehrere Seiten | Der [Fortschrittsbalken](#13-performance-und-benutzerfreundlichkeit) startet bei 0 % und zählt nach Abruf der Historienseiten jede benötigte Blockliste genau einmal. «Abbrechen» ist vor und während der Blockabrufe verfügbar |
| Esplora drosselt laufende Anfragen | Die Anwendung wartet mindestens die angekündigte Dauer, wiederholt den betroffenen Abruf einmal und setzt die übrigen Anfragen mit höchstens einer laufenden Anfrage fort. Bereits erfolgreiche Antworten werden weiterverwendet. |
| Laufende Layer-Untersuchung | Der [Fortschrittsbalken](#13-performance-und-benutzerfreundlichkeit) zählt bearbeitete Inputs, auch bei einem Cache-Treffer, und verschwindet nach Abschluss oder Abbruch |
| Gemäss Quelle vollständige Historie mit abgeschlossenen Pfaden | Beide Vollständigkeitsangaben sind sichtbar. Im Prototyp ist der Abschluss mit ausgewiesenen Quelleneinschränkungen auch ohne unabhängige Verifikation möglich |
| Unabhängig verifizierte Historie bei offenen Abstammungspfaden | Die Verifikation ist sichtbar. Die Pfade und die Analyse bleiben unvollständig |
| Historie enthält einen bestätigten Spend und einen unspent Ausgangs-Output | Beide Outputs erscheinen vor der Rückverfolgung mit ihrem Status in Layer 0 und in den Details. Die Statistik zeigt «Teilweise ausgegeben», die Anzahl ausgegebener Outputs und die noch verfügbare BTC-Summe. |
| Ausgabe nach dem Stichtag oder unvollständige Historie | Spätere Ausgaben werden für diesen Lauf ignoriert. Bei unvollständiger Historie bleiben belegte Ausgaben sichtbar und nicht belegte Ausgaben unbekannt. |
| Adresse mit umfangreicher Historie | Sämtliche historischen Outputs werden ermittelt |
| Direkter Coinbase-Empfänger | Coinbase erscheint im Layer 0 |
| Transaktion mit einem Input | Lineare Rückverfolgung |
| Transaktion mit mehreren Inputs | Alle Inputs werden zurückverfolgt |
| Gemeinsamer Vorfahre | Ein Knoten mit sämtlichen zugehörigen Verbindungen |
| Zwei untersuchte Outputs einer Transaktion mit drei Inputs | Zwei eigenständige Output-Knoten mit insgesamt sechs Kanten zu den drei Vorgänger-Outputs. Die tatsächliche Input-Anzahl der Transaktion ist drei |
| Input-Anzahl vor einem Layer-Schritt | Beide Ausgangs-Outputs im Offline-Referenzgraph zeigen vor dem ersten Schritt «2 Inputs», obwohl der Graph noch keine Kanten hat. Die neu geladenen Outputs zeigen vor dem zweiten Schritt «1 Input». Die Coinbase erscheint als Endpunkt. |
| Offline-Referenzgraph mit zwei Ausgangs-Outputs, zwei gemeinsamen Vorgänger-Outputs und einem Coinbase-Output | Die Coinbase hat vier bekannte Pfade, je zwei Pfade mit zwei Schritten von jedem Ausgangs-Output. Jeder Ausgangs-Output hat einen eigenen Pfad mit null Schritten. Für den Coinbase-Output zeigt die Detailansicht einen tatsächlichen Transaktions-Input, null Kanten zu Vorgänger-Outputs und zwei anliegende Graphkanten |
| Statistik des Offline-Referenzgraphs | Die Übersicht zeigt nach dem Laden 2 Outputs, 1 Transaktionsvorkommen und 0 Kanten. Nach den Layer-Schritten zeigt sie erst 4 Outputs, 2 Transaktionsvorkommen und 4 Kanten, dann 5 Outputs, 3 Transaktionsvorkommen und 6 Kanten. Mit abgeschlossener Rückverfolgung entfällt «Vorläufig» |
| Wiederverwendete Adresse | Unterschiedliche Outputs bleiben unterscheidbar |
| Graphsuche nach einer wiederverwendeten Adresse oder mehrfach vorkommenden TXID | Alle passenden Outputs erscheinen einzeln. Nach einem Layer-Schritt umfasst die Suche auch neu gefundene Outputs. Die Auswahl zentriert den Treffer bei gleicher Zoomstufe |
| Layer 1 im Offline-Referenzgraph ausblenden | Die zwei Ausgangs-Outputs und der Coinbase-Output bleiben an ihrer Position sichtbar. Die sechs Kanten sind ausgeblendet. Die Statistik zählt weiterhin fünf Outputs und sechs Kanten. Die Auswahl eines Suchtreffers aus Layer 1 blendet ihn wieder ein und zentriert den Treffer bei gleicher Zoomstufe |
| Transaktionsgruppierung bei einem einzelnen Ausgangs-Output | Die Symbolschaltfläche links unten ist zunächst ausgegraut. Sobald ein sichtbarer Layer benachbarte Outputs desselben Transaktionsvorkommens enthält, lässt sich die Gruppierung umschalten. Die Outputs bleiben einzeln auswählbar |
| Minimap im geladenen Graphen | Die Übersicht ist auch bei kleinen Graphen standardmässig sichtbar. Der Schalter bei den Zoomschaltflächen blendet sie ein und aus. Zoom, Position und Knotenauswahl bleiben erhalten |
| Navigation mit der Minimap | Der Rahmen folgt Verschieben, Zoomen und Einpassen. Ein Klick auf einen ausserhalb des Ausschnitts liegenden Teil des Graphen zentriert ihn bei gleicher Zoomstufe und erhält die Auswahl |
| Gemeinsame Vorfahren im Offline-Referenzgraph hervorheben | In Layer 0 ist kein Output markiert. Nach dem ersten Untersuchungsschritt sind beide Vorgänger-Outputs markiert, nach dem zweiten zusätzlich die Coinbase. Bei ausgeblendetem Layer 1 bleibt nur die Markierung an der Coinbase sichtbar. Das Umschalten der Hervorhebung erhält Auswahl, Zoom, Positionen, Kanten und Kennzahlen |
| Ausgangsknoten ist gleichzeitig Vorfahre | Ein Knoten in Layer 0, sämtliche Kanten bleiben erhalten. Der eigene Null-Kanten-Pfad und die Pfade anderer Ausgangsknoten werden gezählt |
| Ausgabe innerhalb desselben Blocks | Die Kante führt zum Output der früheren Transaktion im selben Block. Der Layer ergibt sich aus der Pfadlänge |
| Stark verzweigter Graph mit mehr als 2⁶⁴ Pfaden | Exakte Pfadanzahl ohne Auflistung oder Materialisierung sämtlicher Pfade |
| Coinbase erreicht | Entsprechender Suchpfad endet |
| CoinJoin-Transaktion oder Wechselgeld-Output | Alle Inputs der erzeugenden Transaktion werden nach derselben Regel zurückverfolgt |
| Output mit Multisignatur, historischer Pay-to-Public-Key-Ausgabe oder unbekanntem Skripttyp | Die Rückverfolgung verwendet alle Inputs. Fehlt eine eindeutige Adresse, zeigt die Anwendung das Ausgabeskript |
| Auswahl eines Outputs im Graphen | Die Übersicht in den [Output-Details](#7-informationen-zu-einzelnen-knoten) zeigt den Adresstyp unter der verkürzten Adresse, sofern eine Adresse zuordenbar ist. Für den zweiten Ausgangs-Output des Offline-Referenzgraphs steht oben «Output #1 von 2» |
| Unbestätigte Transaktion | Wird nicht berücksichtigt |
| Historisch doppelte Transaktions-ID | Historische Outputs bleiben anhand von Block-Hash, Transaktionsposition und Output-Index unterscheidbar. Kann die Quelle das ausgegebene Vorkommen nicht eindeutig belegen, bleibt der Input sichtbar als «mehrdeutig» offen |
| Explorer kann die ausgewählte doppelte TXID nicht eindeutig öffnen | Die Anwendung öffnet den Block des ausgewählten Vorkommens. Falls auch dieser nicht eindeutig geöffnet werden kann, zeigt sie die Einschränkung an. Eine Verknüpfung zum anderen Vorkommen erscheint in keinem der beiden Fälle |
| Ausgabestatus zum Stichtag | Ein Output mit nachweisender Graphkante zeigt «Ausgabe belegt». Ohne diese Kante zeigt er «Ausgabestatus unbekannt», auch bei unbestätigten oder späteren Ausgaben, vorübergehenden Sperren und historischen Überschreibungen. Die Anzeige löst keine zusätzlichen historischen Abfragen aus |
| Offene, bearbeitbare Aufgaben in mehreren Layern | Die Anwendung bietet standardmässig den niedrigsten Layer mit bearbeitbaren Aufgaben an |
| Nicht auflösbare Aufgabe mit weiteren erreichbaren Vorfahren | Eine ausdrückliche Anforderung erlaubt die Untersuchung eines tieferen Layers. Die übersprungene Aufgabe bleibt im aktuellen Lauf offen und erneut untersuchbar. Die Analyse bleibt unvollständig |
| Später aufgelöster Input legt einen kürzeren Pfad frei | Die Anwendung bestimmt die betroffenen Layer und Pfadstatistiken neu und berücksichtigt die neue Zuordnung bei der Auswahl des nächsten Layers |
| Die Kette wächst nach Festlegung des Stichtags | Die Abfrage blättert bei Bedarf über Seiten mit neueren Treffern hinweg. Layer 0 enthält die passenden Outputs bis einschliesslich der Stichtagshöhe. Spätere Zahlungseingänge werden bei einem neuen Lauf mit entsprechend neuerem Stichtag berücksichtigt |
| Ein Quellenabruf für einen Input liefert einen Treffer oberhalb der Stichtagshöhe oder ohne Bestätigung | Der Input bleibt offen. Der Treffer erzeugt weder Knoten noch Kante |
| Neuer Lauf für dieselbe oder eine andere Adresse | Beim Start verschwindet der bisherige Graph samt Auswahl und Ansichtsposition. Der neue Lauf erhält seinen eigenen Stichtagsblock und Altersbezugspunkt und ermittelt Layer 0 neu |
| Neuer Lauf bei sichtbaren Analyseergebnissen | Klick und Eingabetaste öffnen nach gültiger Eingabe die Warnung. Abbrechen oder Escape erhält den bisherigen Analysestand samt Auswahl und Ansichtsposition. Nach Bestätigung und einem gegebenenfalls erforderlichen Datenschutzhinweis startet der neue Lauf |
| Der Abruf für einen neuen Lauf schlägt fehl oder wird abgebrochen | Die Ansicht zeigt den Fehler oder Abbruch und die gegebenenfalls bereits ermittelten Outputs des neuen Laufs |
| Anwendung starten oder nach einer Analyse erneut öffnen | Blockstream ist als direkter Anbieter aktiv. Das Adressfeld ist leer und es läuft keine Analyse. |
| In den Einstellungen auf Offline-Beispieldaten wechseln | «Übernehmen» füllt das Adressfeld mit der Taproot-Beispieladresse. Nach dem Analysestart erscheinen die Ausgangs-Outputs des Referenzgraphs |
| Fortsetzen einer unterbrochenen Untersuchung im selben Lauf | Teilergebnisse und offene Referenzen bleiben erhalten. Der Altersbezugspunkt bleibt gleich. Für einen unveränderten Datenstand bleiben Alterswerte und Zeitverteilungen identisch |
| Blockierter Esplora-Abruf in einem Layer-Schritt | Der Fortschrittsbalken bleibt sichtbar und der Input-Zähler bleibt bis zum Ende des Bearbeitungsversuchs gleich. Nach Abbruch und Fortsetzen ergibt sich derselbe Graph wie im ununterbrochenen Lauf |
| Zeitliche Gruppierung der Coinbase-Ergebnisse | UTC-Jahresgrenzen und Halving-Grenzen nach Blockhöhe liefern die erwarteten Gruppen. Die Coinbase des Offline-Referenzgraphs erscheint nach dem zweiten Layer-Schritt einmal unter 2024 und einmal in der Epoche ab Block 840’000 |
| Systemzeitzone `Pacific/Honolulu` | Die Einstellungen zeigen die Zeitzone schreibgeschützt. Der Graph zeigt für den Coinbase-Output `19.04.2024 14:09` und für die Ausgangs-Outputs `20.04.2024 06:59`. In den Coinbase-Details und in der Statistik erscheint `14:09` |
| Coinbase-Extremwerte bei fehlenden oder nicht mit der Blockhöhe ansteigenden Zeitstempeln | Die zeitlichen Extremwerte verwenden die bekannten Blockzeiten. Alle erreichten Coinbase-Vorkommen gehen in die Blockhöhengrenzen ein. Im Offline-Referenzgraph stimmen nach dem zweiten Layer-Schritt beide zeitlichen Extremwerte überein und beide Blockhöhengrenzen zeigen 840’000 |
| Vollständige Rückverfolgung | Alle Endpunkte des ermittelten Graphen sind Coinbase-Outputs, sämtliche Nicht-Coinbase-Knoten sind untersucht und alle Input-Referenzen sind aufgelöst |
| Wechsel des Datenanbieters in den Einstellungen während eines Laufs | Der aktuelle Lauf verwendet seinen bisherigen Anbieter auch beim Fortsetzen. Der nächste neu gestartete Online-Lauf verwendet den neu eingestellten Anbieter innerhalb derselben Programmsitzung |
| Eigene Esplora-URL für direkte Abrufe | Eine gültige öffentliche Esplora-URL oder eine URL mit privater LAN-IP wird übernommen. Eine ungültige URL wird im Dialog beanstandet. |
| Eigene Esplora-URL für Abrufe über Tor | Die App akzeptiert ein externes Ziel und lehnt eine LAN-IP ab. |
| Negative Tor-Prüfung, Timeout und erfolgreiche Wiederholung | Die Statuszeile zeigt Befund und Sperre. Start, erneuter Abruf und Fortsetzen sind gesperrt. Der Timeout erhält die Sperre auch nach Rückkehr zum selben Endpunkt. Die erfolgreiche Wiederholung gibt ihn frei. |
| Erste Online-Analyse mit einem Anbieter je Verbindungsart | Der Datenschutzhinweis nennt den Anbieter und erscheint vor der ersten Datenübermittlung. Bei direkter Verbindung weist er auch auf die sichtbare IP-Adresse hin. |
| Explorer-Auswahl und Output-Details | Die Einstellungen zeigen mempool.space als Standard. Ein Mainnet-Output mit eindeutiger TXID bietet getrennte Links zur Transaktion und zu ihrem Block. Bei Offline-Beispieldaten erscheint ein Hinweis |
| Externer Link bei aktivem Tor-Modus | Explorer- und Installationslinks zeigen die konkrete URL im Warnhinweis. Abbrechen und Escape schliessen ihn. Die Aktivierung des Dialog-Links übergibt die URL einmal an den Browser. Das gilt auch für einen vor dem Routenwechsel geladenen Graphen. |
| Netzunterbrechung während einer Programmsitzung | Bereits ermittelte Daten sind untersuchbar. Fehlende Netzwerkdaten bleiben als offen erkennbar |

## 18. Übergeordnete fachliche Prinzipien

Die gesamte Anwendung muss folgenden Prinzipien folgen:

**Objektivität:** Ausschliesslich nachweisbare Blockchain-Beziehungen verwenden.

**Vollständigkeit:** Sämtliche erreichbaren Transaktions-Inputs bis zur Coinbase berücksichtigen.

**Eindeutigkeit:** Jeden historischen Transaktions-Output als eigenständiges Objekt behandeln und Duplikate vermeiden.

**Nachvollziehbarkeit:** Jede dargestellte Abstammungsbeziehung muss anhand der Blockchain überprüfbar sein.

**Inkrementalität:** Der Benutzer bestimmt, wann der nächste Layer untersucht wird.

**Transparenz:** Fehlende Informationen, Einschränkungen und unvollständige Analysen müssen eindeutig erkennbar sein.

**Neutralität:** Keine hypothetischen Aussagen über Bitcoin-Besitzer, Satoshi-Zuordnungen oder die wirtschaftliche Herkunft einzelner Bitcoin-Beträge treffen.

Das Ergebnis soll ein eigenständiges Analysewerkzeug sein, welches die historische Genealogie von Bitcoin-Transaktionen über sämtliche erreichbaren Generationen hinweg sichtbar und nachvollziehbar macht.
