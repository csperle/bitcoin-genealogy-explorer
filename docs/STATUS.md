# Umsetzungsstand

Stand vom 19. Dezember 2026.

## Vorhanden

- `cargo run --locked` startet mit direktem Blockstream-Zugang und leerem Adressfeld. [Offline-Beispiele, eigene Esplora-API und Tor](SPEC.md#14-datenanbieter) sind in den Einstellungen verfügbar. Alle vier [Tor-Pakete](archive/2026-12-19.md#tor-paket-1) sind umgesetzt.
- Die [Analyse](DECISIONS.md#analyseablauf-und-desktop-start) lädt die Mainnet-Adresshistorie zum festen Stichtag und verfolgt Vorgänger layerweise. Sie unterstützt Fortschritt, Abbruch, Wiederholung und Neustart. Anbieter und Stichtag bleiben pro Lauf gebunden.
- Die [Graphansicht](DECISIONS.md#graphansicht) bietet Auswahl, Zoom, Minimap, Suche, Layer-Filter, Gruppierung und Hervorhebung gemeinsamer Vorfahren. Output-Details und [Statistik](DECISIONS.md#analyse-statistik) ergänzen den Graphen.
- Die [Datenschutzhinweise](SPEC.md#15-datenschutz) betreffen Online-Abrufe und externe Browser-Links. Die Statuszeile zeigt den SOCKS-Zustand und bietet im Tor-Modus eine manuelle Prüfung.

## Grenzen und nächste Schritte

- Analysen gelten für die [laufende Sitzung](SPEC.md#9-einzelne-analyseläufe). Die [Historienabdeckung](DECISIONS.md#grenze-der-esplora-historie) hängt vom Anbieter ab.
- Offen bleibt das Verhalten doppelter TXIDs an einer natürlichen Seitengrenze bei Blockstream. Siehe [BIP30-Beobachtungen](DECISIONS.md#esplora-input-auflösung).
- Kein weiteres Arbeitspaket festgelegt. Keine bekannten blockierenden Entwicklungsprobleme.

## Implementierung und Prüfungen

- Der [test_runner](../AGENTS.md#testdurchführung) übernimmt vollständige Cargo-Prüfungen und [GUI-Läufe](../AGENTS.md#gui-tests). Die [Desktop-Tests](../src/desktop/tests) sind nach Themen aufgeteilt, die [Testhilfen](../src/desktop/tests.rs) bleiben gemeinsam.
- Frühere [Prüfnachweise](archive/2026-12-19.md#implementierung-und-prüfungen), [Blockstream-Testlauf](archive/2026-12-19.md#blockstream-testlauf) und [Tor-Gesamtabnahme](archive/2026-12-19.md#tor-paket-4) liegen im Archiv.
