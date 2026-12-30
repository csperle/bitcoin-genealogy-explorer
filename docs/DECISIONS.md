# Technische Entscheidungen

## Übersicht

| ID | Entscheidung | Status |
| --- | --- | --- |
| ADR-001 | [Engine und Desktop in einem Cargo-Paket](#adr-001--engine-und-desktop-in-einem-cargo-paket) | Akzeptiert |
| ADR-002 | [Historische Output-Identität und BIP30](#adr-002--historische-output-identität-und-bip30) | Akzeptiert |
| ADR-003 | [Abbrechbarer Esplora-Transport](#adr-003--abbrechbarer-esplora-transport) | Akzeptiert |
| ADR-004 | [Gemeinsamer Netzwerkzugang pro Route](#adr-004--gemeinsamer-netzwerkzugang-pro-route) | Akzeptiert |
| ADR-005 | [Anbieterweite Drosselung und geordnete Auswertung](#adr-005--anbieterweite-drosselung-und-geordnete-auswertung) | Akzeptiert |
| ADR-006 | [Stichtag und Abdeckung der Esplora-Historie](#adr-006--stichtag-und-abdeckung-der-esplora-historie) | Akzeptiert |
| ADR-007 | [Ausgabebelege aus Historie und Graph](#adr-007--ausgabebelege-aus-historie-und-graph) | Akzeptiert |
| ADR-008 | [Ausführung und Übernahme von Analyseschritten](#adr-008--ausführung-und-übernahme-von-analyseschritten) | Akzeptiert |
| ADR-009 | [Einstellungen und Bindung an den Analyselauf](#adr-009--einstellungen-und-bindung-an-den-analyselauf) | Akzeptiert |
| ADR-010 | [SOCKS-Beobachtung und Tor-Prüfergebnis](#adr-010--socks-beobachtung-und-tor-prüfergebnis) | Akzeptiert |
| ADR-011 | [Zentrale Freigabe externer Zugriffe](#adr-011--zentrale-freigabe-externer-zugriffe) | Akzeptiert |
| ADR-012 | [Exakte Pfadstatistik ohne Pfadlisten](#adr-012--exakte-pfadstatistik-ohne-pfadlisten) | Akzeptiert |
| ADR-013 | [Graphansicht auf einem gemeinsamen Layout](#adr-013--graphansicht-auf-einem-gemeinsamen-layout) | Akzeptiert |
| ADR-014 | [Einheitliche Adressprüfung und Skriptableitung](#adr-014--einheitliche-adressprüfung-und-skriptableitung) | Akzeptiert |
| ADR-015 | [Lokale Blockzeiten und UTC-Statistik](#adr-015--lokale-blockzeiten-und-utc-statistik) | Akzeptiert |
| ADR-016 | [Transaktionsmuster pro historischem Vorkommen](#adr-016--transaktionsmuster-pro-historischem-vorkommen) | Akzeptiert |

## ADR-001 – Engine und Desktop in einem Cargo-Paket

**Status** Akzeptiert

**Kontext.** Die [Rückverfolgung](SPEC.md#32-rückverfolgung-der-herkunft) muss ohne Fenster und ohne Zugriff auf eine öffentliche API prüfbar sein.

**Entscheidung.** Die Engine ist ein Bibliotheksziel, die Desktop-App ein Binärziel im [selben Paket](../Cargo.toml). Die Engine erhält Datenquellen über Schnittstellen und prüft die Zulässigkeit jedes Layer-Befehls selbst. So gelten dieselben Regeln auch für lokale Quellen und vorläufige Ergebnisse.

**Konsequenzen.** Beide Ziele teilen Manifest und [Toolchain](../AGENTS.md#goal-and-stack). Die Engine lässt sich separat testen. Die Trennung von Fachlogik und Oberfläche muss innerhalb des Pakets gewahrt bleiben.

## ADR-002 – Historische Output-Identität und BIP30

**Status** Akzeptiert

**Kontext.** Eine TXID kann in verschiedenen Blöcken vorkommen. Eine falsche Zuordnung würde sowohl die [Abstammung](SPEC.md#42-kanten) als auch das Ziel eines Explorer-Links verfälschen.

**Entscheidung.** Die Engine verwendet die [historische Output-Identität](SPEC.md#41-knoten) und prüft TXID, Output-Index und zeitliche Reihenfolge unabhängig von der Quelle. Die [Esplora-Quelle](../src/esplora/ancestry_source.rs) und die [Explorer-Linkauswahl](../src/desktop/block_explorer.rs) verwenden dieselbe Erkennung der bekannten BIP30-Duplikate.

**Alternative.** TXID und Output-Index allein reichen nicht aus. Bei den Blockpaaren 91’812/91’842 und 91’722/91’880 lieferte Blockstream je TXID nur die ältere Coinbase, obwohl die Skripthistorie beide Vorkommen enthielt. [Bitcoin Core](https://github.com/bitcoin/bitcoin/blob/master/src/validation.cpp)

**Konsequenzen.** Eine Quelle muss die Blockposition belegen können. Ohne eindeutigen Nachweis bleiben Lücken im Graphen. Auch bei zwischengespeicherten Vorgängern muss die Engine die Referenz im jeweiligen Kontext erneut prüfen.

## ADR-003 – Abbrechbarer Esplora-Transport

**Status** Akzeptiert

**Kontext.** Während eines [Abrufs](SPEC.md#13-performance-und-benutzerfreundlichkeit) kann der Benutzer abbrechen, auch wenn der Server noch keine Daten liefert.

**Entscheidung.** Die Esplora-Quellen nutzen einen austauschbaren [HTTP-Transport](../src/esplora/http_transport.rs). Asynchrones reqwest auf Tokio erlaubt, laufende Anfragen abzubrechen und das [Zeitlimit](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html) auf den gesamten Antwortkörper auszudehnen.

**Konsequenzen.** Historie und Input-Auflösung lassen sich offline prüfen. Der Transport muss die Laufzeit verwalten und HTTP-Statuscodes für die Drosselung erhalten. Rein synchrone Ersatzquellen können auf einen Abbruch erst nach ihrer Rückkehr reagieren.

## ADR-004 – Gemeinsamer Netzwerkzugang pro Route

**Status** Akzeptiert

**Kontext.** Die [Tor-Prüfung](SPEC.md#144-manuelle-tor-prüfung) soll dieselbe Route verwenden wie die Analyse. Mehrere Anbieter können über dieselbe Route erreichbar sein.

**Entscheidung.** Jede Route besitzt einen eigenen HTTP-Client mit Verbindungspool und Laufzeit. Esplora und Tor Check teilen den HTTP-Client. Die [Protokollauswahl](../src/provider.rs) und [Electrum](../src/electrum.rs) nutzen dieselbe Laufzeit und [Routenbindung](SPEC.md#141-adressen-und-routenbindung) für [TCP und TLS](../src/esplora/http_transport/stream.rs). Kanonische Endpunkte halten Prüf- und Verbindungsziel identisch. Tor verwendet SOCKS mit entfernter Namensauflösung.

**Konsequenzen.** Ein Anbieterwechsel auf derselben Route kann den Pool weiterverwenden. Basis-URL und Drosselung müssen deshalb getrennt vom gemeinsamen Zugang verwaltet werden. Ein Routenwechsel erfordert die Ablösung des bisherigen Zugangs.

**Referenzen.** [Client-Konfiguration](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html) · [Tor-SOCKS](https://spec.torproject.org/socks-extensions.html) · [Interne Tor-Ziele](https://manpages.debian.org/unstable/tor/torrc.5.en.html#ClientRejectInternalAddresses) · [IPv4](https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml) · [IPv6](https://www.iana.org/assignments/iana-ipv6-special-registry/iana-ipv6-special-registry.xhtml)

## ADR-005 – Anbieterweite Drosselung und geordnete Auswertung

**Status** Akzeptiert

**Kontext.** Die [Esplora-API](https://github.com/Blockstream/esplora/blob/master/API.md) garantiert keine feste Parallelitätsgrenze. Historie und Layer-Schritte belasten denselben Anbieter.

**Entscheidung.** Alle Aufträge einer Anbieterinstanz teilen den [Drosselungszustand](SPEC.md#13-performance-und-benutzerfreundlichkeit). Der [Transport](#adr-003--abbrechbarer-esplora-transport) wertet parallel eintreffende Antworten in Auftragsreihenfolge aus, damit die Ankunftsreihenfolge den Fortschritt nicht verändert.

**Konsequenzen.** Ein neuer Auftrag respektiert die bisherige Drosselung. Eine langsame Antwort kann die Auswertung bereits eingetroffener Ergebnisse verzögern.

## ADR-006 – Stichtag und Abdeckung der Esplora-Historie

**Status** Akzeptiert

**Kontext.** Die Kette kann während des Abrufs wachsen. Esplora bietet für Skripthistorien weder einen Stichtagsparameter noch einen eindeutigen Cursor bei doppelten TXIDs.

**Entscheidung.** Die Quelle ruft die [Stichtagshöhe](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) anhand des zuvor ermittelten Block-Hashes ab. So beziehen sich beide Angaben auch bei Kettenwachstum auf denselben Block. Sie gleicht die gesamte Seitenfolge einschliesslich neuerer Treffer mit den Skriptstatistiken vor und nach der ersten Seite ab. Erst danach prüft sie die historischen Positionen anhand der benötigten Blocklisten.

**Konsequenzen.** Blocklisten lassen sich seitenübergreifend nutzen und der Gesamtumfang der Blockprüfung steht vorab fest. Änderungen im ersten Abfragefenster können den [Abdeckungsnachweis](SPEC.md#121-vollständigkeit-der-adresshistorie) verhindern. Die Prüfung bleibt von den Angaben der Quelle abhängig.

**Referenzen.** [Esplora-Blockabfragen](https://github.com/Blockstream/esplora/blob/master/API.md#blocks) · [Historienabgleich](../src/esplora/history.rs)

## ADR-007 – Ausgabebelege aus Historie und Graph

**Status** Akzeptiert

**Kontext.** Der [Ausgabestatus](SPEC.md#71-ausgabestatus) eines Ausgangs-Outputs kann bereits vor dem ersten Layer-Schritt bekannt sein. Eine ausgebende Transaktion kann in der Historie erscheinen, ohne selbst einen Ausgangs-Output zu erzeugen.

**Entscheidung.** Die Historienauswertung berücksichtigt auch reine Ausgabetransaktionen. Sie gleicht Outpoint, Skript, Betrag und bei gleichem Block die Position ab. Eindeutig aufgelöste Graphkanten ergänzen diese Belege.

**Konsequenzen.** Die Anzeige benötigt keinen separaten Abruf. Bei lückenhafter Historie muss die Auswertung zwischen einer belegten Ausgabe und einem fehlenden Nachweis unterscheiden.

## ADR-008 – Ausführung und Übernahme von Analyseschritten

**Status** Akzeptiert

**Kontext.** Während eines [Layer-Schritts](SPEC.md#5-ablauf-einer-analyse) soll der Desktop navigierbar bleiben. Ein Abbruch kann bereits aufgelöste und noch offene Inputs hinterlassen.

**Entscheidung.** Historien- und Layer-Aufträge laufen nacheinander. Der Layer-Worker bearbeitet eine Kopie des Analysestands mit einer zu Beginn festgelegten Arbeitsliste. Graph und [Kennzahlen](SPEC.md#81-allgemeine-kennzahlen) werden gemeinsam übernommen, damit sie denselben Stand zeigen.

**Konsequenzen.** Die Kopie benötigt zusätzlichen Speicher. Der kooperative Abbruch muss bereits ermittelte Teilergebnisse erhalten und verspätete Meldungen aussortieren. Der Fortschritt bezieht sich auf Inputs, weil Cache und gemeinsam verwendete Blocklisten die Zahl der HTTP-Anfragen verändern.

## ADR-009 – Einstellungen und Bindung an den Analyselauf

**Status** Akzeptiert

**Kontext.** Benutzer können [Anbieter und Route](SPEC.md#141-adressen-und-routenbindung) wechseln, während ein früherer Graph sichtbar bleibt. Selbst nach einer Rückkehr zur ursprünglichen Adresse können alte Meldungen eintreffen.

**Entscheidung.** Der Desktop übernimmt [Einstellungsentwurf](../src/preferences.rs), Anbieter und Zugang gemeinsam nach erfolgreicher Auflösung durch den Katalog. Jeder Lauf bindet seine Quelle und behält für Fortsetzungen einen begrenzten Cache eindeutig aufgelöster Vorgänger. Das spart wiederholte Abrufe gemeinsamer Vorfahren. Aufträge und Meldungen tragen die Laufkennung und bei Online-Abrufen die Routenkennung. Jeder tatsächliche Routenwechsel erzeugt eine neue Kennung.

**Konsequenzen.** Unvollständige Einstellungen gelangen nicht in laufende Aufträge. Eine Folge A → B → A reaktiviert keine alten Online-Aufträge. Der Desktop muss die aktuelle Konfiguration und die Bindung des angezeigten Laufs getrennt verwalten. Für zwischengespeicherte Vorgänger gilt weiterhin [ADR-002](#adr-002--historische-output-identität-und-bip30).

## ADR-010 – SOCKS-Beobachtung und Tor-Prüfergebnis

**Status** Akzeptiert

**Kontext.** Eine erfolgreiche SOCKS-Verbindung belegt keinen Tor-Ausgang. Umgekehrt kann ein Fehler beim Lesen des Antwortkörpers eine zuvor erfolgreiche Verbindung verdecken.

**Entscheidung.** Der Transport erfasst die Verbindungsphase vor der allgemeinen Fehlerzuordnung für die [SOCKS-Anzeige](SPEC.md#143-socks-status). Der Desktop verwaltet die [Analysesperre](SPEC.md#144-manuelle-tor-prüfung) getrennt davon je kanonischem SOCKS-Endpunkt. So bleibt sie unabhängig von kurzlebigen Routenkennungen.

**Alternative.** Die [Fehlerklasse von reqwest](https://docs.rs/reqwest/0.13.5/reqwest/struct.Error.html) allein unterscheidet TCP-Verweigerung, abgelehntes SOCKS-Ziel und TLS-Fehler nicht zuverlässig.

**Konsequenzen.** Die Diagnose hängt von den Fehlerketten in reqwest und hyper-util ab. Die [Transporttests](../src/esplora/http_transport/route_tests.rs) sichern diese Abgrenzung bei Bibliothekswechseln ab. Mehrdeutige Fehler erlauben keine Aussage zur Erreichbarkeit des Proxys.

## ADR-011 – Zentrale Freigabe externer Zugriffe

**Status** Akzeptiert

**Kontext.** Ein Anbietername kann verschiedene API-Endpunkte bezeichnen. Explorer-Links können aus mehreren Ansichten und über unterschiedliche Eingabegesten geöffnet werden.

**Entscheidung.** Für den [Datenschutzhinweis](SPEC.md#15-datenschutz) ordnet der Desktop die Zustimmung der normalisierten API-Basis-URL und der Verbindungsart zu. Externe Links durchlaufen eine [zentrale Browser-Aktion](../src/desktop/browser.rs), die in jeder Verbindungsart eine Bestätigung verlangt und pro Freigabe genau ein Ziel übergibt.

**Konsequenzen.** Gleiche Anzeigenamen übertragen keine Zustimmung auf andere Ziele. Jede weitere Oberfläche mit externen Links muss die Aktivierung an die zentrale Aktion weitergeben. Die Netzwerkeinstellungen des Browsers bleiben ausserhalb der Kontrolle der App.

## ADR-012 – Exakte Pfadstatistik ohne Pfadlisten

**Status** Akzeptiert

**Kontext.** Bei gemeinsamen Vorfahren wächst die Zahl der [Abstammungspfade](SPEC.md#83-pfadanalysen) unter Umständen exponentiell. Später aufgelöste Inputs können kürzere Wege eröffnen.

**Entscheidung.** Die [Engine](../src/paths.rs) aggregiert Pfadanzahl und Extremdistanzen je Ausgang in Transaktionsreihenfolge. Sie verwendet beliebig grosse Ganzzahlen aus `num-bigint`. Eine Breitensuche ab allen Ausgängen aktualisiert die [Layer](SPEC.md#44-layer) nach jedem Schritt.

**Alternative.** Vollständige Pfadlisten würden mit der Zahl der Pfade wachsen, auch wenn viele Pfade dieselben Knoten teilen.

**Konsequenzen.** Die Berechnung bleibt auch oberhalb von 64 Bit exakt. Sie benötigt Speicher für die erreichenden Ausgänge und erneute Berechnungen nach Graphänderungen. Für die Hervorhebung gemeinsamer Vorfahren genügt ein Ausgang mit einem Kennzeichen für weitere Ausgänge.

## ADR-013 – Graphansicht auf einem gemeinsamen Layout

**Status** Akzeptiert

**Kontext.** [Filter, Suche und Minimap](SPEC.md#62-interaktionsmöglichkeiten) müssen auch nach Graphänderungen auf dieselben Outputs und Positionen verweisen.

**Entscheidung.** Der Desktop hält Kamera, Auswahl und Sichtbarkeit getrennt vom Analysestand. Stabile Knotenindizes identifizieren Suchtreffer und Auswahl. Die Minimap und ihre Klickauswertung verwenden das [vollständige Layout](../src/desktop/graph_layout.rs) als gemeinsames Koordinatensystem.

**Konsequenzen.** Filter erhalten die Position der übrigen Knoten und erfordern keine erneute Analyse. Ausgeblendete Bereiche belegen weiterhin Platz im Layout. Bei einem neuen Lauf muss die Ansicht ihre bisherigen Knotenreferenzen verwerfen.

## ADR-014 – Einheitliche Adressprüfung und Skriptableitung

**Status** Akzeptiert

**Kontext.** Die [Adressprüfung](SPEC.md#31-ausgangspunkt-der-analyse) und die [Output-Details](SPEC.md#7-informationen-zu-einzelnen-knoten) benötigen eine einheitliche Zuordnung zwischen Mainnet-Adressen und Skripten.

**Entscheidung.** Die Anwendung verwendet [rust-bitcoin](https://docs.rs/bitcoin/0.32.102/bitcoin/struct.Address.html) für Netzwerkprüfung, Skriptableitung und Adresstyp. Eingabefehler und fehlende Quellenabdeckung bleiben in getrennten Ergebnistypen erkennbar.

**Konsequenzen.** Eine gültige Adresse kann trotz unbekanntem Typ anhand ihres Skripts untersucht werden. Die Anzeige bleibt auf belegbare Eigenschaften beschränkt. Bei [P2SH](https://bips.dev/16/) verrät der Skripthash allein beispielsweise nicht, ob das Einlöseskript Nested SegWit verwendet.

## ADR-015 – Lokale Blockzeiten und UTC-Statistik

**Status** Akzeptiert

**Kontext.** Historische Blockzeiten brauchen den damals geltenden UTC-Versatz. Die [Jahresgruppen](SPEC.md#82-coinbase-herkunft) müssen über Zeitzonen hinweg vergleichbar bleiben.

**Entscheidung.** Der Desktop verwendet Jiff mit Systemdaten für die [lokale Zeitanzeige](SPEC.md#131-anzeige-der-systemzeitzone). Die Engine berechnet Alter und Jahresgruppen unabhängig von der Anzeigezone.

**Konsequenzen.** Die lokale Darstellung hängt von den verfügbaren Zeitzonendaten ab. Um den Jahreswechsel kann ein Output im Graphen ein anderes Kalenderjahr zeigen als in der Statistik.

## ADR-016 – Transaktionsmuster pro historischem Vorkommen

**Status** Akzeptiert

**Kontext.** Mehrere Outputs können zur selben Transaktion gehören. Der sichtbare Graph enthält oft nur einen Teil ihrer Outputs. Eine Klassifikation anhand dieser Auswahl könnte sich beim Laden weiterer Layer ändern.

**Entscheidung.** Die [Engine](../src/transaction_pattern.rs) ermittelt das [Muster](SPEC.md#72-klassifikation-von-transaktionsmustern) aus der vollständigen Outputliste und der Inputzahl. Adresshistorie und Vorgängerauflösung übernehmen das optionale Ergebnis für die Outputs desselben [historischen Vorkommens](#adr-002--historische-output-identität-und-bip30). Graph und Details verwenden dieselben Merkmale und trennen sie von möglichen Deutungen.

**Konsequenzen.** Die Klassifikation erfordert keine zusätzlichen Abfragen und bleibt unabhängig von der Ansicht. Fehlen der Quelle erforderliche Angaben, bleibt das Muster aus. Die Rückverfolgung kann weiterlaufen.
