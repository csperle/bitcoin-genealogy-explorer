# Technische Entscheidungen

## Rust-Grundgerüst

Ein Cargo-Paket enthält ein Bibliotheksziel für die Engine und ein Binärziel für die Desktop-App. Der Engine-Kern verwendet die Rust-Standardbibliothek.

Das [Manifest](../Cargo.toml) verwendet `eframe` und `egui_kittest` aus derselben Versionsreihe (0.38). Die für Linux benötigten Fenster-, Rendering- und Integrationsfeatures sind explizit aktiviert. Die [Toolchain-Datei](../rust-toolchain.toml) wählt den stabilen Rust-Kanal mit Clippy und rustfmt. [eframe-Features](https://docs.rs/crate/eframe/0.38.0/features)

## Lokale Rückverfolgung

Die [Engine](../src/ancestry.rs) erhält die Start-Outputs und eine austauschbare Schnittstelle für Input-Referenzen und deren historische Auflösung. Die Quelle löst Referenzen im Kontext der ausgebenden Transaktion auf. Die Engine prüft die zeitliche Reihenfolge sowie Transaktions-ID und Output-Index des aufgelösten Vorgängers. Inkrementell ermittelte Knoten haben stabile Indizes für die Ansicht. Eine Breitensuche ab allen Start-Outputs aktualisiert nach jedem Untersuchungsschritt die Layer gemäss [Spezifikation](SPEC.md#44-layer).

Die Engine schlägt den niedrigsten Layer mit noch nicht untersuchten Outputs vor. Fehlgeschlagene Untersuchungen bleiben für die ausdrückliche Layer-Auswahl offen. Bei einem erneuten Versuch bleiben bereits aufgelöste Inputs erhalten. Der [Beispieldatensatz](../src/example.rs) liefert bestätigte Transaktionen als lokale Testdaten. Die Anwendung ruft diese Quelle direkt auf. Eine Adapter-Implementierung mit Netzwerkzugriff muss asynchron angebunden werden.

## Adresshistorie und Esplora-Transport

Der [Bibliothekseinstieg](../src/address_history.rs) verwendet rust-bitcoin zur Adressvalidierung, Mainnet-Prüfung und Ableitung des exakten Ausgabeskripts. Formal gültige Witness-Programme werden unabhängig vom bekannten Skripttyp abgefragt. Eingabefehler und der Abdeckungsstatus der Quelle haben getrennte Rückgabetypen. [Adress-API von rust-bitcoin](https://docs.rs/bitcoin/0.32.102/bitcoin/struct.Address.html)

Die [Schnittstelle für die Adresshistorie](../src/address_history.rs) erhält ein validiertes Mainnet-Ausgabeskript und den Stichtagsblock. Sie liefert historische Outputs samt Status und gibt den regulären Graphen bei ausreichend belegter Abdeckung frei. Die Schnittstelle für die Input-Auflösung bleibt davon unabhängig.

Der [Esplora-Adapter](../src/esplora.rs) liest bestätigte Transaktionsseiten, Skriptstatistiken und Blockdaten über einen injizierten Transport. JSON-Fixtures und ein späterer REST-Transport verwenden denselben Decoder. Der Adapter bestimmt die historische Transaktionsposition aus der TXID-Liste des jeweiligen Blocks. Er veröffentlicht eine Seite erst nach Prüfung der Blockzugehörigkeit und des Stichtags. Für die Abdeckung gleicht er Transaktionszahl, Anzahl empfangener Outputs und deren Summe mit den bestätigten Skriptstatistiken vor und nach dem Abruf ab und prüft, ob die anfängliche Kettenspitze noch aktiv ist. Geänderte Summen erfordern eine erneute Abfrage am selben Stichtag. [Esplora HTTP API](https://github.com/Blockstream/esplora/blob/master/API.md)

Die Konsistenzprüfungen belegen im Prototyp die Abdeckung gemäss simulierter Quelle. Die Schnittstelle von Esplora bietet keinen Stichtagsparameter für die Historie und bezeichnet den Seitencursor nur durch eine TXID. Vor einer Anbieterwahl sind das tatsächliche Verhalten bei Reorganisationen, historische TXID-Duplikate und Abrufgrenzen zu prüfen. [Fachlicher Massstab](SPEC.md#121-vollständigkeit-der-adresshistorie)

## Offline-Adresseingabe

Die [Desktop-App](../src/main.rs) verwendet den bestehenden Bibliothekseinstieg mit einer injizierten Adresshistorienquelle. Die [lokale Beispielquelle](../src/example.rs) liefert für das Skript der vorausgefüllten Adresse bei festem Stichtag die Start-Outputs des Beispielgraphen. Für andere gültige Adressen ist die Abdeckung nicht überprüfbar. Die lokale Abfrage ist synchron und auf den Beispieldatensatz begrenzt.

`AddressHistory::starting_graph` entscheidet über die Freigabe der Rückverfolgung. Bei unzureichender Abdeckung verwendet die Graphansicht die ermittelten Outputs für die vorläufige Anzeige und erhält keine Quelle für die Layer-Untersuchung. [Vollständigkeit der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie)

## Graphansicht

Die [Graphansicht](../src/graph_view.rs) zeichnet den aktuellen Graphen der Engine. Die Ansicht berechnet das Layout nach einem Untersuchungsschritt neu. Zeilen mit unveränderter Belegung behalten ihre Position. Auswahl, Zoom und Verschiebung bleiben bei neuen Schritten erhalten.
