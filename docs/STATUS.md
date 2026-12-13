# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) enthält die abgestimmten Anforderungen und [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien).
- `cargo run --locked` startet die [Graphansicht](DECISIONS.md#graphansicht) mit zwei Start-Outputs aus einem lokalen Beispieldatensatz. Pro Klick untersucht die [Engine](DECISIONS.md#lokale-rückverfolgung) einen Layer und ergänzt Vorgänger und Kanten. Auswahl, Verschieben und Zoomen sind verfügbar. Offene Inputs sind am Knoten erkennbar und lassen sich gezielt erneut untersuchen.
- Adresssuche, öffentliche Datenquelle, Speicherung und Statistiken stehen aus.

## Implementierung und Prüfungen

- Die [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) waren mit Rust 1.100.1 erfolgreich. Fensterlose [Engine-Tests](../tests/ancestry.rs) prüfen Layer-Schritte, gemeinsame Vorfahren, historische Output-Identität, Coinbase, offene Inputs und kürzere Pfade nach erneuter Auflösung. Semantische [GUI-Tests](../src/graph_view.rs) decken Layer-Schritte, Wiederholungen, Auswahl, Verschieben und Zoomen ab.
- Abgleich in der gestarteten App unter Xvfb mit Mesa Lavapipe. Geprüft wurden Layer-Schritte, Output-Auswahl, Zoomen, Verschieben und die Darstellung bei minimaler Fenstergrösse.

## Nächste Schritte

1. Die öffentliche Datenquelle auf die [Vollständigkeitsstufen der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie), konsistente [Stichtage und Reorganisationen](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) sowie historisch doppelte Transaktions-IDs prüfen.
