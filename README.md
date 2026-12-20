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

Für weitere Offline-Beispiele kann die Adresse `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4` manuell eingegeben werden. Sie liefert zehn Ausgangs-Outputs mit Transaktionsmustern. Die Musteranzeige folgt später.

## Eigene Adresse untersuchen

Prüfe vor dem Start unter «Einstellungen / API-Abrufe» den [Datenanbieter und die Verbindungsart](docs/SPEC.md#14-datenanbieter). Die App startet mit direkter Verbindung zu Blockstream. Für Tor findest du dort die [Einrichtungshilfe](docs/SPEC.md#142-tor-einrichten). Gib deine öffentliche Mainnet-Adresse ein und beachte den [Datenschutzhinweis](docs/SPEC.md#15-datenschutz), bevor du die Anfrage bestätigst.

## Entwicklung

Die [Engine](AGENTS.md#architektur) lässt sich ohne Fenster testen.

```sh
cargo test --workspace --locked
```

- [Produktumfang](docs/SPEC.md#1-ziel-der-anwendung) und [Abnahmekriterien](docs/SPEC.md#17-fachliche-abnahmekriterien)
- [Offene Punkte](docs/STATUS.md)
- [Archiv der umgesetzten Features und abgeschlossenen Pläne](docs/archive/)
- [Technische Entscheidungen](docs/DECISIONS.md#übersicht)
- [Stack](AGENTS.md#ziel-und-stack), [Arbeitsablauf](AGENTS.md#arbeitsablauf) und [Prüfkommandos](AGENTS.md#testdurchführung)

## Lizenz

Das Projekt steht unter der [MIT-Lizenz](LICENSE).
