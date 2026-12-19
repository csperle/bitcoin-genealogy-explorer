# Umsetzungsplan für den optionalen Tor-Modus

Die Umsetzung ist in [vier einzeln beauftragbare Pakete](#6-implementierungspakete) unterteilt.

## 1. Verhalten in der Anwendung

Unter «Einstellungen → Netzwerk» kann pro Sitzung ein Online-Modus übernommen werden. Beim Programmstart ist keiner aktiv. Die Offline-Beispieldaten bleiben unabhängig von der Auswahl ohne Abruf beim Datenanbieter verfügbar.

| Online-Modus | Datenanbieter | Verbindungsweg |
| --- | --- | --- |
| Externer Esplora-Anbieter über Tor | Blockstream oder eine eigene externe HTTP(S)-API | Ausschliesslich über den konfigurierten Tor-SOCKS-Endpunkt auf diesem Rechner oder im LAN |
| Esplora im LAN direkt | Eigene HTTP(S)-API an einer numerischen privaten LAN-IP, etwa `http://192.168.1.20:3000/api/` | Direkt und ausschliesslich an diese API |

Der gewählte Modus bindet sämtliche Abrufe eines Online-Laufs. Fehler erscheinen beim betroffenen Schritt. Der Benutzer kann über dieselbe Route erneut versuchen, und geladene Daten bleiben untersuchbar. Die App bietet keine Ausweichroute an. Vor dem ersten Online-Abruf gilt der bestehende Hinweis, dass der API-Anbieter abgefragte Adressen und Transaktions-IDs sehen kann. [Fehlerbehandlung](SPEC.md#12-fehlerbehandlung-und-vollständigkeit) · [Datenschutz](SPEC.md#15-datenschutz)

### 1.1 Tor-Dienst einrichten

Bei der Moduswahl steht der Hinweis «Starte einen Tor-Dienst oder verwende einen vorhandenen Tor-Dienst im Netzwerk. Die App startet ihn nicht selbst.» Die Felder «SOCKS-Adresse» und «SOCKS-Port» sind vom API-Ziel getrennt. «Tor einrichten» öffnet die passende Hilfe.

- **Lokaler Dienst.** Das Paket `tor` gemäss der Anleitung für die Linux-Distribution installieren, den Dienst starten und den SOCKS-Port prüfen. Die Vorgabe ist `127.0.0.1:9050`. Der Installationslink nutzt die [Browser-Aktion](#4-warnhinweis-für-externe-browser-links). [Tor Project zur Installation](https://support.torproject.org/little-t-tor/getting-started/installing/)
- **Tor Browser.** Den Browser geöffnet und mit Tor verbunden halten. Unter «Einstellungen → Verbindung → Tor-Protokoll anzeigen» den TCP-SOCKS-Endpunkt ablesen, falls vorhanden. Ein Unix-Socket genügt dieser Version nicht. [Tor-Protokoll](https://support.torproject.org/tor-browser/encountering-issues/troubleshooting/) · [Tor-Browser-Konfiguration](https://archives.seul.org/or/commits/Nov-2024/msg00125.html)
- **Dienst im LAN.** IP und Port beim Betreiber erfragen. Der SOCKS-Port muss für diesen Rechner über ein vertrauenswürdiges Netz oder VPN erreichbar sein. Die Strecke zum Proxy liegt ausserhalb des Tor-Netzes und SOCKS verschlüsselt sie nicht selbst. Zieladressen und bei HTTP auch Inhalte können dort sichtbar sein. Den Port nur für berechtigte Rechner freigeben. [Tor-Handbuch zu `SocksPort` und `SocksPolicy`](https://manpages.debian.org/unstable/tor/torrc.5.en.html)

Ist der SOCKS-Endpunkt nachweislich unerreichbar, nennt die Fehlermeldung Adresse und Port und bietet «Netzwerkeinstellungen öffnen» an. Der Hinweis verweist bei Loopback auf den laufenden Dienst und im LAN zusätzlich auf Erreichbarkeit und Zugriffsfreigabe.

## 2. Transport und Wechsel des Netzwerkmodus

### 2.1 Adressen und HTTP-Client

- **Tor.** Als SOCKS-Endpunkt numerische IPv4- oder IPv6-Adressen aus Loopback oder den unten genannten privaten Netzbereichen und Ports von 1 bis 65535 zulassen. Den reqwest-Client mit `socks` und explizitem `Proxy::all` über `socks5h` konfigurieren. API-Hostnamen nur an den SOCKS-Dienst übergeben. Offensichtlich interne API-Ziele wie private IPs, Loopback, `localhost` und Namen unter `.local` bereits beim Übernehmen ablehnen. Für eine private LAN-API auf den LAN-Modus verweisen. Tor weist interne Ziele standardmässig ab. [Tor-Handbuch zu `ClientRejectInternalAddresses`](https://manpages.debian.org/unstable/tor/torrc.5.en.html#ClientRejectInternalAddresses) · [Tor-SOCKS-Spezifikation](https://spec.torproject.org/socks-extensions.html)
- **LAN.** Als API-Ziel nur IPv4-Adressen gemäss RFC 1918 oder IPv6-ULA (`fc00::/7`) akzeptieren. Die IP direkt verwenden und automatische Proxies mit `ClientBuilder::no_proxy()` deaktivieren. [IANA IPv4](https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml) · [IANA IPv6](https://www.iana.org/assignments/iana-ipv6-special-registry/iana-ipv6-special-registry.xhtml)
- **Beide Modi.** Die bestehende [API-URL-Validierung](../src/esplora/http_transport.rs) ergänzen. IP-Literale vor der Prüfung normalisieren, einschliesslich IPv4-gemappter IPv6-Adressen. Beim SOCKS-Endpunkt denselben kanonischen `SocketAddr` für Validierung, Verbindung, Routenvergleich und [Analysesperre](#31-manuelle-tor-prüfung) verwenden. DNS-Auflösung durch die App, Umgebungsproxies, Ausnahmen über `NO_PROXY` und Weiterleitungen ausschliessen. HTTPS-Zertifikate weiterhin prüfen. [reqwest `ClientBuilder`](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html)

### 2.2 Verdrahtung und Lebensdauer

- Die exklusive Auswahl in [`AppSettings`](../src/preferences.rs) typisieren. Am [Desktop-Einstieg](../src/main.rs) pro übernommener Route einen HTTP-Client samt Pool und Tokio-Laufzeit verdrahten. Im Tor-Modus teilen Esplora und die manuelle Prüfung diese Instanz. API-Basis-URL und Drosselung bleiben beim Esplora-Transport. Worker-Aufträge und Rückmeldungen verwenden typisierte Werte. Quellenschnittstellen der Engine, Abbruch, Zeitlimits, Fortschritt und Esplora-Batch-Parallelität bleiben erhalten. [Bestehender Transport](DECISIONS.md#adresshistorie-und-esplora-transport)
- Analyse und Tor-Prüfung schliessen sich aus, solange ein Worker-Auftrag aussteht. Ein Wechsel von Modus, SOCKS- oder LAN-Endpunkt wartet auf die Fertigmeldung der Worker, auch nach einer Abbruchanforderung. Solange ein Analysestart zur Bestätigung ansteht, bleibt der Wechsel gesperrt.
- «Übernehmen» validiert ohne Netzwerkzugriff. Nur bei Erfolg werden Einstellungen, Client und Anbieter gemeinsam gesetzt. Jede neue Route erhält eine Kennung. Alte Online-Quellen werden verworfen und verspätete Ereignisse ignoriert. Start, erneuter Abruf und Fortsetzen prüfen die Routenkennung und die [Analysesperre](#31-manuelle-tor-prüfung) vor dem Worker-Auftrag. Nach einem Routenwechsel bleibt der bisherige Graph samt Auswahl sichtbar. Weitere Abrufe erfordern einen bestätigten neuen Lauf, auch bei A → B → A. Ein Wechsel des externen Anbieters am selben SOCKS-Endpunkt folgt der [Anbieterbindung pro Lauf](DECISIONS.md#anbieterbindung-pro-lauf). Eine bloss andere Schreibweise desselben Endpunkts ändert die Route nicht.

## 3. Statuszeile

Die feste Statuszeile am unteren Fensterrand zeigt ganz rechts eine runde SOCKS-LED mit Tooltip und zugänglichem Namen. Im Tor-Modus steht daneben die separate Meldung zur manuellen Prüfung und bei Bedarf der Sperrhinweis. Die Anzeige bleibt ohne Graph und bei 500 × 360 Pixeln lesbar und erzeugt keine Hintergrundanfragen.

| LED | Meldung | Beobachtung |
| --- | --- | --- |
| Grau | Tor ausgeschaltet | Kein Tor-Modus aktiv |
| Gelb | SOCKS-Verbindung noch nicht geprüft | Noch kein Verbindungsversuch für diese Route abgeschlossen |
| Gelb | SOCKS-Verbindung wird aufgebaut | Erster Versuch oder erneuter Aufbau nach Verbindungsfehler |
| Grün | SOCKS-Verbindung erfolgreich | HTTP-Antwort über SOCKS empfangen, auch bei HTTP-Fehler oder späterem Body-Timeout |
| Rot | Verbindungsaufbau über SOCKS fehlgeschlagen | Eindeutiger Aufbaufehler, Ursache kann auch TLS sein |
| Gelb | SOCKS-Zustand nicht bestimmbar | Fehler ohne eindeutig beobachtete Phase |

Pro paralleler Abrufgruppe zählt das Ergebnis jeder Anfrage nach ihrer möglichen Wiederholung. Am Gruppenende hat ein verbleibender eindeutiger Aufbaufehler Vorrang vor empfangenen Antworten. Bleiben alle Ergebnisse mehrdeutig, erscheint Gelb. Wird die Gruppe abgebrochen, bleibt der zuletzt veröffentlichte Zustand sichtbar. Einen unerreichbaren Proxy nur bei eindeutigem Befund melden. Die Fehlerklassen mit der im Lockfile gebundenen reqwest-Version prototypisieren. [reqwest-Fehlerklassifikation](https://docs.rs/reqwest/0.13.5/reqwest/struct.Error.html)

### 3.1 Manuelle Tor-Prüfung

«Tor-Verbindung prüfen» steht in den Netzwerkeinstellungen bei übernommenem Tor-Modus ohne unübernommene Netzwerkänderungen zur Verfügung. Ein Klick startet einen eigenen asynchronen HTTPS-GET-Auftrag an `check.torproject.org/api/ip` über den [gemeinsamen Tor-Client](#22-verdrahtung-und-lebensdauer), auch bei ausgewählten Offline-Beispieldaten. Die Anfrage enthält keine Analysedaten. [Tor Check API](https://lists.torproject.org/mailman3/hyperkitty/list/tor-dev%40lists.torproject.org/message/X7TS4C3C4X2EGVEJJJ3XKT4JSMTLWANY/)

| Prüfstatus | Meldung | Wirkung auf die Online-Analyse |
| --- | --- | --- |
| Noch nicht gestartet | «Tor-Prüfung noch nicht ausgeführt» | Keine Sperre durch Tor Check |
| Laufend | «Tor-Prüfung läuft» | Es gilt die [gegenseitige Startsperre](#22-verdrahtung-und-lebensdauer) |
| `IsTor: true` | «Tor-Prüfung erfolgreich» | Hebt eine Sperre für diesen SOCKS-Endpunkt auf |
| `IsTor: false` | «Tor-Ausgang nicht erkannt» | Sperrt Start, erneuten Abruf und Fortsetzen über diesen SOCKS-Endpunkt |
| Timeout, HTTP-Fehler oder ungültige Antwort | «Tor-Prüfung fehlgeschlagen» | Bestehender Sperrstatus gilt weiter |

Das Ergebnis beschreibt die einzelne Prüfanfrage. Die Prüfung ist freiwillig und ändert Modus und Anbieterwahl nicht. Prüfergebnis und Analysesperre gelten getrennt pro [kanonischem SOCKS-Endpunkt](#21-adressen-und-http-client) für die Sitzung. Bei einer Sperre zusätzlich «Online-Analyse für diesen SOCKS-Endpunkt gesperrt» anzeigen und Korrektur oder Wiederholungsprüfung anbieten. Das gilt auch nach einem Prüffehler, Anbieterwechsel oder Rückkehr zum selben Endpunkt. Ein bisher ungeprüfter Endpunkt ist ungesperrt. Im LAN-Modus verschwinden Prüfmeldung und Sperrhinweis.

## 4. Warnhinweis für externe Browser-Links

Die [Explorer-Linkauswahl](../src/desktop/block_explorer.rs) bestimmt weiterhin das Ziel. [Output-Details](../src/desktop/output_details.rs) und Einrichtungshilfe melden Linkaktivierungen an dieselbe zentrale Browser-Aktion.

- Ohne aktiven Tor-Modus öffnet die erste Aktivierung das Ziel im Standardbrowser.
- Im Tor-Modus öffnet jede erste Aktivierung den modalen Dialog «Externen Link öffnen», unabhängig davon, wann der Graph geladen wurde. Er zeigt den konkreten Link und erklärt, dass die Netzwerkeinstellungen des Browsers gelten und die Website die IP-Adresse des Browsers erfahren kann. Bei Explorer-Links nennt er zusätzlich die aufgerufenen Transaktions- oder Blockdaten.
- Erst die Aktivierung des Links im Dialog übergibt die URL einmal an den Browser. «Abbrechen» und Escape schliessen den Dialog ohne Übergabe. Die App ruft das Ziel zur Vorbereitung nicht ab. [Tor Project zu Browsereinstellungen](https://support.torproject.org/about-tor/using-and-sharing/torifying/) · [Bestehende Explorer-Links](DECISIONS.md#externe-explorer-links)

## 5. Prüfungen und Abnahme

| Bereich | Prüffälle |
| --- | --- |
| [Modi und Einrichtung](#1-verhalten-in-der-anwendung) | Start ohne Online-Modus. Offline-Beispiele ohne Abruf. Einrichtungshilfe für Dienst, Tor Browser und LAN. Fehler nennt SOCKS-Endpunkt und bietet Einstellungen an. |
| [Adressprüfung und Routing](#21-adressen-und-http-client) | Provider- und Modusmatrix, private Ziele im Tor-Modus und öffentliche oder namensbasierte Ziele im LAN-Modus. Alternative IPv6-Schreibweisen und IPv4-Mapping. Tatsächliche IPv4- und IPv6-SOCKS-Verbindungen, auch zu einem LAN-Listener. HTTP und HTTPS mit Zielhostname im SOCKS-Request. Sämtliche Esplora-Abrufe inklusive Wiederholungen sowie lokale DNS-Aktivität beobachten. Bei Endpunktausfall, gesetztem Umgebungsproxy, `NO_PROXY` und Redirect keine Verbindung ausserhalb der gewählten Route. |
| [Routenwechsel](#22-verdrahtung-und-lebensdauer) | Verzögerte Worker-Fertigmeldung nach Abbruch, beidseitige Startsperre, verspätete Ergebnisse, A → B → A und reiner Anbieterwechsel. Kein Neustart allein durch äquivalente Endpunkt-Schreibweise. |
| [SOCKS-LED](#3-statuszeile) | HTTP-Fehler, Body-Timeout nach Antwortheadern, wiederverwendete Verbindung, Aufbau- und TLS-Fehler, mehrdeutiger Timeout, gemischte Batch-Ergebnisse in verschiedener Reihenfolge, erfolgreicher Retry und Abbruch. |
| [Tor-Prüfung](#31-manuelle-tor-prüfung) | Injizierter HTTPS-Testdienst über SOCKS. Methode, Pfad und fehlende Analysedaten prüfen. Alle Antworten der Statustabelle, einschliesslich Fehler nach negativem Befund und erfolgreicher Wiederholungsprüfung. Sperre bei Start, Retry und Fortsetzen sowie nach Rückkehr zum selben Endpunkt prüfen. |
| [Browser-Aktion](#4-warnhinweis-für-externe-browser-links) | Seitenleiste, Detaildialog und Einrichtungshilfe mit Maus, Tastatur und weiteren angebotenen Eingabegesten. URL-Übergaben beim ersten Klick, beim Dialog-Link und bei Abbruch erfassen. |

Unter Linux je einen echten lokalen und einen im Testnetz erreichbaren Tor-Dienst verwenden. Den App-Prozess auf den jeweiligen SOCKS-Endpunkt als ausgehendes Ziel beschränken, Tor Check auslösen, einen Esplora-Lauf bis zum ersten Layer-Schritt durchführen und den Fehler nach Abschalten des Dienstes prüfen.

Den gleichen Esplora-Ablauf im direkten LAN-Modus mit einem privaten Test-Endpunkt prüfen. Den ausgehenden Zugriff auf diesen Endpunkt beschränken und den Serverausfall ohne Fallback testen.

Semantische GUI-Tests ergänzen. Die gestartete App unter Xvfb in Standardgrösse und bei 500 × 360 Pixeln bedienen und Screenshots sowie Browser-Übergaben prüfen. Cargo-Prüfungen und Architekturreview nach dem [Arbeitsablauf](../AGENTS.md#arbeitsablauf) ausführen. Bei der Umsetzung [SPEC.md](SPEC.md#14-datenanbieter), [DECISIONS.md](DECISIONS.md#adresshistorie-und-esplora-transport) und [STATUS.md](STATUS.md#implementierung-und-prüfungen) an ihrer jeweils zuständigen Stelle aktualisieren.

## 6. Implementierungspakete

Die Pakete der Reihe nach einzeln beauftragen. Die Abschnitte 1 bis 5 bleiben die fachliche Referenz. Für einen Auftrag kann der folgende Satz verwendet und die Paketnummer eingesetzt werden.

> Implementiere ausschliesslich Paket N aus `docs/TOR-PLAN.md`. Verwende die dort verlinkten Anforderungen und Prüffälle, führe die Prüfungen gemäss `AGENTS.md` aus und dokumentiere das Ergebnis. Übergib offene Punkte für das Folgepaket in `docs/STATUS.md`.

Pro Auftrag die Voraussetzungen im Arbeitsbaum prüfen und das benannte Paket abschliessen. Die Freigabe des Features erfolgt mit Paket 4 nach der Gesamtabnahme.

### Paket 1 – Transport und Machbarkeit

- **Voraussetzung.** Bestehender Esplora-Transport.
- **Auftrag.** Die [Adressprüfung und beide Transportpfade](#21-adressen-und-http-client) im HTTP-Transport umsetzen. Die Einbindung in Desktop und Worker gehört zu Paket 2. Mit der gebundenen reqwest-Version prototypisieren, welche Beobachtungen die [SOCKS-LED](#3-statuszeile) zuverlässig unterscheiden kann. Den Befund in [DECISIONS.md](DECISIONS.md#adresshistorie-und-esplora-transport) festhalten.
- **Abnahme.** Die Prüffälle «Adressprüfung und Routing» aus [Abschnitt 5](#5-prüfungen-und-abnahme) am Transport ausführen. Beide Routen funktionieren mit den passenden Zielen. DNS, Weiterleitungen, Umgebungsproxies und Endpunktausfälle eröffnen keinen alternativen Verbindungsweg.

### Paket 2 – Einstellungen und Analyseläufe

- **Voraussetzung.** Beide Transportpfade aus Paket 1 sind geprüft.
- **Auftrag.** Die [Online-Modi und Einrichtungshilfe](#1-verhalten-in-der-anwendung) in den Einstellungen anbieten und die [Verdrahtung und Lebensdauer](#22-verdrahtung-und-lebensdauer) für Historien- und Layer-Aufträge umsetzen. Den gemeinsamen Netzwerkzugang für die spätere Tor-Prüfung bereitstellen. Das Öffnen des Installationslinks gehört zu Paket 4.
- **Abnahme.** «Modi und Einrichtung» und «Routenwechsel» aus [Abschnitt 5](#5-prüfungen-und-abnahme) an den Analyseabläufen prüfen. Nach einem übernommenen Routenwechsel kann auch bei Abbruch, Wiederholung oder A → B → A kein alter Client erneut Anfragen senden. Die beidseitige Startsperre mit der Tor-Prüfung wird in Paket 3 geprüft.

### Paket 3 – Statuszeile und Tor-Prüfung

- **Voraussetzung.** Die Modi und Worker aus Paket 2 verwenden den gemeinsamen Netzwerkzugang der jeweiligen Route.
- **Auftrag.** Die [SOCKS-LED](#3-statuszeile), [manuelle Tor-Prüfung und Analysesperre](#31-manuelle-tor-prüfung) ergänzen. Den Prüfauftrag in die Startsperre und die Routenwechselregeln aus [Abschnitt 2.2](#22-verdrahtung-und-lebensdauer) einbinden.
- **Abnahme.** «SOCKS-LED» und «Tor-Prüfung» aus [Abschnitt 5](#5-prüfungen-und-abnahme) einschliesslich beidseitiger Startsperre prüfen. Ein negativer Befund bleibt auch nach Timeout sichtbar und wirksam. Ein erfolgreicher erneuter Test gibt die Route wieder frei.

### Paket 4 – Browser-Links und Gesamtabnahme

- **Voraussetzung.** Die Analyseabläufe und die manuelle Tor-Prüfung aus Paket 2 und 3 sind geprüft.
- **Auftrag.** Die [zentrale Browser-Aktion mit Warnhinweis](#4-warnhinweis-für-externe-browser-links) für Explorer- und Einrichtungslinks umsetzen. Die gesamte Moduswahl, Fehlerbehandlung und Browser-Übergabe aus der gestarteten App prüfen.
- **Abnahme.** «Browser-Aktion» und die Xvfb- und Ende-zu-Ende-Prüfungen aus [Abschnitt 5](#5-prüfungen-und-abnahme) durchführen. Beide Online-Modi bestehen die Gesamtabnahme, einschliesslich Tor-Dienst auf demselben Rechner und im Testnetz, direktem LAN-Esplora und den jeweiligen Ausfällen.
