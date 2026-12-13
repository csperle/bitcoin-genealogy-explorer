# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) und die [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien) enthalten die abgestimmten Präzisierungen aus der Anforderungsprüfung.

- `cargo run --locked` öffnet den [Prototyp der Graphansicht](SPEC.md#6-graphische-darstellung) mit einem festen Beispielgraphen. Layer lassen sich einzeln einblenden. Die Ansicht unterstützt Zoomen, Verschieben und die Auswahl von Outputs mit Transaktions-ID, Output-Index und Layer. Der Beispielgraph umfasst einen gemeinsamen Vorfahren und einen Coinbase-Endpunkt. [Technischer Aufbau](DECISIONS.md#graphprototyp)

## Implementierung und Prüfungen

- Alle [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) sind mit Rust 1.100.1 erfolgreich. Zwei fensterlose Tests prüfen das Einblenden der Layer, sichtbare Knoten und Kanten, unveränderte Positionen und Auswahl sowie Verschieben und Zoomen.
- Unter Xvfb mit Mesa Lavapipe wurden Layer-Schritte, Output-Auswahl, Zoomen, Verschieben und die Darstellung bei minimaler Fenstergrösse bedient und anhand von Screenshots geprüft.
## Nächste Schritte

1. [Graphmodell und layerweise Rückverfolgung](SPEC.md#4-fachliches-graphmodell) als fensterlos testbare Engine entwickeln und die Graphansicht an die Engine anbinden.
2. Die öffentliche Datenquelle auf die [Vollständigkeitsstufen der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie), konsistente [Stichtage und Reorganisationen](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) sowie historisch doppelte Transaktions-IDs prüfen.
