# Bitcoin Genealogy Explorer

Bitcoin Genealogy Explorer ist eine native Linux-Desktop-App, die die Transaktionshistorie einer Bitcoin-Mainnet-Adresse als interaktiven Graphen darstellt. Ausgangspunkte sind die bis zum Stichtag bestätigten Transaktions-Outputs der Adresse. Von dort folgt die App den Transaktions-Inputs schrittweise bis zu den erreichbaren Coinbase-Outputs.

## Funktionen

- Bitcoin-Mainnet-Adressen ohne Wallet-Verbindung untersuchen und bestätigte Zahlungseingänge bis zu ihren erreichbaren Coinbase-Outputs zurückverfolgen.
- Den Abstammungsgraphen schrittweise nach Layer oder einzelnen Inputs erweitern, pausieren und fortsetzen.
- Den Graphen zoomen, verschieben und einpassen; Minimap, Suche, Layerfilter und Transaktionsgruppierung nutzen.
- Gemeinsame Vorfahren hervorheben und Output-, Transaktions-, Block- und Pfaddetails untersuchen.
- Ausgabestatus, Transaktionsmuster und Statistiken zur Coinbase-Herkunft nach Jahr und Halving-Epoche auswerten.
- Online mit Blockstream oder einem eigenen Esplora- bzw. electrs-Anbieter arbeiten, direkt oder über Tor
- Transaktionen und Blöcke nach Freigabe im gewählten Blockchain-Explorer öffnen.

![Vollständig untersuchter Abstammungsgraph der Offline-Beispieldaten](docs/images/offline-beispiel.png)

Der vollständig untersuchte Offline-Beispielgraph zeigt zwei Ausgangs-Outputs, ihre gemeinsamen Vorfahren und den Coinbase-Endpunkt.

## App bauen und starten

### Linux

Unter Linux brauchst du eine X11- oder Wayland-Sitzung und einen Grafiktreiber mit `wgpu`-Unterstützung (zum Beispiel Vulkan mit Mesa).

#### Rust installieren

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

#### App starten

Starte die App im geklonten Repository:

```sh
cargo run --locked
```

#### Release-Version bauen

Baue die optimierte Version im geklonten Repository:

```sh
cargo build --release --locked
```

Das Programm liegt danach unter `target/release/bitcoin-genealogy-explorer`.

### macOS (Nicht getestet!)

Das Bauen und Ausführen unter macOS wurde **nicht getestet**. Plattformspezifische Anpassungen können nötig sein.

Öffne ein Terminal und installiere die Xcode Command Line Tools, sofern sie noch nicht installiert sind:

```sh
xcode-select --install
```

Installiere anschliessend Rust und Cargo über [rustup](https://rust-lang.org/tools/install/) und folge den Anweisungen:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Lade die Umgebung mit `source "$HOME/.cargo/env"`, wechsle in das geklonte Repository und baue die App:

```sh
cargo build --release --locked
```

Das Programm liegt danach unter `target/release/bitcoin-genealogy-explorer`. Alternativ startet `cargo run --locked` die App direkt aus dem Repository.

### Windows (Nicht getestet!)

Das Bauen und Ausführen unter Windows wurde **nicht getestet**. Plattformspezifische Anpassungen können nötig sein.

Lade den Windows-Installer von [rustup](https://rust-lang.org/tools/install/) herunter und folge den Anweisungen. Verwende die vorgeschlagene MSVC-Toolchain und öffne danach PowerShell neu.

Wechsle in PowerShell in das geklonte Repository und baue die App:

```sh
cargo build --release --locked
```

Das Programm liegt danach unter `target\release\bitcoin-genealogy-explorer.exe`. Alternativ startet `cargo run --locked` die App direkt aus dem Repository.

## Offline ausprobieren

1. Öffne **Einstellungen**, wähle **Offline-Beispieldaten** als Datenanbieter und klicke auf **Übernehmen**. Die App trägt die Beispieladresse ein.
2. Klicke auf **Analyse starten**. Der Graph zeigt zwei Ausgangs-Outputs.
3. Wähle einen Ausgangs-Output. Unter «Transaktionsmuster» siehst du die Merkmale einer Standardzahlung. Untersuche danach die angebotenen Layer oder klicke auf den Pfeil unter einem Knoten, um dessen offene Inputs zu untersuchen.

Für weitere Offline-Beispiele kann die Adresse `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4` manuell eingegeben werden. Starte damit eine neue Analyse. Wähle zum Beispiel einen Output einer Sammelzahlung. Unter «Transaktionsmuster» findest du neben den Messwerten auch mögliche Erklärungen.

## Tor einbinden

Die App kann API-Abrufe über das Tor-Netzwerk leiten. Dazu benötigt sie
einen erreichbaren SOCKS5-Proxy, der mit dem Tor-Netzwerk verbunden ist.
Die App startet und verwaltet Tor nicht selbst.

### In der App konfigurieren

1. Starte Tor gemäss einer der nachfolgenden Varianten.
2. Öffne **Einstellungen → API-Abrufe**.
3. Wähle den Modus **Über Tor**.
4. Trage unter **Tor SOCKS-Adresse** die IP-Adresse
   des SOCKS5-Proxys ein.
5. Trage unter **SOCKS-Port** den zugehörigen TCP-Port ein.
6. Klicke auf **Übernehmen**.
7. Kontrolliere die Verbindung mit **Tor-Verbindung prüfen**. Im Tor-Modus zeigt die Statuszeile den Verbindungs- und Prüfstatus an.

> [!IMPORTANT]
> Die App akzeptiert ausschliesslich numerische Loopback- oder private
> IP-Adressen und Ports zwischen `1` und `65535`.
> Hostnamen wie `localhost`, vollständige Proxy-URLs wie
> `socks5h://127.0.0.1:9150` und Unix-Sockets werden nicht unterstützt.
> IP-Adresse und Port müssen separat eingegeben werden.

### Variante 1 – Tor Browser

**Empfohlen für den gelegentlichen Gebrauch.**

Der [Tor Browser](https://www.torproject.org/download/) bringt bereits
eine eigene Tor-Instanz mit, die in der üblichen Desktop-Konfiguration
einen lokalen SOCKS5-Proxy bereitstellt. Eine zusätzliche Installation
oder Konfiguration von Tor ist normalerweise nicht erforderlich.

1. Lade den Tor Browser herunter und installiere ihn.
2. Starte den Tor Browser.
3. Klicke auf **Verbinden** und warte, bis die Verbindung zum
   Tor-Netzwerk hergestellt ist.
4. Verwende in der App folgende Einstellungen.

   | Einstellung | Wert |
   |---|---|
   | Tor SOCKS-Adresse | `127.0.0.1` |
   | SOCKS-Port | `9150` |

5. Halte den Tor Browser während der Verwendung der App geöffnet.
   Du kannst ihn minimieren.

### Variante 2 – Lokaler Tor-Dienst

**Empfohlen für den regelmässigen oder dauerhaften Betrieb.**

Ein eigenständiger Tor-Dienst (Daemon) läuft im Hintergrund und
funktioniert unabhängig vom Tor Browser. Er kann automatisch beim
Systemstart gestartet werden.

Installiere das Paket `tor` gemäss der offiziellen
[Installationsanleitung des Tor Projects](https://support.torproject.org/little-t-tor/getting-started/installing/)
für deine Linux-Distribution.

Verwende bei einer Standardinstallation folgende Einstellungen.

| Einstellung | Wert |
|---|---|
| Tor SOCKS-Adresse | `127.0.0.1` |
| SOCKS-Port | `9050` |

### Variante 3 – Tor-Dienst im lokalen Netzwerk (LAN)

Du kannst auch einen Tor-Dienst verwenden, der auf einem anderen
Rechner, Server, NAS oder Raspberry Pi in deinem Netzwerk läuft.

Beispielkonfiguration:

| Einstellung | Wert |
|---|---|
| Tor SOCKS-Adresse | `192.168.1.100` |
| SOCKS-Port | `9050` |

## Eigene Adresse untersuchen

Für einen eigenen Server wähle unter «Einstellungen / API-Abrufe» die Option «Eigener Anbieter». Gib Host und Port zusammen ein, etwa `192.168.1.20:50001` oder `[::1]:50001`. Nach deiner Freigabe erkennt die App [electrs](https://github.com/romanz/electrs) mit Electrum 1.4 oder Esplora automatisch.

Die Ports 443 und 50002 verwenden TLS. Andere Ports sind bei dieser Eingabe **unverschlüsselt**. Für TLS auf einem anderen Port gib etwa `https://server.example:8443` ein. Liegt Esplora ausserhalb von `/` und `/api`, gib die vollständige API-URL an.

Prüfe vor dem Start unter «Einstellungen / API-Abrufe» den [Datenanbieter und die Verbindungsart](docs/SPEC.md#14-datenanbieter). Die App startet mit direkter Verbindung zu Blockstream; für Tor folgst du [Tor einbinden](#tor-einbinden). Gib deine öffentliche Mainnet-Adresse ein und beachte den [Datenschutzhinweis](docs/SPEC.md#15-datenschutz), bevor du die Anfrage bestätigst.

## Entwicklung

Die [Engine](AGENTS.md#architecture) lässt sich ohne Fenster testen.

```sh
cargo test --workspace --locked
```

- [Produktumfang](docs/SPEC.md#1-ziel-der-anwendung)
- [Offene Punkte](docs/STATUS.md) und [offene Abnahmen](docs/STATUS.md#offene-abnahmen)
- [Archiv der umgesetzten Features und abgeschlossenen Pläne](docs/archive/)
- [Technische Entscheidungen](docs/DECISIONS.md#übersicht)
- [Stack](AGENTS.md#goal-and-stack), [Arbeitsablauf](AGENTS.md#workflow) und [Prüfkommandos](AGENTS.md#running-tests)

## Lizenz

Das Projekt steht unter der [MIT-Lizenz](LICENSE).
