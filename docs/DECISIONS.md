# Technische Entscheidungen

## Rust-Grundgerüst

Ein Cargo-Paket enthält ein Bibliotheksziel für die Engine und ein Binärziel für die Desktop-App. Die Engine verwendet rust-bitcoin für Bitcoin-Datentypen und num-bigint für exakte Pfadanzahlen. Die Desktop-App formatiert Blockzeitstempel mit Chrono in UTC.

Das [Manifest](../Cargo.toml) verwendet `eframe` und `egui_kittest` aus derselben Versionsreihe (0.38). Die für Linux benötigten Fenster-, Rendering- und Integrationsfeatures sind explizit aktiviert. Die [Toolchain-Datei](../rust-toolchain.toml) wählt den stabilen Rust-Kanal mit Clippy und rustfmt. [eframe-Features](https://docs.rs/crate/eframe/0.38.0/features)

## Projektlizenz

Die [MIT-Lizenz](../LICENSE) erlaubt die Weiterverwendung des Projekts auch in kommerzieller Software. Bei der Weitergabe von Kopien oder wesentlichen Teilen müssen der Urheberrechts- und der Lizenzhinweis erhalten bleiben. [Open Source Initiative](https://opensource.org/license/mit)

## Lokale Rückverfolgung

Die [Engine](../src/ancestry.rs) erhält die Start-Outputs und eine austauschbare Schnittstelle für Input-Referenzen und deren historische Auflösung. Die Quelle löst Referenzen im Kontext der ausgebenden Transaktion auf. Die Engine prüft die zeitliche Reihenfolge sowie Transaktions-ID und Output-Index des aufgelösten Vorgängers. Inkrementell ermittelte Knoten haben stabile Indizes für die Ansicht. Eine Breitensuche ab allen Start-Outputs aktualisiert nach jedem Untersuchungsschritt die Layer gemäss [Spezifikation](SPEC.md#44-layer).

Die Engine schlägt den niedrigsten Layer mit noch nicht untersuchten oder unterbrochenen Aufgaben vor. Fehlgeschlagene Untersuchungen bleiben für die ausdrückliche Layer-Auswahl offen. Bei einem erneuten Versuch bleiben bereits aufgelöste Inputs erhalten. Der [Beispieldatensatz](../src/example.rs) leitet TXIDs, Input-Referenzen und Metadaten aus drei Bitcoin-Transaktionen in synthetischen Blöcken ab. Je ein Transaktionsvorkommen erzeugt beide Ausgangs-Outputs beziehungsweise beide Zwischen-Outputs. Die Zwischen-Transaktion gibt den Coinbase-Output nach 100 Blöcken aus. [Coinbase-Reife](https://developer.bitcoin.org/devguide/block_chain.html)

## Adresshistorie und Esplora-Transport

Der [Bibliothekseinstieg](../src/address_history.rs) verwendet rust-bitcoin zur Adressvalidierung, Mainnet-Prüfung und Ableitung des exakten Ausgabeskripts. Formal gültige Witness-Programme werden unabhängig vom bekannten Skripttyp abgefragt. Eingabefehler und der Abdeckungsstatus der Quelle haben getrennte Rückgabetypen. [Adress-API von rust-bitcoin](https://docs.rs/bitcoin/0.32.102/bitcoin/struct.Address.html)

Die [Schnittstelle für die Adresshistorie](../src/address_history.rs) erhält ein validiertes Mainnet-Ausgabeskript und den Stichtagsblock. Sie liefert historische Outputs samt Status und gibt den regulären Graphen bei ausreichend belegter Abdeckung frei. Die Schnittstelle für die Input-Auflösung bleibt davon unabhängig.

Der [Esplora-Adapter](../src/esplora.rs) erhält einen injizierten Transport. Der [Client](../src/esplora/client.rs) ruft typisierte Esplora-Endpunkte ab und decodiert die Antworten. Der [Historienscan](../src/esplora/history.rs) ordnet historische Transaktionspositionen anhand der Block-TXID-Listen zu. Layer 0 endet bei der festgelegten Stichtagshöhe. Für den Abdeckungsnachweis zählt der Scan auch neuere Treffer mit und vergleicht die vollständige Seitenfolge mit den Skriptstatistiken unmittelbar vor und nach dem Abruf der ersten Seite. Wachstum nach der ersten Seite ändert die nachfolgenden Seiten hinter deren Cursor nicht. Ändern sich die Statistiken bereits während des Abrufs der ersten Seite, bleibt die Abdeckung offen. [Esplora HTTP API](https://github.com/Blockstream/esplora/blob/master/API.md)

Der [Historienscan](../src/esplora/history.rs) lädt und prüft zunächst die Historienseiten und hält nur die für die Weiterverarbeitung nötigen Angaben zu Ein- und Ausgaben. Daraus bestimmt er die Anzahl unterschiedlicher Blöcke mit passenden Outputs bis zum Stichtag. Er meldet diese Gesamtzahl vor dem ersten Blocklistenabruf und nach jedem erfolgreichen Blocklistenabruf den neuen Stand. Die Desktop-App verwendet diese Werte für den [Fortschrittsbalken](SPEC.md#13-performance-und-benutzerfreundlichkeit). Temporär gespeicherte Blockpositionen werden über Seitengrenzen hinweg wiederverwendet.

Der Client prüft das Abbruchsignal vor und nach jedem Transportaufruf und reicht es an den Transport weiter. Die Unterbrechung eines laufenden Aufrufs setzt voraus, dass der Transport das Signal während des Aufrufs auswertet. Bei einem nach der Transportbehandlung verbleibenden HTTP 429 oder 503 während der Paginierung endet der Abruf ohne weitere Blockabfragen. Der Scan übernimmt Ausgangs-Outputs nach erfolgreicher Positionsprüfung und meldet den neuen Stand. Ausgabebelege übernimmt er nach Prüfung der ganzen Seite. Bei Abbruch bleiben bereits übernommene Outputs als vorläufiges Ergebnis erhalten. Jeder Aufruf der Historienschnittstelle beginnt mit der ersten Seite und verwendet den vom Aufrufer übergebenen Stichtag. Für den erneuten Abruf gilt der [Ablauf für einen neuen Lauf](SPEC.md#121-vollständigkeit-der-adresshistorie).

Der [HTTP-Transport](../src/esplora/http_transport.rs) verwendet eine konfigurierbare HTTP(S)-Basis-URL und einen wiederverwendbaren asynchronen reqwest-Client auf einer Tokio-Laufzeit für den aufrufenden Worker. Die Frist gilt für die gesamte Anfrage bis zum Ende des Antwortkörpers. Der Transport prüft das bestehende Abbruchsignal im Abstand von 25 ms und beendet bei gesetztem Signal den laufenden Abruf, indem er dessen Future verwirft. Zeitüberschreitungen und Verbindungsfehler melden sich als `Unavailable`, erfolglose HTTP-Antworten mit ihrem Statuscode. Weiterleitungen werden als Statuscode zurückgegeben, damit Abfragen an den konfigurierten Anbieter gebunden bleiben. [reqwest-Client-Konfiguration](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html) · [Tokio-Zeitlimit](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html)

### Tor- und LAN-Transport

Der [Desktop-Einstieg](../src/main.rs) verdrahtet den [Anbieterkatalog](../src/data_provider.rs) mit der Factory für `HttpNetwork`. Jede neu übernommene Route erhält einen eigenen reqwest-Client samt Pool und Tokio-Laufzeit. Beim Wechsel des externen Anbieters am selben SOCKS-Endpunkt bleibt dieser Netzwerkzugang erhalten. Die Basis-URL und Drosselung liegen im [Esplora-Transport](../src/esplora/http_transport.rs). Die [Tor-Prüfung](../src/esplora/http_transport/tor_check.rs) verwendet denselben Netzwerkzugang mit einer fest vorgegebenen HTTPS-URL. Beim Start wird der direkte Zugang für Blockstream eingerichtet. Abfragen erfolgen nach einer Benutzeraktion.

Die [Adressregeln der Route](TOR-PLAN.md#21-adressen-und-http-client) verwenden kanonische Werte für Tor-SOCKS und LAN-API. Der Tor-Client setzt nach `ClientBuilder::no_proxy()` genau einen expliziten `Proxy::all` mit `socks5h`. Direkte Clients ignorieren Umgebungsproxies. Ein eigenes numerisches privates Ziel aktiviert die an diese Esplora-URL gebundene LAN-Route. Diese Route und Tor verweigern lokale DNS-Auflösung. Alle Routen sperren Redirects und lassen Rustls Zertifikatskette und Zielnamen prüfen.

### Beobachtungen für die SOCKS-Statusanzeige

Die [Transporttests](../src/esplora/http_transport/route_tests.rs) mit reqwest 0.13.5 zeigen folgende Grenzen für die [Statuszeile](TOR-PLAN.md#3-statuszeile).

| Beobachtung | Befund |
| --- | --- |
| `send().await` liefert HTTP-Header | Die Antwort belegt den Verbindungsweg über SOCKS, auch bei HTTP 404, bei Wiederverwendung der Verbindung und bei einem anschliessenden Body-Timeout. Die Beobachtung fällt vor der Status- und Body-Auswertung an. |
| `send().await` liefert `is_connect()` | TCP-Verbindungsverweigerung am SOCKS-Endpunkt, Ablehnung des Ziels durch SOCKS und ein TLS-Handshakefehler fallen unter dieselbe Klasse. Für die Anzeige ist der Aufbaufehler belegt. Die konkrete Erreichbarkeit des Proxys lässt sich aus diesem Merkmal allein nicht ableiten. |
| `is_timeout()` vor den Antwortheadern | Ein Timeout nach akzeptiertem SOCKS-Tunnel und empfangener HTTP-Anfrage wurde ohne `is_connect()` gemeldet. Ein solcher Fehler bleibt für die Statusanzeige mehrdeutig. |

Die Desktop-Fehlermeldung für einen unerreichbaren SOCKS-Endpunkt erfordert einen eindeutigen Fehler des TCP-Verbindungsaufbaus. Der Transport prüft in der gebundenen reqwest/hyper-util-Version, ob die Fehlerkette den fehlgeschlagenen Verbindungsaufbau zum numerischen Proxy meldet. Der SOCKS-Fehler unterscheidet diese Phase von der Aushandlung, reicht den zugrunde liegenden Betriebssystemfehler jedoch nicht über `Error::source` weiter. SOCKS-Zielabweisung, TLS-Fehler und mehrdeutige Timeouts lösen diese Meldung nicht aus. Der Worker meldet den beobachteten Endpunkt mit dem Abschluss des betroffenen Auftrags.

Der Transport erfasst die Beobachtung vor der Abbildung auf `TransportError`. Jede Abrufgruppe kombiniert die endgültigen Beobachtungen ihrer Anfragen nach möglichen Wiederholungen. Die Route publiziert den neuen [SOCKS-Zustand](../src/esplora/http_transport/socks_status.rs) bei Abschluss der Gruppe und verwirft die Beobachtungen abgebrochener Gruppen. Die Desktop-App liest einen Zustandswert und zeichnet die Statuszeile bei aktivem Auftrag regelmässig neu. [Gruppenregeln](TOR-PLAN.md#3-statuszeile)

### Prüfergebnis und Analysesperre

Der [Prüfworker](../src/desktop/tor_checks.rs) liefert ein typisiertes Ergebnis zur beim Start gebundenen Routenkennung. Die Prüfung behandelt eine strikte boolesche `IsTor`-Antwort, begrenzt den gelesenen Antwortkörper und verwirft HTTP- und Lesefehler als Prüffehler. Der Desktop speichert Ergebnis und Sperre pro kanonischem SOCKS-Endpunkt getrennt vom Verbindungszustand der Route. Die Startsperre gilt bis zur Fertigmeldung. Der Desktop prüft die Routenkennung und die Analysesperre bei der Auftragsübergabe für Historie und Layer. [Prüfregeln](TOR-PLAN.md#31-manuelle-tor-prüfung) · [Anbieterbindung pro Lauf](#anbieterbindung-pro-lauf)

### Parallelabruf und Drosselung

Der [HTTP-Transport](../src/esplora/http_transport.rs) verarbeitet Gruppen von bis zu drei unabhängigen HTTP-Anfragen und liefert die Antworten in der Reihenfolge der angeforderten Pfade. Der [Historienscan](../src/esplora/history.rs) bündelt eindeutige Blocklisten pro Seite. Die Input-Quelle lädt bei einem Blocklistenabruf bis zu zwei unabhängige Vorgängertransaktionen für folgende offene Inputs vor. Die [Engine](../src/ancestry.rs) erhält dabei Ergebnisse und Fortschrittsereignisse als Werte in Input-Reihenfolge. Alternative Quellen behalten über die Standardmethoden den Einzelabruf. [Performance und Benutzerfreundlichkeit](SPEC.md#13-performance-und-benutzerfreundlichkeit)

Drei gleichzeitige Anfragen sind der gewählte Startwert. Blockstreams öffentliche Esplora-Dokumentation nennt keine garantierte Parallelitätsgrenze. Bei 429 ohne gültiges `Retry-After` wartet der Transport zwei Sekunden. Andernfalls berücksichtigt er den angegebenen Sekundenwert oder HTTP-Zeitpunkt. Bereits laufende Anfragen können abschliessen. Danach wiederholt der Transport gedrosselte Anfragen je einmal und wartet im seriellen Modus mindestens 500 ms nach jeder Antwort. Ein erneutes Drosselungssignal verlängert die Pause. Stichtag, Historie und Rückverfolgung teilen sich für dieselbe eingerichtete Anbieterinstanz den Transportzustand. Die App behält diesen Modus beim Fortsetzen und bei neuen Läufen mit derselben Instanz bei. [Blockstream Esplora API](https://github.com/Blockstream/esplora/blob/master/API.md) · [HTTP Retry-After](https://www.rfc-editor.org/rfc/rfc9110.html#name-retry-after)

### Grenze der Esplora-Historie

Die Schnittstelle von Esplora bietet keinen Stichtagsparameter für die Historie und bezeichnet den Seitencursor nur durch eine TXID. Der [Blockstream-Testlauf](archive/2026-12-19.md#blockstream-testlauf) belegt die Abdeckung gemäss Quelle für eine mehrseitige Mainnet-Historie. Das Abrufverhalten bei länger anhaltender Last ist ein Prüfpunkt für grössere Analysen. [Fachlicher Massstab](SPEC.md#121-vollständigkeit-der-adresshistorie)

### Ausgabestatus der Ausgangs-Outputs

Der [Historienscan](../src/esplora/history.rs) wertet die Input-Referenzen bereits übernommener Esplora-Seiten aus, einschliesslich reiner Ausgabetransaktionen. Er gleicht Outpoint, Ausgabeskript und Betrag ab. Für Ausgaben im selben Block nutzt er die bereits geladenen Blockpositionen. Mehrdeutige oder widersprüchliche Belege bleiben offen. Der Status gelangt als Wert in den Output-Metadaten zur [Engine](../src/ancestry.rs), die ihn um Belege aus aufgelösten Graphkanten ergänzt und die [Anzahlen](../src/statistics.rs) für die Oberfläche berechnet. [Fachliche Anzeige](SPEC.md#71-ausgabestatus)

### Esplora-Stichtagsabruf

Der [Esplora-Adapter](../src/esplora.rs) liest zuerst den Hash der Kettenspitze über `/blocks/tip/hash` und danach die Daten genau dieses Blocks über `/block/:hash`. Der zurückgegebene Hash muss mit dem angefragten übereinstimmen. Damit stammen Höhe und Hash aus demselben Blockdatensatz, auch wenn die Kette zwischen den Abrufen wächst. Beide Anfragen verwenden den bestehenden Abbruch- und Fehlerpfad des Clients. Der Aufrufer übernimmt den resultierenden [Stichtag](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) in den neuen Lauf und verwendet ihn bei späteren Abrufen desselben Laufs weiter. [Esplora HTTP API](https://github.com/Blockstream/esplora/blob/master/API.md#blocks)

### Esplora-Input-Auflösung

Die [Input-Quelle](../src/esplora/ancestry_source.rs) wird mit einem Transport und dem festen Stichtag des Analysestands erstellt. Sie liest die TXID der ausgebenden Transaktion anhand der Blockposition und hält deren geprüfte Input-Liste für die anschliessenden Einzelabrufe bereit. Für den Vorgänger prüft sie die bestätigte Blockhöhe, die Position anhand der Block-TXID-Liste und den Output-Index. Die zeitliche Reihenfolge prüft sie mit derselben Regel wie die Engine, einschliesslich früherer Positionen im selben Block. Alle Abrufe reichen das Abbruchsignal durch den bestehenden Client an den Transport weiter. [Esplora HTTP API](https://github.com/Blockstream/esplora/blob/master/API.md)

Die Input-Quelle hält höchstens eine Positionsliste bereit und übernimmt sie nach erfolgreicher Auflösung zusammen mit dem Block-Hash. Aufeinanderfolgende Auflösungen im selben Block sparen so den erneuten Abruf der vollständigen Liste. Scheitert eine Auflösung nach Zugriff auf die Liste, kann der nächste Versuch sie frisch laden. Die Quelle speichert ausserdem bis zu 4096 erfolgreich und eindeutig aufgelöste Vorgänger nach TXID und Output-Index. Ist der Cache voll, ersetzt sie den ältesten Eintrag. Bei einem Treffer prüft sie die Input-Referenz und zeitliche Reihenfolge im aktuellen Kontext. Ein neuer Lauf beginnt mit einer neuen Input-Quelle und leerem Cache. [Redundante Datenabfragen vermeiden](SPEC.md#13-performance-und-benutzerfreundlichkeit)

Ein einzelner TXID-Abruf belegt bei den beiden bekannten Mainnet-BIP30-Duplikaten das ausgegebene historische Vorkommen nicht. Liefert Esplora die Coinbase aus einem der vier beteiligten Blöcke, bleibt die Referenz als mehrdeutig offen. [Bitcoin Core](https://github.com/bitcoin/bitcoin/blob/master/src/validation.cpp)

Beim Blockstream-Test am 15. Dezember 2026 lieferten die blockbezogenen Coinbase-Abfragen für 91’812 und 91’842 sowie für 91’722 und 91’880 jeweils dieselbe TXID. Der Abruf nur anhand der TXID lieferte je das ältere Vorkommen. Die Skripthistorien enthielten je beide Vorkommen auf derselben Seite. Mit der doppelten TXID als Cursor lieferte Blockstream in beiden Fällen eine leere Folgeseite. Das Verhalten bei einem Duplikat auf einer natürlichen Seitengrenze bleibt offen. [Esplora-API](https://github.com/Blockstream/esplora/blob/master/API.md)

## Analyseablauf und Desktop-Start

Der [lokale Datensatz](../src/example.rs) liefert den Beispielstichtag, die Historie und die Input-Auflösung. Seine Beispieladresse dient der [Desktop-App](../src/desktop.rs) beim Anbieterwechsel zugleich als Kennzeichen für synthetische Daten. Für andere gültige Adressen ist die Abdeckung im Offline-Beispiel nicht überprüfbar.

Der [fensterlose Analyseablauf](../src/analysis.rs) hält die Adresse, den Stichtag, den zeitlichen Bezugspunkt für das Output-Alter, den Historienstatus und den Graphen. Er stellt auch vorläufige Outputs lesend bereit und prüft bei jedem Layer-Befehl die Freigabe. Graph und Quellen werden über Bibliothekstypen und die vorhandenen Quellenschnittstellen verwendet. [Vollständigkeit der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie)

Die Adresseingabe validiert den Auftrag und hält den Altersbezugspunkt vor dem Quellenaufruf fest. Bei angezeigten Ergebnissen hält der Desktop den validierten Auftrag zunächst im [Bestätigungsdialog](SPEC.md#9-einzelne-analyseläufe) zurück. Ein erforderlicher Datenschutzhinweis folgt auf die Bestätigung. Beim Start des [neuen Laufs](SPEC.md#9-einzelne-analyseläufe) setzt der Desktop den Graphen samt Auswahl und Kamera zurück. Ein [Hintergrundthread](../src/desktop/history_loader.rs) ermittelt den Stichtagsblock und lädt die Historie am ermittelten Stichtag über dieselbe Quelle. Er reicht das Abbruchsignal für beide Schritte weiter und meldet den festgelegten Stichtag, Fortschritt und Ergebnis an die Desktop-App. Scheitert die Stichtagsermittlung oder wird sie abgebrochen, zeigt die App den Grund und der Worker beendet den Auftrag vor der Historienabfrage. Bei einem späteren Abbruch zeigt die App den Historienbericht des aktuellen Laufs samt geprüften Outputs als auswählbaren Layer 0 mit gesperrter Rückverfolgung. Quellen mit rein synchronem Historienabruf liefern nach dessen Rückkehr im Abbruchfall einen leeren Bericht. [Vollständigkeit der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie)

Ein [eigener Worker](../src/desktop/layer_worker.rs) führt jeweils einen angeforderten Layer aus. Der Desktop behält den lesbaren Analysestand, während der Worker eine Kopie bearbeitet. Historienabruf und Layer-Untersuchung laufen nacheinander, damit ein Layer-Ergebnis zu seiner Analyse gehört. Die [Engine](../src/ancestry.rs) legt zu Beginn die Arbeitsliste fest, reicht das Abbruchsignal an die Quelle weiter und meldet den [Fortschritt](SPEC.md#13-performance-und-benutzerfreundlichkeit) nach jedem Versuch. Quellen, die das Signal auswerten, können einen laufenden Abruf beenden. Die Standardimplementierung wartet auf den laufenden synchronen Aufruf. Die Engine verwirft ein nach dem Abbruch eintreffendes Ergebnis und behält bereits übernommene Kanten. Der Worker hält für die Anzeige den jüngsten Zählerstand bereit und bündelt die Aktualisierung der Oberfläche. Nach dem Schritt berechnet die Engine die Layer neu. Die Desktop-App übernimmt auch das Teilergebnis eines abgebrochenen Schritts und behält Auswahl und Zoom bei.

Die Engine liefert für den [Fortschrittsbalken](SPEC.md#13-performance-und-benutzerfreundlichkeit) den Input-Zähler als eigenes Ereignis. Bereits geladene Referenzen bestimmen die Anzahl offener Inputs beim Fortsetzen. Andernfalls beginnt die Engine mit der Input-Anzahl aus den Output-Metadaten und gleicht sie mit der abgerufenen Liste ab. Die genaue Zahl der HTTP-Aufrufe ergibt sich während der [Esplora-Input-Auflösung](#esplora-input-auflösung), da Vorgängerantworten und Cache-Treffer bestimmen, welche Blocklisten die Quelle laden muss.

### Einstellungen und Anbieterauswahl

[`AppSettings`](../src/preferences.rs) bündelt die bestätigten Einstellungswerte. Voreinstellungen haben feste Kennungen unabhängig von Anzeigename und Reihenfolge. Der [Einstellungsdialog](../src/desktop/settings.rs) bearbeitet eine Kopie der Einstellungen und erhält die Anbieteroptionen als Anzeigedaten. «Übernehmen» gibt den Entwurf an die App zurück. Sie löst die Anbieterauswahl und den [Netzwerkzugang](#tor--und-lan-transport) über den Katalog auf und übernimmt beides gemeinsam mit dem Einstellungswert. Die Validierung sendet keine Netzwerkanfragen. Die letzte bestätigte eigene URL und der SOCKS-Endpunkt bleiben beim Wechsel der Abrufart verfügbar. [Datenanbieter](SPEC.md#14-datenanbieter)

Die App hält `AppSettings` für die laufende Sitzung. Weitere Optionen können den typisierten Einstellungen hinzugefügt werden. Wenn Einstellungen über Neustarts erhalten bleiben sollen, kann der Desktop-Einstieg sie aus einem versionierten Speicherformat laden und die App sie nach erfolgreicher Übernahme speichern. Das Speicherformat verwendet stabile Kennungen und Standardwerte für später hinzugefügte Felder. Der Dialog arbeitet weiterhin mit Einstellungswerten, während der Katalog die gewählte Anbieterinstanz bereitstellt.

### Systemzeitzone der Anzeige

Für die [lokale Anzeige der Blockzeiten](SPEC.md#131-anzeige-der-systemzeitzone) liest der Desktop-Einstiegspunkt mit Jiff die Linux-Systemzeitzone und übergibt sie als Wert an die Oberfläche. Jiff verwendet die Systemdaten für zeitspezifische UTC-Versätze. Die Umrechnung bleibt auf die Desktop-Darstellung beschränkt, sodass fachliche Zeitstempel, Altersdauern und Jahressummen auf derselben Basis berechnet werden.

### Anbieterbindung pro Lauf

Beim eigenen Esplora-Anbieter validiert der HTTP-Transport die API-Basis-URL bei der Einrichtung. Er akzeptiert HTTP(S)-URLs ohne Zugangsdaten, Query oder Fragment. Die normalisierte URL bindet Historien- und Input-Quelle an denselben Endpunkt und dient als Schlüssel für die Datenschutzbestätigung. Der Anwendungskopf zeigt für einen begonnenen Lauf weiterhin dessen Anbieter und, sobald er feststeht, den Stichtag.

Beim bestätigten Start bindet der [Desktop](../src/desktop.rs) die Historien- und Layer-Worker an den gewählten Anbieter. Die Worker erhalten ihre Quelle bei der Einrichtung, ihre Aufträge und Meldungen tragen die Kennung des Laufs und bei einem Online-Lauf die der Route. Der Layer-Worker erstellt die Input-Quelle beim ersten Layer-Auftrag und behält sie für Fortsetzungen desselben Laufs. Ein neuer Lauf erhält neue Worker und einen leeren Input-Cache.

Ein Routenwechsel ist bis zur Fertigmeldung eines Auftrags und während der Startbestätigung gesperrt. Der Desktop verwirft beim Wechsel die Online-Worker des alten Laufs und behält den lesbaren Graphen. Er akzeptiert nur Meldungen des aktuellen Laufs und prüft dessen Routenkennung vor weiteren Abrufen. Eine neue Route erhält eine neue Kennung, auch bei Rückkehr zu einem früheren Endpunkt. Äquivalente Endpunktschreibweisen behalten ihre Kennung. Die Einstellung eines anderen Anbieters auf derselben Route ändert die Anbieterbindung des laufenden Graphen nicht. [Routenlebensdauer](TOR-PLAN.md#22-verdrahtung-und-lebensdauer)

### Datenschutzhinweis vor dem Online-Lauf

Der [Desktop](../src/desktop.rs) hält den validierten Auftrag und den gewählten Anbieter fest, bis der Benutzer den [Hinweisdialog](../src/desktop/privacy_notice.rs) mit Anbieternamen und API-Basis-URL bestätigt oder schliesst. Erst nach der Bestätigung setzt die App den Analysestand zurück und übergibt den Auftrag zur Stichtagsermittlung. Die Bestätigung gilt innerhalb der Sitzung für den konfigurierten Endpunkt. Lokale Anbieter starten ohne Hinweis. [Datenschutz](SPEC.md#15-datenschutz)

## Graphansicht

Die [Analyseansicht](../src/desktop/analysis_view.rs) zeigt den Historienstatus und gibt Layer-Anforderungen an die Desktop-App zurück. Die [Graphansicht](../src/desktop/graph_view.rs) zeichnet den Graphen über eine lesende Referenz und verwaltet Auswahl, Zoom und Verschiebung. Nach einem Layer-Schritt berechnet das [Layout](../src/desktop/graph_layout.rs) die Positionen neu. Zeilen mit unveränderter Belegung behalten ihre Position. Die [Output-Details](../src/desktop/output_details.rs) verwenden die [Output-Metadaten](../src/output.rs) aus der Datenquelle. Die Esplora-Historie übernimmt Betrag, Skript, Blockzeit sowie Input- und Output-Anzahl aus der bestätigten Transaktion. Die Anzeige des [Ausgabestatus](SPEC.md#71-ausgabestatus) verwendet die Anzahl der vom Layout bereits gezählten eingehenden Graphkanten.

Die [Pfadstatistik](../src/paths.rs) zählt die bekannten Pfade zum ausgewählten Output in Transaktionsreihenfolge. Sie hält je erreichendem Ausgangs-Output Anzahl, kürzeste und längste Distanz fest. Auswahl und Graphänderungen aktualisieren die Werte. [Pfadanalysen](SPEC.md#83-pfadanalysen)

Die [Adresstypanzeige](SPEC.md#7-informationen-zu-einzelnen-knoten) verwendet den von rust-bitcoin erkannten Typ der aus dem Output-Skript abgeleiteten Adresse. P2SH enthält den Hash des Einlöseskripts. Ob dieses Skript Nested SegWit verwendet, bleibt anhand der Adresse offen. [BIP 16](https://bips.dev/16/)

Das Layout ermittelt die insgesamt anliegenden und die ausgehenden Graphkanten. Die Gruppierungsrahmen folgen aufeinanderfolgenden Output-Knoten eines historischen Transaktionsvorkommens in derselben Zeile. Die Option ist anfangs ausgeschaltet. Beim Umschalten behalten Knoten ihre Position und ihre Auswahlschaltfläche. [Visuelle Unterscheidung](SPEC.md#61-visuelle-unterscheidung)

Die Fensterbreite bestimmt, ob der Detailbereich neben dem Graphen oder als Dialog erscheint. Neben dem Graphen wächst der Detailbereich mit dem verfügbaren Platz auf bis zu 400 logische Pixel. Beim Einpassen berücksichtigt die Kamera die gesamten Graphabmessungen und hält den Bereich der schwebenden Schaltflächen frei. Eine ungültige Adresse bleibt im Eingabefeld und die bisher geladene Analyse bleibt mit ihrer Adresse sichtbar. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten) · [Bedienbarkeit](SPEC.md#13-performance-und-benutzerfreundlichkeit)

### Externe Explorer-Links

Die [Desktop-Linkauswahl](../src/desktop/block_explorer.rs) verwendet den in der historischen Output-Kennung gespeicherten Block-Hash für die Blockseite von mempool.space und bildet eindeutige TXIDs auf die Transaktionsseite ab. Für die vier bekannten BIP30-Vorkommen verwendet sie dieselbe Erkennung wie die [Esplora-Input-Auflösung](#esplora-input-auflösung). Die Linkauswahl verwendet die Daten des geladenen Graphen. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten)

[Output-Details](../src/desktop/output_details.rs) und [Tor-Einrichtungshilfe](../src/desktop/settings.rs) melden eine typisierte Linkaktivierung an die [zentrale Browser-Aktion](../src/desktop/browser.rs). Der Desktop entscheidet anhand der übernommenen Route, ob die Aktion sofort an eframe übergibt oder den Warnhinweis öffnet. Link-Widgets erfassen dieselben Aktivierungen wie egui-Hyperlinks, einschliesslich Mittelklick und Modifikatortasten. Der Dialog hält genau ein Ziel und verbraucht es bei der bestätigten Übergabe. [Browser-Verhalten](SPEC.md#15-datenschutz)

### Layer-Filter

Der [Filter](../src/desktop/graph_layer_filter.rs) verwaltet die ausgeblendeten Layer-Nummern als Ansichtsstatus des aktuellen Laufs. Die [Graphansicht](../src/desktop/graph_view.rs) verwendet diese Sichtbarkeit beim Zeichnen der Layer-Hilfslinien, Transaktionsrahmen, Kanten und Knoten. Die Knoten behalten ihre Positionen im vollständigen Layout. Das Popover sitzt neben der Graphsuche und rendert bei langen Layer-Listen nur die Zeilen im Scrollbereich. Ein neuer Lauf beginnt mit sichtbaren Layern. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten)

### Minimap

Die [Minimap](../src/desktop/graph_minimap.rs) bildet die Grenzen des vollständigen Graphlayouts massstabsgetreu ab. Sie zeichnet die sichtbaren Layer anhand der Zahl und Anordnung ihrer Knoten. Bei sehr kleinen Abständen fasst sie Knoten und Layer zu Linien zusammen. Die [Graphansicht](../src/desktop/graph_view.rs) projiziert den aktuellen Kameraausschnitt in die Minimap und verwendet die umgekehrte Abbildung für Klickziele. Sie behält die Schalterstellung beim Zurücksetzen des Analysestands bei. Beim Einpassen berücksichtigt sie die jeweils sichtbaren Bedienelemente. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten)

### Hervorhebung gemeinsamer Vorfahren

Bei Graphänderungen ermittelt die [Engine](../src/paths.rs) je Knoten einen erreichenden Ausgang und vermerkt das Zusammentreffen unterschiedlicher Ausgänge. Die [Graphansicht](../src/desktop/graph_view.rs) verwendet für markierte Knoten hellere Varianten der Hintergrundfarben von Zwischen-, Ausgangs- und Coinbase-Outputs. So ist die Hervorhebung auch unterhalb der Beschriftungsstufe sichtbar. Markierte Knoten tragen die Kennzeichnung im zugänglichen Namen. Der Schalter sitzt neben dem Layer-Filter und meldet seinen Umschaltzustand. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten)

### Graphsuche

Die [Engine](../src/ancestry.rs) vergleicht Adresssuchen mit dem exakten Mainnet-Ausgabeskript und TXID-Suchen mit der vollständigen ID in Anzeigereihenfolge. Sie gibt die stabilen Knotenindizes aller Treffer zurück. Die [Suchoberfläche](../src/desktop/graph_search.rs) öffnet über die Lupe neben «Statistik» rechts in der Graph-Werkzeugleiste. Das Popover richtet sich an der Lupe aus, passt seine Breite dem verfügbaren Platz an und fokussiert beim Öffnen das Suchfeld. Die Trefferliste aktualisiert sich bei Änderungen der Eingabe oder des Graphen. Sie zeigt Output-Index, Blockhöhe und Transaktionsposition sowie den Block-Hash im Kurzhinweis. Längere Listen rendern nur die sichtbaren Zeilen. Enter wählt einen einzelnen Treffer aus, Escape schliesst die Suche. [Interaktionsmöglichkeiten](SPEC.md#62-interaktionsmöglichkeiten)

### Analyse-Statistik

Die [Engine](../src/statistics.rs) aggregiert die [allgemeinen Kennzahlen](SPEC.md#81-allgemeine-kennzahlen) beim Laden der Historie und nach jedem Layer-Schritt. Sie summiert die verfügbaren Ausgangs-Outputs exakt in Satoshis. Die Oberfläche verwendet den bestehenden BTC-Formatter. Der [Analysestand](../src/analysis.rs) enthält den Graphen und seine Kennzahlen, sodass die Desktop-App sie gemeinsam übernimmt. Die [Übersicht](../src/desktop/analysis_statistics.rs) liest den aktuellen Untersuchungs-Layer aus dem Worker-Status und zeigt die Verteilung der bekannten Outputs als segmentierten Balken mit absoluten Zahlen. «Statistik» wechselt im breiten Fenster den Inhalt der Seitenleiste und öffnet im schmalen Fenster einen scrollbaren Dialog. Ihr aktiver Zustand verwendet dieselben blaugrauen Farben wie die [Graphsuche](#graphsuche).

Die [Coinbase-Herkunft](SPEC.md#82-coinbase-herkunft) wird ebenfalls mit dem Graphen übernommen. Ein gemeinsamer Durchlauf über die historischen Coinbase-Transaktionsvorkommen ermittelt Extremwerte und Verteilungen. Die Engine verwendet die von rust-bitcoin definierte Mainnet-Halving-Periode und liefert die Gruppen aufsteigend nach UTC-Jahr und nach der ersten Blockhöhe der Epoche. Im aufklappbaren Bereich stehen die beiden zeitlichen Extremwerte mit UTC-Blockzeit, Blockhöhe und Alter nebeneinander. Für das Alter verwendet die Übersicht dieselbe Formatierung und denselben Bezugspunkt wie die Output-Details.
