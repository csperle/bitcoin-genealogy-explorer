# Bitcoin Genealogy Explorer

Bitcoin Genealogy Explorer ist eine native Linux-Desktop-App, die die Transaktionshistorie einer Bitcoin-Mainnet-Adresse als interaktiven Graphen darstellt. Ausgangspunkte sind die bis zum Stichtag bestätigten Transaktions-Outputs der Adresse. Von dort folgt die App den Transaktions-Inputs schrittweise bis zu den erreichbaren Coinbase-Outputs.

- Den Graphen zoomen und verschieben, nach Adressen oder Transaktions-IDs durchsuchen und nach Layern filtern.
- Gemeinsame Vorfahren hervorheben, einzelne Outputs prüfen und zugehörige Blöcke oder Transaktionen im Blockchain-Explorer öffnen.
- Den Ausgabestatus der Ausgangs-Outputs sowie die Coinbase-Herkunft nach Jahr und Halving-Epoche auswerten.

## Starten

Du brauchst Linux mit einer X11- oder Wayland-Sitzung, einen Grafiktreiber mit `wgpu`-Unterstützung (zum Beispiel Vulkan mit Mesa) und aktuelles stabiles Rust mit Cargo. Starte die App im geklonten Repository.

```sh
cargo run --locked
```

## Offline ausprobieren

1. Öffne **Einstellungen**, wähle **Offline-Beispieldaten** als Datenanbieter und klicke auf **Übernehmen**. Die App trägt die Beispieladresse ein.
2. Klicke auf **Analyse starten**. Der Graph zeigt zwei Ausgangs-Outputs.
3. Untersuche die angebotenen Layer nacheinander und wähle einen Knoten, um seine Output-Details zu sehen.

## Eigene Adresse untersuchen

Prüfe vor dem Start unter «Einstellungen / API-Abrufe» den [Datenanbieter und die Verbindungsart](docs/SPEC.md#14-datenanbieter). Die App startet mit direkter Verbindung zu Blockstream. Für Tor findest du dort die [Einrichtungshilfe](docs/SPEC.md#142-tor-einrichten). Gib deine öffentliche Mainnet-Adresse ein und beachte den [Datenschutzhinweis](docs/SPEC.md#15-datenschutz), bevor du die Anfrage bestätigst.

## Entwicklung

Die in Rust geschriebene Engine lässt sich ohne Fenster testen. Die Desktop-App verwendet `eframe` mit `egui` und `wgpu`.

```sh
cargo test --workspace --locked
```

- [Fachliche Spezifikation](docs/SPEC.md)
- [Offene Punkte](docs/STATUS.md)
- [Technische Entscheidungen](docs/DECISIONS.md)
- [Arbeitsregeln und Prüfkommandos](AGENTS.md#arbeitsablauf)

## Lizenz

Das Projekt steht unter der [MIT-Lizenz](LICENSE).
