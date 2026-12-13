# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) und die [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien) enthalten die abgestimmten Präzisierungen aus der Anforderungsprüfung.

- Das Rust-Grundgerüst startet mit `cargo run --locked` ein leeres natives Fenster mit dem Titel «Bitcoin Genealogy Explorer». Die [Konfiguration des Grundgerüsts](DECISIONS.md#rust-grundgerüst) ist im Entscheidungsprotokoll festgehalten.

## Implementierung und Prüfungen

- Alle [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) sind mit Rust 1.100.1 erfolgreich. `egui_kittest` prüft den initialen UI-Aufbau ohne Fenster.
- Unter Xvfb mit Mesa Lavapipe startet das native Fenster, lässt sich vergrössern und regulär schliessen. Die Screenshots zeigen vor und nach der Grössenänderung eine leere Fläche.

## Nächste Schritte

1. Die [zentrale Graphansicht](SPEC.md#6-graphische-darstellung) mit Beispieldaten unter Xvfb prototypisieren. Bedienbarkeit, Layer-Anordnung und Layout-Stabilität beim Erweitern prüfen.
2. [Graphmodell und layerweise Rückverfolgung](SPEC.md#4-fachliches-graphmodell) als fensterlos testbare Engine entwickeln. Die öffentliche Datenquelle auf die [Vollständigkeitsstufen der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie), konsistente [Stichtage und Reorganisationen](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) sowie historisch doppelte Transaktions-IDs prüfen.