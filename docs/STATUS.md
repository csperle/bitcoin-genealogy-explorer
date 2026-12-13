# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) enthält die abgestimmten Anforderungen und [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien).
- `cargo run --locked` startet die Desktop-App mit vorausgefüllter Beispieladresse. «Historie laden» zeigt zwei Start-Outputs am festen Stichtag. Pro Klick untersucht die [Engine](DECISIONS.md#lokale-rückverfolgung) einen Layer und ergänzt Vorgänger und Kanten. Auswahl, Verschieben und Zoomen sind verfügbar. Offene Inputs sind am Knoten erkennbar und lassen sich gezielt erneut untersuchen.
- Die [Offline-Adresseingabe](DECISIONS.md#offline-adresseingabe) zeigt den Abdeckungsstatus getrennt von Eingabefehlern. Vorläufige Outputs sind sichtbar und auswählbar. Die Rückverfolgung setzt bestätigte Abdeckung voraus.
- Eine eingegebene Mainnet-Adresse lässt sich fensterlos validieren und ihre [Adresshistorie am festen Stichtag](DECISIONS.md#adresshistorie-und-esplora-transport) mit dem simulierten Esplora-Transport ermitteln und an die Engine übergeben.
- Der REST-Transport, die Speicherung und die Statistiken stehen aus.

## Implementierung und Prüfungen

- Die [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) waren mit Rust 1.100.1 erfolgreich. Fensterlose [Engine-Tests](../tests/ancestry.rs) prüfen Layer-Schritte, gemeinsame Vorfahren, historische Output-Identität, Coinbase, offene Inputs und kürzere Pfade nach erneuter Auflösung. Semantische [GUI-Tests](../src/graph_view.rs) decken Layer-Schritte, Wiederholungen, Auswahl, Verschieben und Zoomen ab.
- Abgleich in der gestarteten App unter Xvfb mit Mesa Lavapipe. Geprüft wurden Layer-Schritte, Output-Auswahl, Zoomen, Verschieben und die Darstellung bei minimaler Fenstergrösse.
- [Offline-Integrationstests](../tests/esplora_history.rs) prüfen die Adressvalidierung, Skriptableitung und getrennte Quellenfehler sowie die Übergabe von Layer 0, Seitennavigation, Unterbrechungen, Abdeckung, Reorganisationen und doppelte historische TXIDs mit dokumentationsgetreuen Esplora-Antworten.
- [Semantische GUI-Tests](../src/main.rs) prüfen Eingabefehler ohne Quellenzugriff, den vorläufigen Layer 0, die Freigabe der Rückverfolgung und die Unterscheidung zwischen bestätigter und ungeklärter leerer Historie.
- In der gestarteten App unter Xvfb mit Mesa-Software-Rendering wurden Adresseingabe per Enter, Eingabe- und Quellenmeldungen, der erste Layer-Schritt und die Auswahl eines Ausgangs-Outputs bei minimaler Fenstergrösse geprüft.

## Nächste Schritte

1. Bei Freigabe des Online-Zugriffs die [offenen Anbieterprüfungen](DECISIONS.md#adresshistorie-und-esplora-transport) anhand des öffentlichen Dienstes durchführen.
