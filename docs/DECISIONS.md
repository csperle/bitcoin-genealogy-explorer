# Technische Entscheidungen

## Rust-Grundgerüst

Ein Cargo-Paket enthält ein Bibliotheksziel für die Engine und ein Binärziel für die Desktop-App. Die Engine verwendet rust-bitcoin für Bitcoin-Datentypen und num-bigint für exakte Pfadanzahlen. Die Desktop-App formatiert Blockzeitstempel mit Chrono in UTC.

Das [Manifest](../Cargo.toml) verwendet `eframe` und `egui_kittest` aus derselben Versionsreihe (0.38). Die für Linux benötigten Fenster-, Rendering- und Integrationsfeatures sind explizit aktiviert. Die [Toolchain-Datei](../rust-toolchain.toml) wählt den stabilen Rust-Kanal mit Clippy und rustfmt. [eframe-Features](https://docs.rs/crate/eframe/0.38.0/features)

## Lokale Rückverfolgung

Die [Engine](../src/ancestry.rs) erhält die Start-Outputs und eine austauschbare Schnittstelle für Input-Referenzen und deren historische Auflösung. Die Quelle löst Referenzen im Kontext der ausgebenden Transaktion auf. Die Engine prüft die zeitliche Reihenfolge sowie Transaktions-ID und Output-Index des aufgelösten Vorgängers. Inkrementell ermittelte Knoten haben stabile Indizes für die Ansicht. Eine Breitensuche ab allen Start-Outputs aktualisiert nach jedem Untersuchungsschritt die Layer gemäss [Spezifikation](SPEC.md#44-layer).

Die Engine schlägt den niedrigsten Layer mit noch nicht untersuchten Outputs vor. Fehlgeschlagene Untersuchungen bleiben für die ausdrückliche Layer-Auswahl offen. Bei einem erneuten Versuch bleiben bereits aufgelöste Inputs erhalten. Der [Beispieldatensatz](../src/example.rs) leitet TXIDs, Input-Referenzen und Metadaten aus drei Bitcoin-Transaktionen in synthetischen Blöcken ab. Je ein Transaktionsvorkommen erzeugt beide Ausgangs-Outputs beziehungsweise beide Zwischen-Outputs. Die Zwischen-Transaktion gibt den Coinbase-Output nach 100 Blöcken aus. [Coinbase-Reife](https://developer.bitcoin.org/devguide/block_chain.html)

## Adresshistorie und Esplora-Transport

Der [Bibliothekseinstieg](../src/address_history.rs) verwendet rust-bitcoin zur Adressvalidierung, Mainnet-Prüfung und Ableitung des exakten Ausgabeskripts. Formal gültige Witness-Programme werden unabhängig vom bekannten Skripttyp abgefragt. Eingabefehler und der Abdeckungsstatus der Quelle haben getrennte Rückgabetypen. [Adress-API von rust-bitcoin](https://docs.rs/bitcoin/0.32.102/bitcoin/struct.Address.html)

Die [Schnittstelle für die Adresshistorie](../src/address_history.rs) erhält ein validiertes Mainnet-Ausgabeskript und den Stichtagsblock. Sie liefert historische Outputs samt Status und gibt den regulären Graphen bei ausreichend belegter Abdeckung frei. Die Schnittstelle für die Input-Auflösung bleibt davon unabhängig.

Der [Esplora-Adapter](../src/esplora.rs) erhält einen injizierten Transport. Der [Client](../src/esplora/client.rs) ruft typisierte Esplora-Endpunkte ab und decodiert die Antworten. Der [Historienscan](../src/esplora/history.rs) ordnet historische Transaktionspositionen anhand der Block-TXID-Listen zu und übernimmt eine Seite erst nach Prüfung der Blockzugehörigkeit und des Stichtags. Für die Abdeckung vergleicht er die gezählten Transaktionen, empfangenen Outputs und deren Summe mit den Skriptstatistiken vor und nach dem Abruf und prüft, ob die anfängliche Kettenspitze noch aktiv ist. Geänderte Summen erfordern eine erneute Abfrage am selben Stichtag. [Esplora HTTP API](https://github.com/Blockstream/esplora/blob/master/API.md)

Die Konsistenzprüfungen belegen im Prototyp die Abdeckung gemäss simulierter Quelle. Die Schnittstelle von Esplora bietet keinen Stichtagsparameter für die Historie und bezeichnet den Seitencursor nur durch eine TXID. Vor einer Anbieterwahl sind das tatsächliche Verhalten bei Reorganisationen, historische TXID-Duplikate und Abrufgrenzen zu prüfen. [Fachlicher Massstab](SPEC.md#121-vollständigkeit-der-adresshistorie)

## Analyseablauf und Desktop-Start

Der [Desktop-Einstieg](../src/main.rs) wählt die beiden Quellen und übergibt der [Desktop-App](../src/desktop.rs) die Startadresse und den Stichtag. Der [lokale Adapter](../src/example.rs) implementiert die Historienabfrage und die Input-Auflösung mit demselben Beispieldatensatz. Für andere gültige Adressen ist die Abdeckung im Offline-Beispiel nicht überprüfbar.

Der [fensterlose Analyseablauf](../src/analysis.rs) hält die Adresse, den Stichtag, den zeitlichen Bezugspunkt für das Output-Alter, den Historienstatus und den Graphen. Er stellt auch vorläufige Outputs lesend bereit und prüft bei jedem Layer-Befehl die Freigabe. Graph und Quellen werden über Bibliothekstypen und die vorhandenen Quellenschnittstellen verwendet. [Vollständigkeit der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie)

Die Adresseingabe validiert den Auftrag vor dem Quellenaufruf. Der Auftrag hält Adresse, Stichtag und Altersbezugspunkt fest. Ein [Hintergrundthread](../src/desktop/history_loader.rs) lädt die Historie und meldet das Ergebnis an die Desktop-App. Währenddessen bleibt der bisherige Graph bedienbar. Nach einem Abbruch verwirft die App das Ergebnis. Die synchrone Quellenschnittstelle läuft bis zur Rückkehr weiter und steht danach für den nächsten Abruf zur Verfügung.

Ein [eigener Worker](../src/desktop/layer_worker.rs) führt jeweils einen angeforderten Layer aus. Der Desktop behält den lesbaren Analysestand, während der Worker eine Kopie bearbeitet. Historienabruf und Layer-Untersuchung laufen nacheinander, damit ein Layer-Ergebnis zu seiner Analyse gehört. Die [Engine](../src/ancestry.rs) prüft den Abbruch vor jedem Output und berechnet anschliessend die Layer aus den hinzugekommenen Kanten neu. Die Desktop-App übernimmt auch das Teilergebnis eines abgebrochenen Schritts und behält Auswahl und Zoom bei. Die Anzeige nennt den laufenden Layer. Einzelne synchrone Quellenaufrufe laufen bis zur Rückkehr weiter. Für eine Netzwerkquelle bleiben Unterbrechung innerhalb laufender Abrufe, detaillierter Abruffortschritt und die erneute Stichtagsprüfung offen. [Reorganisationen](SPEC.md#102-reorganisationen) · [Bedienbarkeit](SPEC.md#13-performance-und-benutzerfreundlichkeit)

## Graphansicht

Die [Analyseansicht](../src/desktop/analysis_view.rs) zeigt den Historienstatus und gibt Layer-Anforderungen an die Desktop-App zurück. Die [Graphansicht](../src/desktop/graph_view.rs) zeichnet den Graphen über eine lesende Referenz und verwaltet Auswahl, Zoom und Verschiebung. Nach einem Layer-Schritt berechnet das [Layout](../src/desktop/graph_layout.rs) die Positionen neu. Zeilen mit unveränderter Belegung behalten ihre Position. Die [Output-Details](../src/desktop/output_details.rs) verwenden die [Output-Metadaten](../src/output.rs) aus der Datenquelle. Die Esplora-Historie übernimmt Betrag, Skript, Blockzeit sowie Input- und Output-Anzahl aus der bestätigten Transaktion. Eine aufgelöste Abstammungskante belegt eine Ausgabe am Stichtag. Für sonstige Outputs ohne Beleg bleibt der Status unbekannt. [Ausgabestatus](SPEC.md#71-ausgabestatus)

Die [Pfadstatistik](../src/paths.rs) zählt die bekannten Pfade zum ausgewählten Output in Transaktionsreihenfolge. Sie hält je erreichendem Ausgangs-Output Anzahl, kürzeste und längste Distanz fest. Auswahl und Graphänderungen aktualisieren die Werte. [Pfadanalysen](SPEC.md#83-pfadanalysen)

Für die Rollenbeschriftung bestimmt die Engine bei Graphänderungen in einem Durchlauf je Knoten einen erreichenden Ausgang und vermerkt das Zusammentreffen unterschiedlicher Ausgänge. Das Layout ermittelt ausserdem die insgesamt anliegenden und die ausgehenden Graphkanten. Die Gruppierungsrahmen folgen aufeinanderfolgenden Output-Knoten eines historischen Transaktionsvorkommens in derselben Zeile. Die Option ist anfangs ausgeschaltet. Beim Umschalten behalten Knoten ihre Position und ihre Auswahlschaltfläche. [Visuelle Unterscheidung](SPEC.md#61-visuelle-unterscheidung)

Die Fensterbreite bestimmt, ob der Detailbereich neben dem Graphen oder als Dialog erscheint. Neben dem Graphen wächst der Detailbereich mit dem verfügbaren Platz auf bis zu 400 logische Pixel. Beim Einpassen berücksichtigt die Kamera die gesamten Graphabmessungen und hält den Bereich der schwebenden Schaltflächen frei. Eine ungültige Adresse bleibt im Eingabefeld und die bisher geladene Analyse bleibt mit ihrer Adresse sichtbar. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten) · [Bedienbarkeit](SPEC.md#13-performance-und-benutzerfreundlichkeit)
