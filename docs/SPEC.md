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

Jede Kante muss einer tatsächlich in der Blockchain dokumentierten Input-Referenz entsprechen, deren historischer Vorgänger eindeutig aufgelöst ist. Eine mehrdeutige oder anderweitig offene Referenz bleibt am betroffenen Knoten sichtbar und als nicht aufgelöst gekennzeichnet.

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
3. Die Anwendung ermittelt die Adresshistorie am Stichtag. Bereits ermittelte Ausgangs-Outputs dürfen als vorläufiger Layer 0 dargestellt werden.
4. Sobald die Ermittlung den [Vollständigkeitsmassstab der Adresshistorie](#121-vollständigkeit-der-adresshistorie) erfüllt, kann der Benutzer die layerweise Rückverfolgung anfordern.
5. Die Anwendung untersucht die offenen Aufgaben des angeforderten Layers, ergänzt aufgelöste Knoten und Kanten, kennzeichnet Coinbase-Endpunkte und aktualisiert die Statistiken.
6. Als Nächstes wird standardmässig der niedrigste Layer mit offenen, bearbeitbaren Aufgaben angeboten. Der Benutzer kann ausdrücklich mit einem tieferen erreichbaren Layer fortfahren, auch wenn Aufgaben in früheren Layern nicht auflösbar sind. Übersprungene Aufgaben bleiben offen und können erneut untersucht werden.

Es erfolgt keine automatische Rückverfolgung über mehrere Layer hinweg.

Der Benutzer kann laufende Untersuchungen auch während eines Input-Abrufs unterbrechen und innerhalb derselben Programmsitzung fortsetzen. Bereits aufgelöste Inputs bleiben erhalten. Beim Fortsetzen werden nur die noch offenen Inputs erneut untersucht.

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
- Hervorgehobene Abstammungspfade.

Ein Knoten kann gleichzeitig mehrere dieser Eigenschaften besitzen.

Die verkürzte Bitcoin-Adresse dient als Hauptbeschriftung. Für Outputs ohne Adresse übernimmt das Ausgabeskript diese Funktion. Eigenschaften wie «Gemeinsamer Vorfahr» erscheinen ergänzend. Bei ausreichender Zoomstufe sind Output-Index, BTC-Betrag und Blockhöhe sichtbar, soweit diese Informationen verfügbar sind. Coinbase-Knoten zeigen zusätzlich das Blockdatum. Der angezeigte BTC-Betrag gehört zum jeweiligen Coinbase-Output.

Eine zuschaltbare Ansicht kennzeichnet benachbarte Outputs desselben historischen Transaktionsvorkommens innerhalb eines Layers durch einen gemeinsamen Rahmen mit verkürzter TXID. Jeder Output bleibt einzeln auswählbar.

### 6.2 Interaktionsmöglichkeiten

Die Graphansicht soll folgende Funktionen bereitstellen:

- Stufenloses Vergrössern und Verkleinern.
- Freies Verschieben des sichtbaren Graphenausschnitts.
- Auswahl einzelner Knoten.
- Anzeige detaillierter Knoteninformationen.
- Suche nach vollständigen Adressen und Transaktions-IDs innerhalb des geladenen Graphen. Jeder passende Output erscheint einzeln. Die Auswahl eines Treffers zentriert den Knoten bei gleicher Zoomstufe.
- Hervorhebung ausgewählter Abstammungspfade.
- Hervorhebung gemeinsamer Vorfahren.
- Hervorhebung sämtlicher Coinbase-Knoten.
- Filterung der sichtbaren Layer.
- Filterung der sichtbaren Knoten nach Eigenschaften.
- Übersicht beziehungsweise Minimap zur Navigation in grossen Graphen.
- Anpassung des sichtbaren Graphenausschnitts.
- Öffnen des ausgewählten historischen Transaktionsvorkommens in einem externen Blockchain Explorer.

Rechts unten im sichtbaren Graphenausschnitt schweben Schaltflächen zum Verkleinern, Vergrössern und Einpassen des gesamten Graphen. Die Schaltflächen zeigen Symbole und haben zugängliche Namen sowie Kurzinfos.

Wenn der Explorer bei einer mehrfach vorkommenden TXID das ausgewählte Vorkommen nicht eindeutig öffnen kann, öffnet die Anwendung stattdessen den eindeutig identifizierbaren zugehörigen Block. Ist auch dieser nicht eindeutig zu öffnen, zeigt die Anwendung die Einschränkung an. Jeder angebotene Link muss zum ausgewählten Transaktionsvorkommen oder zu dessen Block führen.

Filter dürfen ausschliesslich die Darstellung beeinflussen und nicht die zugrunde liegenden Abstammungsbeziehungen verändern.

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

Die Übersicht oben zeigt die Output-Kennung, den Layer, gegebenenfalls die Rolle im Graphen und den Betrag in BTC und Satoshis. Weitere Angaben stehen in den aufklappbaren Bereichen «Output-Eigenschaften», «Transaktion und Block», «Untersuchungsstatus», «Abstammungspfade» und «Technische Details». «Untersucht» kennzeichnet die abgeschlossene Rückverfolgung der Inputs. Ein Balken zeigt den Anteil der aufgelösten Inputs an den bekannten Input-Referenzen des Outputs. Zahlen verwenden Schweizer Tausendertrennzeichen und passende Einzahl- oder Mehrzahlformen.

### 7.1 Ausgabestatus

Standardmässig bezieht sich der Ausgabestatus auf den Blockchain-Stichtag. Die Anwendung unterscheidet:

- Ausgegeben durch eine bis zum Stichtag bestätigte Transaktion.
- Nicht ausgegeben zum Stichtag. Ein nachweislich noch nicht ausgegebener Output bleibt auch während einer vorübergehenden Sperre in dieser Kategorie.
- Nachweislich nicht ausgebbar.
- Bis zum Stichtag durch ein historisch doppeltes Transaktionsvorkommen überschrieben.
- Nicht zuverlässig bestimmbar.

Eine erst nach dem Stichtag bestätigte oder noch unbestätigte Ausgabe zählt für diesen Stichtag nicht als ausgegeben. Ein zusätzlich angezeigter Status für einen anderen Zeitpunkt muss seinen Zeitbezug ausweisen.

## 8. Statistische Auswertungen

Die Anwendung soll neben dem Graphen eine statistische Übersicht über die bisher ermittelte Transaktionsabstammung bereitstellen.

### 8.1 Allgemeine Kennzahlen

- Anzahl historischer Ausgangs-Outputs.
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
- Verteilung nach Blockhöhen.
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
- Anzahl unterschiedlicher bekannter Abstammungspfade.
- Anzahl der Ausgangsknoten, die einen bestimmten Vorfahren erreichen.
- Gemeinsame Vorfahren unterschiedlicher Ausgangsknoten.
- Verbindungen zwischen einem ausgewählten Ausgangsknoten und einer ausgewählten Coinbase.

Der Benutzer soll diese Beziehungen im Graphen visuell hervorheben können.

Ein Pfad wird durch seinen Ausgangsknoten und die geordnete Folge seiner Graphkanten bestimmt. Die leere Kantenfolge zählt als Pfad der Länge null vom Ausgangsknoten zu sich selbst. Erreichen mehrere Ausgangsknoten denselben Vorfahren, werden ihre Pfade separat gezählt.

Pfadanzahlen müssen für den bisher ermittelten Graphen exakt bestimmbar sein, auch wenn sich die Pfade nicht einzeln materialisieren, auflisten oder darstellen lassen. Für ihren Vollständigkeitsstatus gilt [Abschnitt 12](#12-fehlerbehandlung-und-vollständigkeit). Die Pfadanzahlen treffen keine Aussage über die wirtschaftliche Zuordnung von Bitcoin-Beträgen.

### 8.4 Interpretation der Beträge

Die Beträge der einzelnen Outputs sind objektive Blockchain-Daten und dürfen angezeigt werden.

Die Summe sämtlicher historischer Outputs darf jedoch nicht als Menge unterschiedlicher Bitcoins interpretiert werden, da dieselben wirtschaftlichen Werte über mehrere Transaktionen hinweg wiederholt auftreten können.

Auch der Gesamtbetrag historischer Zahlungseingänge entspricht nicht notwendigerweise dem heutigen Guthaben oder der Menge unterschiedlicher empfangener Bitcoins.

Es dürfen keine prozentualen oder absoluten Bitcoin-Beträge einzelnen Coinbase-Ursprüngen zugerechnet werden, da eine solche Zuordnung mit der gewählten Herkunftsmethode nicht eindeutig möglich ist.

## 9. Verwaltung von Analysen

Eine Analyse wird vom Start bis zum Abschluss innerhalb derselben Programmsitzung durchgeführt. Beim Beenden der Anwendung endet die Sitzung. Nach einem Neustart beginnt die Analyse von vorn.

Innerhalb einer Programmsitzung soll die Anwendung mehrere voneinander unabhängige Analysen verwalten können.

Folgende Funktionen sind erforderlich:

- Neue Analyse erstellen.
- Analyse benennen.
- Analyse aktualisieren.
- Analyse löschen.
- Analyseergebnisse exportieren.

Bereits bekannte Blockchain-Daten sollen nach Möglichkeit auch bei anderen Analysen derselben Programmsitzung wiederverwendet werden können.

## 10. Blockchain-Stichtag und Reproduzierbarkeit

Jeder Analysestand bezieht sich auf den durch seinen Stichtagsblock bestimmten Verlauf der bestätigten Bitcoin-Mainnet-Blockchain bis einschliesslich dieses Blocks.

Dazu werden mindestens folgende Informationen festgehalten:

- Zeitlicher Bezugspunkt für Altersangaben und Altersstatistiken. Beim ersten Analysestand ist dies der Zeitpunkt des Analysestarts.
- Blockhöhe des Stichtagsblocks.
- Block-Hash des Stichtagsblocks.

Der Stichtag bleibt während der Ermittlung der Adresshistorie unverändert. Berücksichtigt werden ausschliesslich Transaktionen, die auf der Kette des Stichtags bis einschliesslich des Stichtagsblocks bestätigt sind. Bei einer Unterbrechung innerhalb der Programmsitzung bleibt der zeitliche Bezugspunkt des Analysestands unverändert.

### 10.1 Aktualisierung

Eine ausdrückliche Aktualisierung erzeugt einen neuen Analysestand mit einem neuen Stichtag. Der Zeitpunkt des Aktualisierungsstarts ist sein Bezugspunkt für Altersangaben und Altersstatistiken. Frühere Analysestände behalten ihre Bezugspunkte und statistischen Werte. Für den neuen Stand werden sämtliche relevanten historischen Ausgangs-Outputs gemäss [Abschnitt 3.1](#31-ausgangspunkt-der-analyse) berücksichtigt. Bereits bekannte Daten werden wiederverwendet, soweit sie für die Kette des neuen Stichtags gültig sind. Layer-Zugehörigkeiten und Statistiken werden auf Basis des neuen Standes neu bestimmt. Für einen vorläufig ermittelten Layer 0 gilt [Abschnitt 5](#5-ablauf-einer-analyse).

### 10.2 Reorganisationen

Reorganisationen müssen auch während laufender Abfragen erkannt und berücksichtigt werden. Fällt der Stichtagsblock aus der aktiven Kette, wird der betroffene Stand als «durch Reorganisation überholt» gekennzeichnet. Er bleibt lesbar und exportierbar. Die Untersuchung dieses Standes wird angehalten. Laufende, verspätete und erneut angeforderte Abfrageergebnisse dürfen keine Daten der neuen Kette in den überholten Stand einbringen.

Solange eine laufende Abfrage keinem konsistenten Stichtagsstand zugeordnet werden kann, bleibt das betroffene Ergebnis offen. Für die Beurteilung der Adresshistorie bei Quellenbeschränkungen gilt [Abschnitt 12.1](#121-vollständigkeit-der-adresshistorie).

### 10.3 Kettenstatus ohne erneute Prüfung

Die Anwendung hält für die Dauer der Programmsitzung den zuletzt erfolgreich überprüften Kettenstatus des Stichtagsblocks und den Zeitpunkt der Prüfung fest. Ist eine erneute Prüfung nicht möglich, zeigt sie den letzten bekannten Status und seinen Prüfzeitpunkt mit dem Hinweis an, dass der aktuelle Kettenstatus momentan nicht erneut geprüft werden kann. Ohne erfolgreiche Prüfung weist sie den Kettenstatus als unbekannt aus. Aus einer früheren Prüfung darf kein aktueller Status abgeleitet werden.

Die [Nutzung lokaler Analysedaten](#15-datenschutz) bleibt möglich. Die Kennzeichnung «durch Reorganisation überholt» bleibt sichtbar, wenn die Reorganisation bereits festgestellt wurde.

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
- Blockchain-Reorganisationen.
- Unvollständige oder widersprüchliche Daten der Blockchain-Datenquelle.

CoinJoin-Transaktionen und Wechselgeld-Outputs werden wie gewöhnliche Transaktionen behandelt. Es erfolgen keine heuristischen Zuordnungen.

## 12. Fehlerbehandlung und Vollständigkeit

Die Anwendung muss zwischen folgenden Zuständen unterscheiden können:

- Noch nicht untersucht.
- Untersuchung läuft.
- Erfolgreich untersucht.
- Coinbase-Endpunkt erreicht.
- Vorübergehend nicht abrufbar.
- Nicht eindeutig auflösbar.

Offene Inputs bleiben innerhalb der Programmsitzung sichtbar und erneut untersuchbar, auch wenn der Benutzer spätere Layer untersuchen lässt. Ein fehlender Datensatz, eine fehlgeschlagene Abfrage, eine unterbrochene Internetverbindung oder ein nicht aufgelöster Input zählen weder als regulärer Endpunkt noch als erfolgreiche Untersuchung.

Fehlgeschlagene Untersuchungen sollen wiederholt werden können.

Bei einem Fehler oder einer unterbrochenen Untersuchung bleiben bereits erfolgreich ermittelte Daten innerhalb der laufenden Programmsitzung erhalten.

Ein Nicht-Coinbase-Knoten ist vollständig untersucht, sobald alle Inputs seiner erzeugenden Transaktion eindeutig aufgelöst und als Kanten erfasst sind. Ein nachgewiesener Coinbase-Endpunkt benötigt keine weitere Untersuchung.

### 12.1 Vollständigkeit der Adresshistorie

Die Anwendung ermittelt die Adresshistorie am festen [Blockchain-Stichtag](#10-blockchain-stichtag-und-reproduzierbarkeit) vollständig im Rahmen der Möglichkeiten der verwendeten Datenquelle und prüft die Abfrageergebnisse auf Konsistenz. Sie erkennt unvollständige oder widersprüchliche Ergebnisse und wiederholt betroffene Abfragen bei Bedarf. Kann sie die Abdeckung für den Stichtag nicht ausreichend feststellen, weist sie die Vollständigkeit als nicht überprüfbar aus.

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
- Der Benutzer erhält eine nachvollziehbare Fortschrittsanzeige. Bei einem Layer-Schritt zeigt sie die Anzahl bearbeiteter Outputs bezogen auf die zu Beginn offenen Outputs dieses Layers. Sie weist aus, wie viele der bearbeiteten Outputs weiterhin offen sind. Ein während der Bearbeitung unterbrochener Output zählt zu den bearbeiteten und weiterhin offenen Outputs.
- Laufende Untersuchungen können unterbrochen werden.
- Bereits ermittelte Blockchain-Daten werden wiederverwendet.
- Redundante Datenabfragen werden möglichst vermieden.
- Einschränkungen der öffentlichen Datenquelle werden berücksichtigt.
- Umfangreiche Graphen bleiben navigierbar.
- Die sichtbare Darstellung kann bei grossen Graphen vereinfacht werden.
- Eine vereinfachte Darstellung darf nicht zum Verlust ermittelter Abstammungsbeziehungen führen.
- Die Anwendung darf keine Knoten oder Suchpfade stillschweigend aufgrund ihrer Anzahl oder Tiefe ausschliessen.

Die Anwendung soll auf eine vollständige Rückverfolgung ausgelegt sein, auch wenn diese aufgrund der verfügbaren Ressourcen oder der öffentlichen Datenquelle nicht bei jeder Adresse praktisch erreichbar ist.

Bei Ressourcenerschöpfung ist die Einschränkung sichtbar. Bereits erfolgreich ermittelte Daten und der Untersuchungsfortschritt bleiben innerhalb der Programmsitzung erhalten. Offene Arbeiten bleiben im Vollständigkeitsstatus erkennbar. Die Analyse bleibt unvollständig, solange erforderliche Untersuchungen offen sind.

Die Leistungsabnahme verwendet reproduzierbare Testgraphen unterschiedlicher Dichte mit vorläufig 1'000, 10'000 und 100'000 Knoten. Ein Graph mit 1'000'000 Knoten dient optional als zusätzlicher Belastungstest. Die Reaktionsfähigkeit der Benutzeroberfläche bei Navigation, Filterung und Unterbrechen laufender Untersuchungen wird unabhängig von Netzwerkwartezeiten geprüft. Referenzhardware, reproduzierbare Testdaten und verbindliche Leistungsgrenzen werden im Rahmen der Implementierung festgelegt und dokumentiert.

## 14. Exportfunktionen

Der Benutzer soll folgende Inhalte exportieren können:

- Vollständiger bisher ermittelter Abstammungsgraph.
- Liste sämtlicher ermittelter Knoten.
- Liste sämtlicher Graphverbindungen.
- Liste sämtlicher erreichter Coinbase-Transaktionen.
- Statistische Auswertungen.
- Ausgewählte Abstammungspfade.
- Grafische Darstellung des Graphen.

Der vollständige Datenexport enthält sämtliche bisher ermittelten Knoten und Kanten sowie offene und nicht auflösbare Input-Referenzen, unabhängig von den aktuellen Ansichtsfiltern. Grafik- und Pfadexporte dürfen ausgewählte Ausschnitte enthalten und weisen ihren Umfang aus.

Jeder Export enthält den Blockchain-Stichtag, die getrennten Vollständigkeitsangaben und den [Gesamtstatus](#122-vollständigkeit-der-abstammungspfade-und-gesamtstatus) des exportierten Analysestands. Bei einem durch Reorganisation überholten Stand bleibt auch diese Kennzeichnung erhalten.

## 15. Datenschutz

Die Anwendung benötigt ausschliesslich öffentlich verfügbare Blockchain-Informationen.

Private Schlüssel, Seed-Phrasen oder andere vertrauliche Wallet-Informationen dürfen weder erforderlich sein noch abgefragt werden.

Vor der ersten Online-Analyse und bei einem Wechsel des Datenanbieters erscheint vor der ersten Übermittlung ein Hinweis zum Anbieter und dazu, dass die abgefragten Adressen und Transaktions-IDs diesem bekannt werden können.

Die in der laufenden Programmsitzung bereits ermittelten Analysedaten bleiben auch ohne Netzwerkverbindung untersuchbar. Für Schritte, die zusätzliche Daten benötigen, gelten die [Regeln zur Fehlerbehandlung](#12-fehlerbehandlung-und-vollständigkeit).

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
| Widersprüchliche Ergebnisse bei der Ermittlung der Adresshistorie | Die Anwendung erkennt den Widerspruch und fragt bei Bedarf erneut ab. Sie weist die Historie erst als vollständig aus, wenn die Abdeckung am ursprünglichen Stichtag ausreichend festgestellt ist |
| Unterbrochene Ermittlung von Layer 0 mit Teilerfolgen | Bereits ermittelte Ausgangs-Outputs bleiben innerhalb der laufenden Sitzung darstellbar. Die reguläre Rückverfolgung startet erst nach vollständiger Ermittlung gemäss Abschnitt 12.1 |
| Gemäss Quelle vollständige Historie mit abgeschlossenen Pfaden | Beide Vollständigkeitsangaben sind sichtbar. Im Prototyp ist der Abschluss mit ausgewiesenen Quelleneinschränkungen auch ohne unabhängige Verifikation möglich |
| Unabhängig verifizierte Historie bei offenen Abstammungspfaden | Die Verifikation ist sichtbar. Die Pfade und die Analyse bleiben unvollständig |
| Adresse mit historischen Spent-Outputs | Sämtliche Outputs werden berücksichtigt |
| Adresse mit Unspent-Outputs | Sämtliche Outputs werden berücksichtigt |
| Adresse mit umfangreicher Historie | Sämtliche historischen Outputs werden ermittelt |
| Direkter Coinbase-Empfänger | Coinbase erscheint im Layer 0 |
| Transaktion mit einem Input | Lineare Rückverfolgung |
| Transaktion mit mehreren Inputs | Alle Inputs werden zurückverfolgt |
| Gemeinsamer Vorfahre | Ein Knoten mit sämtlichen zugehörigen Verbindungen |
| Zwei untersuchte Outputs einer Transaktion mit drei Inputs | Zwei eigenständige Output-Knoten mit insgesamt sechs Kanten zu den drei Vorgänger-Outputs. Die tatsächliche Input-Anzahl der Transaktion ist drei |
| Offline-Referenzgraph mit zwei Ausgangs-Outputs, zwei gemeinsamen Vorgänger-Outputs und einem Coinbase-Output | Die Coinbase hat vier bekannte Pfade, je zwei Pfade mit zwei Schritten von jedem Ausgangs-Output. Jeder Ausgangs-Output hat einen eigenen Pfad mit null Schritten. Für den Coinbase-Output zeigt die Detailansicht einen tatsächlichen Transaktions-Input, null Kanten zu Vorgänger-Outputs und zwei anliegende Graphkanten |
| Statistik des Offline-Referenzgraphs | Die Übersicht zeigt nach dem Laden 2 Outputs, 1 Transaktionsvorkommen und 0 Kanten. Nach den Layer-Schritten zeigt sie erst 4 Outputs, 2 Transaktionsvorkommen und 4 Kanten, dann 5 Outputs, 3 Transaktionsvorkommen und 6 Kanten. Mit abgeschlossener Rückverfolgung entfällt «Vorläufig» |
| Wiederverwendete Adresse | Unterschiedliche Outputs bleiben unterscheidbar |
| Graphsuche nach einer wiederverwendeten Adresse oder mehrfach vorkommenden TXID | Alle passenden Outputs erscheinen einzeln. Nach einem Layer-Schritt umfasst die Suche auch neu gefundene Outputs. Die Auswahl zentriert den Treffer bei gleicher Zoomstufe |
| Ausgangsknoten ist gleichzeitig Vorfahre | Ein Knoten in Layer 0, sämtliche Kanten bleiben erhalten. Der eigene Null-Kanten-Pfad und die Pfade anderer Ausgangsknoten werden gezählt |
| Ausgabe innerhalb desselben Blocks | Die Kante führt zum Output der früheren Transaktion im selben Block. Der Layer ergibt sich aus der Pfadlänge |
| Stark verzweigter Graph mit mehr als 2⁶⁴ Pfaden | Exakte Pfadanzahl ohne Auflistung oder Materialisierung sämtlicher Pfade |
| Coinbase erreicht | Entsprechender Suchpfad endet |
| CoinJoin-Transaktion | Sämtliche beteiligten Inputs werden berücksichtigt |
| Output ohne Adresse | Darstellung anhand des Ausgabeskripts |
| Unbestätigte Transaktion | Wird nicht berücksichtigt |
| Historisch doppelte Transaktions-ID | Die Vorkommen sind separat identifizierbar. Die Kante führt nur bei eindeutiger Auflösung zum korrekten historischen Output. Eine mehrdeutige Referenz bleibt sichtbar und offen |
| Explorer kann die ausgewählte doppelte TXID nicht eindeutig öffnen | Die Anwendung öffnet den Block des ausgewählten Vorkommens. Falls auch dieser nicht eindeutig geöffnet werden kann, zeigt sie die Einschränkung an. Eine Verknüpfung zum anderen Vorkommen erscheint in keinem der beiden Fälle |
| Ausgabestatus zum Stichtag | Bestätigte Ausgabe, noch nicht ausgegebener Output, nachweisliche Unausgebbarkeit, historische Überschreibung und unbekannter Status sind unterscheidbar. Spätere und unbestätigte Ausgaben zählen für den Stichtag nicht |
| Vorübergehend gesperrter Output | Der nachweislich noch nicht ausgegebene Output wird als «nicht ausgegeben» ausgewiesen |
| Offene, bearbeitbare Aufgaben in mehreren Layern | Die Anwendung bietet standardmässig den niedrigsten Layer mit bearbeitbaren Aufgaben an |
| Nicht auflösbare Aufgabe mit weiteren erreichbaren Vorfahren | Eine ausdrückliche Anforderung erlaubt die Untersuchung eines tieferen Layers. Die übersprungene Aufgabe bleibt innerhalb der Sitzung offen und erneut untersuchbar. Die Analyse bleibt unvollständig |
| Später aufgelöster Input legt einen kürzeren Pfad frei | Die Anwendung bestimmt die betroffenen Layer und Pfadstatistiken neu und berücksichtigt die neue Zuordnung bei der Auswahl des nächsten Layers |
| Aktive Kette wächst während der Ermittlung der Adresshistorie | Die Abfrage bleibt auf den ursprünglichen Stichtag bezogen. Spätere Zahlungseingänge erscheinen erst in einem ausdrücklich aktualisierten Stand |
| Reorganisation verdrängt den Stichtagsblock während laufender Abfragen | Der überholte Stand bleibt lesbar und exportierbar. Die Untersuchung hält an. Auch verspätete Antworten bringen keine Daten der neuen Kette in den alten Stand ein |
| Reorganisation oberhalb des Stichtags macht eine Seitenposition ungültig | Der Stichtag bleibt bestehen. Die Adresshistorie gilt erst nach erneut überprüfter Abdeckung als vollständig |
| Ausdrückliche Aktualisierung mit verändertem Layer 0 | Der alte Stand bleibt erhalten. Der neue Stand berücksichtigt neue Ausgangs-Outputs, übernimmt nur für den neuen Stichtag gültige bekannte Daten und bestimmt Layer und Statistiken neu |
| Ausdrückliche Aktualisierung zu einem späteren Zeitpunkt | Der neue Stand verwendet den Zeitpunkt des Aktualisierungsstarts für das Alter. Der bisherige Stand behält seinen Bezugspunkt und seine statistischen Werte |
| Fortsetzen einer unterbrochenen Untersuchung innerhalb derselben Programmsitzung | Teilergebnisse und offene Referenzen bleiben erhalten. Der Altersbezugspunkt bleibt gleich. Für einen unveränderten Datenstand bleiben Alterswerte und Zeitverteilungen identisch |
| Zeitliche Gruppierung der Coinbase-Ergebnisse | UTC-Jahresgrenzen und Halving-Grenzen nach Blockhöhe liefern die erwarteten Gruppen. Die Coinbase des Offline-Referenzgraphs erscheint nach dem zweiten Layer-Schritt einmal unter 2024 und einmal in der Epoche ab Block 840’000 |
| Coinbase-Extremwerte bei fehlenden oder nicht mit der Blockhöhe ansteigenden Zeitstempeln | Die zeitlichen Extremwerte verwenden die bekannten Blockzeiten. Alle erreichten Coinbase-Vorkommen gehen in die Blockhöhengrenzen ein. Im Offline-Referenzgraph stimmen nach dem zweiten Layer-Schritt beide zeitlichen Extremwerte überein und beide Blockhöhengrenzen zeigen 840’000 |
| Vollständige Rückverfolgung | Alle Endpunkte des ermittelten Graphen sind Coinbase-Outputs, sämtliche Nicht-Coinbase-Knoten sind untersucht und alle Input-Referenzen sind aufgelöst |
| Vollständiger Datenexport einer unvollständigen Analyse mit aktiven Ansichtsfiltern | Alle bisher ermittelten Knoten, Kanten und offenen Referenzen werden exportiert. Stichtag und getrennte Vollständigkeitsangaben sind enthalten |
| Grafik- oder Pfadexport eines Ausschnitts | Der Ausschnitt ist erkennbar. Stichtag und Vollständigkeitsangaben sind enthalten |
| Reproduzierbare Testgraphen mit verschiedenen Grössen und Dichten | Navigation, Filterung und Unterbrechen erfüllen auf der dokumentierten Referenzhardware die festgelegten Leistungsgrenzen. Die Messung erfolgt unabhängig von Netzwerkwartezeiten |
| Ressourcenerschöpfung | Einschränkung und offene Arbeiten sind sichtbar. Bereits ermittelte Ergebnisse und der Untersuchungsfortschritt bleiben innerhalb der Programmsitzung erhalten. Offene Arbeiten schliessen den Status «vollständig» aus |
| Erste Online-Analyse oder Anbieterwechsel | Der Datenschutzhinweis erscheint vor der ersten Datenübermittlung an den jeweiligen Anbieter |
| Netzunterbrechung während einer Programmsitzung | Bereits ermittelte Daten sind untersuchbar. Fehlende Netzwerkdaten bleiben als offen erkennbar |
| Kettenstatus kann offline nicht erneut geprüft werden | Der letzte bekannte Kettenstatus erscheint mit Zeitpunkt und Hinweis auf die fehlende aktuelle Prüfung. Eine zuvor festgestellte Reorganisation bleibt gekennzeichnet |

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
