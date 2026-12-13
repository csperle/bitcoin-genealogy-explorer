# Technische Entscheidungen

## Rust-Grundgerüst

Ein Cargo-Paket enthält ein Bibliotheksziel für die Engine und ein Binärziel für die Desktop-App. Die Bibliothek verwendet ausschliesslich die Rust-Standardbibliothek.

Das [Manifest](../Cargo.toml) verwendet `eframe` und `egui_kittest` aus derselben Versionsreihe (0.38). Die für Linux benötigten Fenster-, Rendering- und Integrationsfeatures sind explizit aktiviert. Die [Toolchain-Datei](../rust-toolchain.toml) wählt den stabilen Rust-Kanal mit Clippy und rustfmt. [eframe-Features](https://docs.rs/crate/eframe/0.38.0/features)

## Lokale Rückverfolgung

Die [Engine](../src/ancestry.rs) erhält die Start-Outputs und eine austauschbare Schnittstelle für Input-Referenzen und deren historische Auflösung. Die Quelle löst Referenzen im Kontext der ausgebenden Transaktion auf. Die Engine prüft die zeitliche Reihenfolge sowie Transaktions-ID und Output-Index des aufgelösten Vorgängers. Inkrementell ermittelte Knoten haben stabile Indizes für die Ansicht. Eine Breitensuche ab allen Start-Outputs aktualisiert nach jedem Untersuchungsschritt die Layer gemäss [Spezifikation](SPEC.md#44-layer).

Die Engine schlägt den niedrigsten Layer mit noch nicht untersuchten Outputs vor. Fehlgeschlagene Untersuchungen bleiben für die ausdrückliche Layer-Auswahl offen. Bei einem erneuten Versuch bleiben bereits aufgelöste Inputs erhalten. Der [Beispieldatensatz](../src/example.rs) liefert bestätigte Transaktionen als lokale Testdaten. Die Anwendung ruft diese Quelle direkt auf. Eine Adapter-Implementierung mit Netzwerkzugriff muss asynchron angebunden werden.

## Graphansicht

Die [Graphansicht](../src/graph_view.rs) zeichnet den aktuellen Graphen der Engine. Die Ansicht berechnet das Layout nach einem Untersuchungsschritt neu. Zeilen mit unveränderter Belegung behalten ihre Position. Auswahl, Zoom und Verschiebung bleiben bei neuen Schritten erhalten.
