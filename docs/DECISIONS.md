# Technische Entscheidungen

## Rust-Grundgerüst

Bibliothek und Desktop-Binärziel liegen im selben Cargo-Paket. So lässt sich die Engine ohne Fenster verwenden und testen. [Manifest und Toolchain](../AGENTS.md#ziel-und-stack) bleiben gemeinsam.

## Projektlizenz

Die [MIT-Lizenz](../LICENSE) ermöglicht auch kommerzielle Weiterverwendung bei Erhalt der vorgeschriebenen Hinweise. [Lizenztext der OSI](https://opensource.org/license/mit)

## Lokale Rückverfolgung

Die [Engine](../src/ancestry.rs) prüft TXID, Output-Index und zeitliche Reihenfolge unabhängig von der injizierten Quelle. So kann eine andere Quelle die [Kantenregeln](SPEC.md#42-kanten) nicht umgehen. Stabile Knotenindizes erhalten die Auswahl, während eine Breitensuche ab allen Ausgängen nach jedem Schritt auch nachträgliche Abkürzungen erfasst.

Die [Pfadstatistik](../src/paths.rs) aggregiert Anzahl und Extremdistanzen je Ausgang in Transaktionsreihenfolge. Dadurch benötigt sie keine Pfadlisten. `num-bigint` verhindert Überläufe bei [exponentiell vielen Pfaden](SPEC.md#83-pfadanalysen).

Der [Offline-Datensatz](../src/example.rs) leitet Kennungen und Referenzen aus drei Transaktionen in synthetischen Blöcken ab. Die Zwischen-Transaktion wahrt mit 100 Blöcken Abstand die [Coinbase-Reife](https://developer.bitcoin.org/devguide/block_chain.html).

## Adresshistorie und Esplora-Transport

Die [Adressvalidierung](../src/address_history.rs) nutzt [rust-bitcoin](https://docs.rs/bitcoin/0.32.102/bitcoin/struct.Address.html) für Netzwerkprüfung und Skriptableitung. Getrennte Ergebnistypen unterscheiden ungültige Eingaben von mangelnder Quellenabdeckung. Historie und Input-Auflösung sind unabhängig vom injizierten Esplora-Transport prüfbar.

Asynchrones reqwest auf Tokio erlaubt den Abbruch laufender Aufrufe. Das [Zeitlimit](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html) umfasst den Antwortkörper. Der [Transport](../src/esplora/http_transport.rs) prüft alle 25 ms auf Abbruch und verwirft dann das Future. Verbindungsfehler und Zeitüberschreitungen ergeben `Unavailable`. HTTP-Statuscodes bleiben für die Drosselungsentscheidung erhalten.

### Tor- und LAN-Transport

Pro Route wird ein Netzwerkzugang mit Client, Pool und Laufzeit erzeugt. Esplora und Tor Check teilen ihn, damit die Prüfung den tatsächlich eingerichteten Zugang nutzt. Anbieterwechsel auf derselben Route benötigen keinen neuen Pool. Basis-URL und Drosselung bleiben anbieterspezifisch.

Für die [Routenbindung](SPEC.md#141-adressen-und-routenbindung) deaktiviert der [Client](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html) automatische Proxys und Redirects. Tor verwendet ausschliesslich `Proxy::all` mit `socks5h` für entfernte Namensauflösung. Tor und numerische LAN-Routen sperren lokale DNS-Auflösung. Rustls prüft Kette und Zielnamen. Kanonische IPs bzw. `SocketAddr` verhindern abweichende Prüf- und Verbindungsziele.

[Private IPv4-Bereiche](https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml) · [IPv6-Bereiche](https://www.iana.org/assignments/iana-ipv6-special-registry/iana-ipv6-special-registry.xhtml) · [Interne Tor-Ziele](https://manpages.debian.org/unstable/tor/torrc.5.en.html#ClientRejectInternalAddresses) · [Tor-SOCKS](https://spec.torproject.org/socks-extensions.html)

### Beobachtungen für die SOCKS-Statusanzeige

Die [Transporttests](../src/esplora/http_transport/route_tests.rs) mit reqwest 0.13.5 begründen, warum die [Statusanzeige](SPEC.md#143-socks-status) Beobachtungen vor der Abbildung auf `TransportError` benötigt. [Fehlerklassifikation](https://docs.rs/reqwest/0.13.5/reqwest/struct.Error.html)

| Beobachtung | Befund |
| --- | --- |
| `send().await` liefert HTTP-Header | Die Antwort belegt den Verbindungsweg über SOCKS, auch bei HTTP 404, bei Wiederverwendung der Verbindung und bei einem anschliessenden Body-Timeout. Die Beobachtung fällt vor der Status- und Body-Auswertung an. |
| `send().await` liefert `is_connect()` | TCP-Verbindungsverweigerung am SOCKS-Endpunkt, Ablehnung des Ziels durch SOCKS und ein TLS-Handshakefehler fallen unter dieselbe Klasse. Für die Anzeige ist der Aufbaufehler belegt. Die konkrete Erreichbarkeit des Proxys lässt sich aus diesem Merkmal allein nicht ableiten. |
| `is_timeout()` vor den Antwortheadern | Ein Timeout nach akzeptiertem SOCKS-Tunnel und empfangener HTTP-Anfrage wurde ohne `is_connect()` gemeldet. Ein solcher Fehler bleibt für die Statusanzeige mehrdeutig. |

Der Proxy gilt nur bei eindeutigem TCP-Aufbaufehler zum numerischen Endpunkt als unerreichbar. In dieser reqwest/hyper-util-Version trennt die Fehlerkette Aufbau und Aushandlung, reicht aber den Betriebssystemfehler nicht über `Error::source` weiter. Bei Versionswechseln diese Unterscheidung erneut prüfen.

### Prüfergebnis und Analysesperre

Der [Prüfworker](../src/desktop/tor_checks.rs) akzeptiert nur boolesches `IsTor` aus einer grössenbegrenzten, erfolgreich gelesenen HTTPS-Antwort. Die [Sperre](SPEC.md#144-manuelle-tor-prüfung) hat einen eigenen Schlüssel je kanonischem SOCKS-Endpunkt. Sie bleibt so von kurzfristigen Verbindungsbeobachtungen und wechselnden Routenkennungen unabhängig.

### Parallelabruf und Drosselung

Die [Esplora-API](https://github.com/Blockstream/esplora/blob/master/API.md) garantiert keine Parallelitätsgrenze. Daher startet der Transport mit dem [begrenzten Parallelabruf](SPEC.md#13-performance-und-benutzerfreundlichkeit) und behält nach Drosselung den seriellen Modus über alle Aufträge derselben Anbieterinstanz hinweg. Laufende Anfragen dürfen abschliessen. Antworten werden in Auftragsreihenfolge ausgewertet, damit die Ankunftsreihenfolge den Fortschritt nicht verändert. Andere Quellen können beim Einzelabruf bleiben.

[Retry-After](https://www.rfc-editor.org/rfc/rfc9110.html#name-retry-after) gilt als Sekundenwert oder HTTP-Zeitpunkt. Bei 429 ohne gültige Angabe gelten zwei Sekunden. Im seriellen Modus beträgt die Pause mindestens 500 ms nach jeder Antwort. Weitere Drosselung verlängert sie. Verbleibende 429/503 während der Paginierung verhindern weitere Blockabrufe.

### Grenze der Esplora-Historie

Esplora hat weder einen Stichtagsparameter für Skripthistorien noch einen eindeutigen Cursor bei doppelten TXIDs. Der [Scan](../src/esplora/history.rs) vergleicht die gesamte Seitenfolge einschliesslich neuerer Treffer mit den Skriptstatistiken unmittelbar vor und nach der ersten Seite. Änderungen in diesem Fenster verhindern den [Abdeckungsnachweis](SPEC.md#121-vollständigkeit-der-adresshistorie). Späteres Wachstum verschiebt die älteren Seiten hinter dem Cursor nicht.

Erst nach der Paginierung stehen alle benötigten Blöcke fest. Ihre TXID-Listen liefern historische Positionen, werden seitenübergreifend wiederverwendet und ermöglichen einen bekannten Fortschrittsnenner. Übernommen werden nur positionsgeprüfte Outputs und Ausgabebelege aus vollständig geprüften Seiten.

### Ausgabestatus der Ausgangs-Outputs

Auch reine Ausgabetransaktionen sind [Statusbelege](SPEC.md#71-ausgabestatus). Der Abgleich von Outpoint, Skript, Betrag und bei gleichem Block der Position verhindert Fehlzuordnungen. Graphkanten ergänzen diese Belege ohne weitere Abfragen.

### Esplora-Stichtagsabruf

Damit Höhe und Hash auch bei Kettenwachstum zusammenpassen, folgt auf `/blocks/tip/hash` der Abruf von `/block/:hash` mit Prüfung des zurückgegebenen Hashes. [Esplora-Endpunkte](https://github.com/Blockstream/esplora/blob/master/API.md#blocks)

### Esplora-Input-Auflösung

Die [Input-Quelle](../src/esplora/ancestry_source.rs) prüft die ausgebende Transaktion über die Blockposition und den Vorgänger über Bestätigung, Höhe, Blockliste und Output-Index. Sie behält die geprüfte Input-Liste und höchstens eine erfolgreich verwendete Positionsliste samt Block-Hash. Nach Fehlern bleibt ein frischer Abruf möglich.

Ein laufbezogener Cache spart wiederholte Abrufe gemeinsamer Vorfahren. Er speichert bis zu 4096 eindeutig aufgelöste Vorgänger nach TXID und Output-Index und verdrängt den ältesten Eintrag zuerst. Referenz und Reihenfolge werden im jeweiligen Kontext erneut geprüft.

Ein einzelner TXID-Abruf belegt bei den beiden bekannten Mainnet-BIP30-Duplikaten das ausgegebene historische Vorkommen nicht. Liefert Esplora die Coinbase aus einem der vier beteiligten Blöcke, bleibt die Referenz als mehrdeutig offen. [Bitcoin Core](https://github.com/bitcoin/bitcoin/blob/master/src/validation.cpp)

Beim Blockstream-Test am 15. Dezember 2026 lieferten die blockbezogenen Coinbase-Abfragen für 91’812 und 91’842 sowie für 91’722 und 91’880 jeweils dieselbe TXID. Der Abruf nur anhand der TXID lieferte je das ältere Vorkommen. Die Skripthistorien enthielten je beide Vorkommen auf derselben Seite. Mit der doppelten TXID als Cursor lieferte Blockstream in beiden Fällen eine leere Folgeseite.

## Analyseablauf und Desktop-Start

Die [Analyse](../src/analysis.rs) prüft die Freigabe jedes Layer-Befehls selbst. Dadurch kann die GUI vorläufige Ergebnisse gefahrlos lesend anzeigen. Historien- und Layer-Aufträge laufen nacheinander. Der Layer-Worker bearbeitet eine Kopie, damit der Desktop während des Abrufs navigierbar bleibt. Auswahl und Zoom überstehen auch die Übernahme eines Teilergebnisses.

Abbruch ist kooperativ. Synchrone Quellen können erst nach Rückkehr reagieren. Dann werden verspätete Ergebnisse verworfen, bei rein synchronem Historienabruf bleibt ein leerer Bericht. Die Engine fixiert die Arbeitsliste pro Schritt. Der [Fortschritt](SPEC.md#13-performance-und-benutzerfreundlichkeit) zählt Inputs, da Cache und Blocklisten die Anzahl nötiger HTTP-Anfragen erst während des Abrufs bestimmen. Referenzlisten präzisieren anfängliche Metadaten. Für die Anzeige genügt der jüngste Zählerstand.

### Einstellungen und Anbieterauswahl

Der Dialog bearbeitet einen typisierten [Entwurf](../src/preferences.rs) mit stabilen Kennungen unabhängig von Name und Reihenfolge. Erst die erfolgreiche Auflösung durch den Katalog ersetzt Einstellungen, Anbieter und Netzwerkzugang gemeinsam. Damit kann kein teilweise übernommener Zustand entstehen.

### Systemzeitzone der Anzeige

Jiff liefert dem Desktop historische UTC-Versätze aus den Systemdaten. Die [lokale Anzeige](SPEC.md#131-anzeige-der-systemzeitzone) bleibt von den Zeitstempeln, Altersberechnungen und UTC-Jahressummen der Engine getrennt.

### Anbieterbindung pro Lauf

Jeder Auftrag und jede Meldung trägt die Laufkennung und bei Online-Abrufen die Routenkennung. Ein echter Wechsel ersetzt die Kennung und verwirft alte Online-Worker. So kann selbst die Rückkehr zur alten Adresse [veraltete Aufträge](SPEC.md#141-adressen-und-routenbindung) nicht reaktivieren. Die Input-Quelle entsteht erst beim ersten Layer-Auftrag und bleibt für Fortsetzungen erhalten.

### Datenschutzhinweis vor dem Online-Lauf

Die normalisierte API-Basis-URL und die Verbindungsart bestimmen die Gültigkeit der [Bestätigung](SPEC.md#15-datenschutz). Das verhindert eine Übernahme der Zustimmung allein aufgrund gleicher Anzeigenamen.

## Graphansicht

Die Ansicht liest den Graphen und hält Kamera und Auswahl getrennt vom Analysestand. Das [Layout](../src/desktop/graph_layout.rs) behält die Position unverändert belegter Zeilen bei. Darstellungsänderungen erfordern so keine neue Analyse.

Die [Adresstypanzeige](SPEC.md#7-informationen-zu-einzelnen-knoten) verwendet den von rust-bitcoin erkannten Typ der aus dem Output-Skript abgeleiteten Adresse. P2SH enthält den Hash des Einlöseskripts. Ob dieses Skript Nested SegWit verwendet, bleibt anhand der Adresse offen. [BIP 16](https://bips.dev/16/)

### Externe Explorer-Links

Die [Linkauswahl](../src/desktop/block_explorer.rs) nutzt den gespeicherten Block-Hash und dieselbe [BIP30-Erkennung](#esplora-input-auflösung) wie die Quelle. Eine [zentrale Browser-Aktion](../src/desktop/browser.rs) verarbeitet typisierte Linkaktivierungen beider Oberflächen und verbraucht genau ein Ziel. So gilt der [Warnhinweis](SPEC.md#15-datenschutz) unabhängig von Eingabegeste und Herkunft.

### Layer-Filter

Die [Sichtbarkeit](../src/desktop/graph_layer_filter.rs) gehört zum Ansichtsstatus des Laufs. Das vollständige Layout bleibt Berechnungsgrundlage, damit Filter die Positionen stabil lassen. Lange Filter- und Trefferlisten rendern nur sichtbare Zeilen.

### Minimap

Die [Minimap](../src/desktop/graph_minimap.rs) nutzt eine massstabsgetreue Projektion des vollständigen Layouts und deren Umkehrung für Klicks. Beide Richtungen bleiben so konsistent, auch wenn dichte Knoten und Layer zu Linien zusammengefasst werden.

### Hervorhebung gemeinsamer Vorfahren

Für die [Hervorhebung](SPEC.md#62-interaktionsmöglichkeiten) genügt je Knoten ein erreichender Ausgang samt Kennzeichen für weitere unterschiedliche Ausgänge. Dadurch benötigt die Engine keine vollständigen Pfadlisten für alle Knoten.

### Graphsuche

Die Suche liefert stabile Knotenindizes statt Adressen oder TXIDs als Trefferidentität. Dadurch bleiben [einzelne Outputs](SPEC.md#41-knoten) auch bei wiederverwendeten Adressen und doppelten TXIDs auswählbar.

### Analyse-Statistik

Graph und [Kennzahlen](SPEC.md#81-allgemeine-kennzahlen) werden gemeinsam übernommen, damit beide denselben Stand zeigen. Die Engine summiert exakt in Satoshis und bestimmt Coinbase-Extrema und Verteilungen in einem Durchlauf je historischem Vorkommen. Die Mainnet-Halving-Periode stammt aus rust-bitcoin.
