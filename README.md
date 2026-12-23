# Bitcoin Genealogy Explorer

Bitcoin Genealogy Explorer ist eine native Linux-Desktop-App, die die Transaktionshistorie einer Bitcoin-Mainnet-Adresse als interaktiven Graphen darstellt. Ausgangspunkte sind die bis zum Stichtag bestätigten Transaktions-Outputs der Adresse. Von dort folgt die App den Transaktions-Inputs schrittweise bis zu den erreichbaren Coinbase-Outputs.

- Den Graphen zoomen und verschieben, nach Adressen oder Transaktions-IDs durchsuchen und nach Layern filtern.
- Gemeinsame Vorfahren hervorheben, einzelne Outputs prüfen und zugehörige Blöcke oder Transaktionen im Blockchain-Explorer öffnen.
- Den Ausgabestatus der Ausgangs-Outputs sowie die Coinbase-Herkunft nach Jahr und Halving-Epoche auswerten.

## Starten

Du brauchst Linux mit einer X11- oder Wayland-Sitzung und einen Grafiktreiber mit `wgpu`-Unterstützung (zum Beispiel Vulkan mit Mesa).

### Rust installieren

Installiere Rust mit Cargo über [rustup](https://rustup.rs/):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Lade danach die Umgebung in deine aktuelle Shell und prüfe die Installation:

```sh
source "$HOME/.cargo/env"
rustc --version
cargo --version
```

Die passende stabile Toolchain wird beim ersten Cargo-Aufruf automatisch anhand von `rust-toolchain.toml` eingerichtet.

### App starten

Starte die App im geklonten Repository:

```sh
cargo run --locked
```

## Offline ausprobieren

1. Öffne **Einstellungen**, wähle **Offline-Beispieldaten** als Datenanbieter und klicke auf **Übernehmen**. Die App trägt die Beispieladresse ein.
2. Klicke auf **Analyse starten**. Der Graph zeigt zwei Ausgangs-Outputs.
3. Wähle einen Ausgangs-Output. Unter «Transaktionsmuster» siehst du die Merkmale einer Standardzahlung. Untersuche danach die angebotenen Layer oder klicke auf den Pfeil unter einem Knoten, um dessen offene Inputs zu untersuchen.

Für weitere Offline-Beispiele kann die Adresse `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4` manuell eingegeben werden. Starte damit eine neue Analyse. Wähle zum Beispiel einen Output einer Sammelzahlung. Unter «Transaktionsmuster» findest du neben den Messwerten auch mögliche Erklärungen.

## Tor einbinden

Die App startet Tor nicht selbst. Wähle unter «Einstellungen / API-Abrufe» den Modus **Über Tor**, trage unter «Tor SOCKS-Adresse (siehe README)» und «SOCKS-Port» einen SOCKS-Endpunkt aus einer der folgenden Quellen ein und klicke auf **Übernehmen**. Zulässig sind numerische Loopback- oder private IP-Adressen mit Port 1–65535; Hostnamen und Unix-Sockets funktionieren nicht. Mit **Tor-Verbindung prüfen** kannst du den Weg durch Tor testen.

- **Lokaler Dienst.** Installiere das Paket `tor` gemäss der [Installationsanleitung des Tor Projects](https://support.torproject.org/little-t-tor/getting-started/installing/) für deine Linux-Distribution, starte den Dienst und prüfe den SOCKS-Port. Vorgabe: `127.0.0.1:9050`.
- **Tor Browser.** Halte den Tor Browser geöffnet und mit Tor verbunden. Unter «Einstellungen → Verbindung → Tor-Protokoll anzeigen» findest du gegebenenfalls den TCP-SOCKS-Endpunkt; einen Unix-Socket kannst du nicht verwenden. [Fehlerbehebung](https://support.torproject.org/tor-browser/encountering-issues/troubleshooting/) · [Tor-Browser-Konfiguration](https://archives.seul.org/or/commits/Nov-2024/msg00125.html)
- **Dienst im LAN.** Erfrage IP und Port beim Betreiber. Der Port muss für deinen Rechner über ein vertrauenswürdiges Netz oder VPN erreichbar und für berechtigte Rechner freigegeben sein. Auf der Strecke ausserhalb des Tor-Netzes verschlüsselt SOCKS nicht: Zieladressen und bei HTTP auch Inhalte können dort sichtbar sein. [Tor-Handbuch zu `SocksPort` und `SocksPolicy`](https://manpages.debian.org/unstable/tor/torrc.5.en.html)

## Eigene Adresse untersuchen

Prüfe vor dem Start unter «Einstellungen / API-Abrufe» den [Datenanbieter und die Verbindungsart](docs/SPEC.md#14-datenanbieter). Die App startet mit direkter Verbindung zu Blockstream; für Tor folgst du [Tor einbinden](#tor-einbinden). Gib deine öffentliche Mainnet-Adresse ein und beachte den [Datenschutzhinweis](docs/SPEC.md#15-datenschutz), bevor du die Anfrage bestätigst.

## Entwicklung

Die [Engine](AGENTS.md#architektur) lässt sich ohne Fenster testen.

```sh
cargo test --workspace --locked
```

- [Produktumfang](docs/SPEC.md#1-ziel-der-anwendung)
- [Offene Punkte](docs/STATUS.md) und [offene Abnahmen](docs/STATUS.md#offene-abnahmen)
- [Archiv der umgesetzten Features und abgeschlossenen Pläne](docs/archive/)
- [Technische Entscheidungen](docs/DECISIONS.md#übersicht)
- [Stack](AGENTS.md#ziel-und-stack), [Arbeitsablauf](AGENTS.md#arbeitsablauf) und [Prüfkommandos](AGENTS.md#testdurchführung)

## Lizenz

Das Projekt steht unter der [MIT-Lizenz](LICENSE).
