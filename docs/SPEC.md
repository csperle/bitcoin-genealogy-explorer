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
- Ausschliessliche Berücksichtigung bestätigter Transaktionen.
- Berücksichtigung ausgegebener (Spent) und nicht ausgegebener (Unspent) Transaktions-Outputs.
- Vollständige Rückverfolgung aller beteiligten Transaktions-Inputs.
- Beendigung jedes Suchpfades an einer Coinbase-Transaktion.
- Ausschliessliche Darstellung als gerichteter Graph.
- Layerweise Rückverfolgung auf ausdrückliche Benutzeranforderung.
- Keine grundsätzlich festgelegte maximale Suchtiefe.
- Lokales Speichern und Fortsetzen von Analysen.
- Keine Notwendigkeit zur Eingabe privater Schlüssel oder zur Verbindung mit einer Wallet.

## 3. Fachliche Rückverfolgungslogik

### 3.1 Ausgangspunkt der Analyse

Der Benutzer gibt eine gültige Bitcoin-Adresse ein.

Die Anwendung ermittelt sämtliche historischen, bestätigten Transaktionen, welche mindestens einen Output enthalten, der dem Ausgabeskript der eingegebenen Bitcoin-Adresse entspricht.

Alle entsprechenden Outputs bilden die Ausgangspunkte der Analyse und werden dem Layer 0 zugeordnet.

Dabei gelten folgende Regeln:

- Es werden sämtliche historischen Zahlungseingänge berücksichtigt.
- Es spielt keine Rolle, ob die jeweiligen Outputs bereits ausgegeben wurden.
- Mehrere Outputs derselben Transaktion werden separat berücksichtigt.
- Transaktionen, in denen die gesuchte Adresse ausschliesslich auf der Input-Seite vorkommt, begründen keine neuen Ausgangspunkte.
- Die vollständige verfügbare Transaktionshistorie der Adresse muss berücksichtigt werden.

### 3.2 Rückverfolgung der Herkunft

Für jeden untersuchten Output wird die Transaktion betrachtet, durch welche dieser Output entstanden ist.

Anschliessend werden sämtliche Inputs dieser Transaktion untersucht. Jeder Input verweist auf einen konkreten Output einer vorhergehenden Transaktion.

Diese vorhergehenden Outputs bilden die nächsten Knoten des Abstammungsgraphen.

Der Vorgang wird wiederholt, bis sämtliche erreichbaren Suchpfade an Coinbase-Transaktionen enden.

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

Ein historischer Output muss eindeutig identifizierbar sein. Dabei sind auch historische Sonderfälle identischer Transaktions-IDs zu berücksichtigen.

Dieselbe Adresse darf mehrfach im Graphen erscheinen, sofern es sich um unterschiedliche Outputs handelt.

Derselbe historische Output darf hingegen nur einmal im Graphen vorkommen.

### 4.2 Kanten

Eine gerichtete Kante repräsentiert die Abstammungsbeziehung zwischen einem untersuchten Output und einem Vorgänger-Output, der als Input in der erzeugenden Transaktion verwendet wurde.

Die Pfeilrichtung entspricht der Rückverfolgungsrichtung von der Gegenwart in die Vergangenheit.

Jede Kante muss einer tatsächlich in der Blockchain dokumentierten Input-Referenz entsprechen.

Den Kanten werden keine hypothetischen Bitcoin-Beträge zugeordnet.

### 4.3 Gemeinsame Vorfahren

Mehrere Suchpfade können auf denselben historischen Output treffen.

In diesem Fall wird der betreffende Knoten nicht erneut angelegt. Stattdessen werden sämtliche Verbindungen zu diesem gemeinsamen Knoten dargestellt.

Ein bereits untersuchter Output muss nicht erneut zurückverfolgt werden.

Die Graphstruktur muss sämtliche tatsächlich bestehenden Abstammungsbeziehungen erhalten.

### 4.4 Layer

Die Rückverfolgung wird in Generationen beziehungsweise Layer unterteilt:

- Layer 0: Sämtliche historischen Outputs der eingegebenen Adresse.
- Layer 1: Sämtliche direkten Vorgänger-Outputs aus den erzeugenden Transaktionen des Layer 0.
- Layer 2: Sämtliche weiteren direkten Vorgänger-Outputs aus Layer 1.
- Layer n: Entsprechend weitere Generationen der Transaktionsabstammung.

Ein Output kann über unterschiedlich lange Pfade erreicht werden.

Seine Layer-Zugehörigkeit entspricht der kürzesten Entfernung zu einem beliebigen Ausgangsknoten.

Verbindungen zwischen nicht unmittelbar aufeinanderfolgenden Layern sowie Verbindungen innerhalb desselben Layers sind zulässig.

Auch ein Ausgangsknoten kann gleichzeitig ein historischer Vorfahre eines anderen Ausgangsknotens sein.

Die gesamte Abstammungsstruktur bildet einen gerichteten azyklischen Graphen (DAG) und keinen klassischen Baum.

## 5. Ablauf einer Analyse

1. Der Benutzer gibt eine Bitcoin-Adresse ein.
2. Die Anwendung überprüft die Gültigkeit der Adresse.
3. Sämtliche historischen bestätigten Outputs der Adresse werden ermittelt.
4. Die Ausgangsknoten werden als Layer 0 dargestellt.
5. Der Benutzer fordert über eine entsprechende Funktion den nächsten Layer an.
6. Sämtliche noch nicht untersuchten Knoten des betreffenden Layers werden verarbeitet.
7. Neu entdeckte Knoten und Verbindungen werden dem Graphen hinzugefügt.
8. Erreichte Coinbase-Knoten werden als Endpunkte gekennzeichnet.
9. Die statistischen Auswertungen werden aktualisiert.
10. Die Anwendung wartet auf die nächste Benutzeranforderung.

Es erfolgt keine automatische Rückverfolgung über mehrere Layer hinweg.

Der Benutzer kann die Analyse jederzeit unterbrechen, speichern und zu einem späteren Zeitpunkt fortsetzen.

Ein Layer gilt erst dann als vollständig verarbeitet, wenn sämtliche zu untersuchenden Knoten dieses Layers erfolgreich verarbeitet wurden.

## 6. Graphische Darstellung

Der gerichtete Graph bildet das zentrale Element der Benutzeroberfläche.

Die Ausgangsknoten sollen sich grundsätzlich oben befinden. Die historische Rückverfolgung soll sich nach unten in Richtung Vergangenheit entwickeln.

### 6.1 Visuelle Unterscheidung

Folgende Elemente sollen eindeutig unterscheidbar sein:

- Ausgangsknoten der untersuchten Adresse.
- Historische Zwischenknoten.
- Coinbase-Endpunkte.
- Noch nicht untersuchte Knoten.
- Vollständig untersuchte Knoten.
- Knoten mit fehlenden oder nicht auflösbaren Informationen.
- Ausgewählte Knoten.
- Hervorgehobene Abstammungspfade.

Ein Knoten kann gleichzeitig mehrere dieser Eigenschaften besitzen.

### 6.2 Interaktionsmöglichkeiten

Die Graphansicht soll folgende Funktionen bereitstellen:

- Stufenloses Vergrössern und Verkleinern.
- Freies Verschieben des sichtbaren Graphenausschnitts.
- Auswahl einzelner Knoten.
- Anzeige detaillierter Knoteninformationen.
- Suche nach Adressen und Transaktions-IDs innerhalb des Graphen.
- Hervorhebung ausgewählter Abstammungspfade.
- Hervorhebung gemeinsamer Vorfahren.
- Hervorhebung sämtlicher Coinbase-Knoten.
- Filterung der sichtbaren Layer.
- Filterung der sichtbaren Knoten nach Eigenschaften.
- Übersicht beziehungsweise Minimap zur Navigation in grossen Graphen.
- Anpassung des sichtbaren Graphenausschnitts.
- Öffnen einer ausgewählten Transaktion in einem externen Blockchain Explorer.

Filter dürfen ausschliesslich die Darstellung beeinflussen und nicht die zugrunde liegenden Abstammungsbeziehungen verändern.

Beim Hinzufügen neuer Layer soll die bisherige Anordnung des Graphen möglichst stabil bleiben.

## 7. Informationen zu einzelnen Knoten

Für jeden Transaktions-Output sollen, soweit verfügbar, folgende Informationen angezeigt werden:

- Vollständige Bitcoin-Adresse.
- Transaktions-ID.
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
- Spent- beziehungsweise Unspent-Status.
- Anzahl der Inputs der erzeugenden Transaktion.
- Anzahl der Outputs der erzeugenden Transaktion.
- Zugehörigkeit zu einem Layer.
- Untersuchungsstatus.
- Zugehörigkeit zu den bisher ermittelten Abstammungspfaden.
- Entfernung zu den Ausgangsknoten.

Falls einem Output keine eindeutige Bitcoin-Adresse zugeordnet werden kann, soll stattdessen eine geeignete Darstellung des Ausgabeskripts erfolgen.

Fehlende Informationen dürfen nicht durch Vermutungen ersetzt werden.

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
- Anzahl erreichter Coinbase-Outputs.
- Anzahl unterschiedlicher erreichter Coinbase-Transaktionen.
- Anzahl unterschiedlicher erreichter Coinbase-Blöcke.
- Aktueller Untersuchungs-Layer.
- Tiefster bisher erreichter Layer.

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
- Durchschnittliches und medianes Alter der unterschiedlichen Coinbase-Transaktionen.

Die zeitlichen Auswertungen basieren auf den in der Blockchain enthaltenen Blockzeitstempeln.

Die Anzahl der Coinbase-Outputs, Coinbase-Transaktionen und Coinbase-Blöcke muss getrennt ausgewiesen werden.

### 8.3 Pfadanalysen

Für einzelne Knoten und insbesondere für Coinbase-Endpunkte sollen folgende Informationen ermittelt werden können:

- Kürzester bekannter Abstammungspfad zu einem Ausgangsknoten.
- Längster bisher bekannter Abstammungspfad.
- Anzahl unterschiedlicher bekannter Abstammungspfade.
- Anzahl der Ausgangsknoten, die einen bestimmten Vorfahren erreichen.
- Gemeinsame Vorfahren unterschiedlicher Ausgangsknoten.
- Verbindungen zwischen einem ausgewählten Ausgangsknoten und einer ausgewählten Coinbase.

Der Benutzer soll diese Beziehungen im Graphen visuell hervorheben können.

Die Anwendung muss auch mit einer sehr grossen Anzahl möglicher Abstammungspfade umgehen können, ohne sämtliche Pfade gleichzeitig darstellen oder einzeln auflisten zu müssen.

### 8.4 Interpretation der Beträge

Die Beträge der einzelnen Outputs sind objektive Blockchain-Daten und dürfen angezeigt werden.

Die Summe sämtlicher historischer Outputs darf jedoch nicht als Menge unterschiedlicher Bitcoins interpretiert werden, da dieselben wirtschaftlichen Werte über mehrere Transaktionen hinweg wiederholt auftreten können.

Auch der Gesamtbetrag historischer Zahlungseingänge entspricht nicht notwendigerweise dem heutigen Guthaben oder der Menge unterschiedlicher empfangener Bitcoins.

Es dürfen keine prozentualen oder absoluten Bitcoin-Beträge einzelnen Coinbase-Ursprüngen zugerechnet werden, da eine solche Zuordnung mit der gewählten Herkunftsmethode nicht eindeutig möglich ist.

## 9. Verwaltung von Analysen

Die Anwendung soll mehrere voneinander unabhängige Analysen verwalten können.

Folgende Funktionen sind erforderlich:

- Neue Analyse erstellen.
- Bestehende Analyse öffnen.
- Analyse benennen.
- Analyse speichern.
- Unterbrochene Analyse fortsetzen.
- Analyse aktualisieren.
- Analyse löschen.
- Analyseergebnisse exportieren.

Beim Speichern müssen sämtliche bisher ermittelten Knoten, Verbindungen, Ausgangspunkte und Untersuchungszustände erhalten bleiben.

Bereits bekannte Blockchain-Daten sollen nach Möglichkeit auch bei anderen Analysen wiederverwendet werden können.

## 10. Blockchain-Stichtag und Reproduzierbarkeit

Jede Analyse bezieht sich auf einen definierten Zustand der bestätigten Bitcoin-Blockchain.

Dazu sollen mindestens folgende Informationen festgehalten werden:

- Zeitpunkt des Analysestarts.
- Blockhöhe zum Zeitpunkt des Analysestarts.
- Block-Hash zum Zeitpunkt des Analysestarts.

Neue Zahlungseingänge nach diesem Stichtag dürfen eine bestehende Analyse nicht unbemerkt verändern.

Der Benutzer soll eine Analyse ausdrücklich aktualisieren können.

Blockchain-Reorganisationen, welche die Gültigkeit bereits untersuchter Transaktionen beeinflussen, müssen erkannt und entsprechend behandelt werden.

Zeitabhängige Informationen wie der aktuelle Spent-Status müssen eindeutig zeitlich eingeordnet werden.

Falls die verwendete öffentliche Datenquelle keine vollständig konsistente historische Momentaufnahme gewährleisten kann, muss diese Einschränkung kenntlich gemacht werden.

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

Ein fehlender Datensatz, eine fehlgeschlagene Abfrage oder eine unterbrochene Internetverbindung darf niemals als reguläres Ende eines Suchpfades interpretiert werden.

Fehlgeschlagene Untersuchungen sollen wiederholt werden können.

Bereits erfolgreich ermittelte Daten dürfen bei einem Fehler oder Programmabbruch nicht verloren gehen.

Eine Analyse darf ausschliesslich dann als vollständig abgeschlossen bezeichnet werden, wenn:

- Sämtliche historischen Ausgangs-Outputs zum Analyse-Stichtag ermittelt wurden.
- Sämtliche erreichbaren Nicht-Coinbase-Knoten vollständig untersucht wurden.
- Sämtliche verbleibenden Endpunkte Coinbase-Outputs sind.
- Keine offenen oder nicht auflösbaren Abstammungsbeziehungen bestehen.

Sämtliche statistischen Auswertungen einer noch nicht abgeschlossenen Analyse sind als vorläufig zu kennzeichnen.

## 13. Performance und Benutzerfreundlichkeit

Die Anwendung muss berücksichtigen, dass sich bei der historischen Rückverfolgung sehr grosse Graphen ergeben können.

Daraus ergeben sich folgende Anforderungen:

- Die Benutzeroberfläche bleibt während laufender Untersuchungen bedienbar.
- Der Benutzer erhält eine nachvollziehbare Fortschrittsanzeige.
- Laufende Untersuchungen können unterbrochen werden.
- Bereits ermittelte Blockchain-Daten werden wiederverwendet.
- Redundante Datenabfragen werden möglichst vermieden.
- Einschränkungen der öffentlichen Datenquelle werden berücksichtigt.
- Umfangreiche Graphen bleiben navigierbar.
- Die sichtbare Darstellung kann bei grossen Graphen vereinfacht werden.
- Eine vereinfachte Darstellung darf nicht zum Verlust ermittelter Abstammungsbeziehungen führen.
- Die Anwendung darf keine Knoten oder Suchpfade stillschweigend aufgrund ihrer Anzahl oder Tiefe ausschliessen.

Die Anwendung soll auf eine vollständige Rückverfolgung ausgelegt sein, auch wenn diese aufgrund der verfügbaren Ressourcen oder der öffentlichen Datenquelle nicht bei jeder Adresse praktisch erreichbar ist.

## 14. Exportfunktionen

Der Benutzer soll folgende Inhalte exportieren können:

- Vollständiger bisher ermittelter Abstammungsgraph.
- Liste sämtlicher ermittelter Knoten.
- Liste sämtlicher Graphverbindungen.
- Liste sämtlicher erreichter Coinbase-Transaktionen.
- Statistische Auswertungen.
- Ausgewählte Abstammungspfade.
- Grafische Darstellung des Graphen.

Exportierte Analysedaten sollen den Blockchain-Stichtag und den Vollständigkeitsstatus der Analyse enthalten.

## 15. Datenschutz

Die Anwendung benötigt ausschliesslich öffentlich verfügbare Blockchain-Informationen.

Private Schlüssel, Seed-Phrasen oder andere vertrauliche Wallet-Informationen dürfen weder erforderlich sein noch abgefragt werden.

Der Benutzer soll darauf hingewiesen werden, dass bei Verwendung einer öffentlichen Blockchain-Datenquelle die abgefragten Adressen und Transaktions-IDs dem jeweiligen Anbieter bekannt werden können.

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
| Ungültige Adresse | Verständliche Fehlermeldung |
| Adresse ohne Transaktionshistorie | Leere Analyse |
| Adresse mit historischen Spent-Outputs | Sämtliche Outputs werden berücksichtigt |
| Adresse mit Unspent-Outputs | Sämtliche Outputs werden berücksichtigt |
| Adresse mit umfangreicher Historie | Sämtliche historischen Outputs werden ermittelt |
| Direkter Coinbase-Empfänger | Coinbase erscheint im Layer 0 |
| Transaktion mit einem Input | Lineare Rückverfolgung |
| Transaktion mit mehreren Inputs | Alle Inputs werden zurückverfolgt |
| Gemeinsamer Vorfahre | Ein Knoten mit sämtlichen zugehörigen Verbindungen |
| Mehrere Outputs derselben Transaktion | Jeder Output bildet einen eigenen Knoten |
| Wiederverwendete Adresse | Unterschiedliche Outputs bleiben unterscheidbar |
| Ausgangsknoten ist gleichzeitig Vorfahre | Keine Duplikate, sämtliche Kanten bleiben erhalten |
| Coinbase erreicht | Entsprechender Suchpfad endet |
| CoinJoin-Transaktion | Sämtliche beteiligten Inputs werden berücksichtigt |
| Output ohne Adresse | Darstellung anhand des Ausgabeskripts |
| Unbestätigte Transaktion | Wird nicht berücksichtigt |
| Historisch doppelte Transaktions-ID | Korrekte historische Zuordnung oder ausdrückliche Kennzeichnung als nicht auflösbar |
| Fehlgeschlagene Datenabfrage | Suchpfad bleibt unvollständig |
| Blockchain-Reorganisation | Betroffene Daten werden erkannt |
| Programmabbruch | Analyse kann fortgesetzt werden |
| Vollständige Rückverfolgung | Sämtliche Suchpfade enden nachweislich an Coinbase-Transaktionen |
| Export einer unvollständigen Analyse | Unvollständigkeitsstatus bleibt erhalten |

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
