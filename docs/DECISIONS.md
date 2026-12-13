# Technische Entscheidungen

## Rust-Grundgerüst

Für den Desktop-Einstieg genügt ein einzelnes Cargo-Paket mit einem Binärziel. Die Trennung der fachlichen Engine von der Desktop-App folgt bei der Umsetzung der ersten Fachlogik den [Architekturvorgaben](../AGENTS.md#architektur).

Das [Manifest](../Cargo.toml) verwendet `eframe` und `egui_kittest` aus derselben Versionsreihe (0.38). Die für Linux benötigten Fenster-, Rendering- und Integrationsfeatures sind explizit aktiviert. Die [Toolchain-Datei](../rust-toolchain.toml) wählt den stabilen Rust-Kanal mit Clippy und rustfmt. [eframe-Features](https://docs.rs/crate/eframe/0.38.0/features)

## Graphprototyp

Der feste [Beispielgraph](../src/graph.rs) liefert Knoten und Kanten unabhängig von egui. Die [Graphansicht](../src/graph_view.rs) berechnet die Positionen einmal aus den vorgegebenen Layern. Beim Einblenden ändert sich nur, welche Knoten und Kanten sichtbar sind. So lassen sich Layoutstabilität und Bedienung prüfen, bevor die Engine beim Abruf entdeckte Knoten liefert und Layer neu bestimmt.
