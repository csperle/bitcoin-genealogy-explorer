# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) und die [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien) enthalten die abgestimmten Präzisierungen aus der Anforderungsprüfung. Offene Konkretisierungen sind unten erfasst.
- Das Rust-Grundgerüst startet mit `cargo run --locked` ein leeres natives Fenster mit dem Titel «Bitcoin Genealogy Explorer». Die [Konfiguration des Grundgerüsts](DECISIONS.md#rust-grundgerüst) ist im Entscheidungsprotokoll festgehalten.

## Implementierung und Prüfungen

- Alle [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) sind mit Rust 1.100.1 erfolgreich. `egui_kittest` prüft den initialen UI-Aufbau ohne Fenster.
- Unter Xvfb mit Mesa Lavapipe startet das native Fenster, lässt sich vergrössern und regulär schliessen. Die Screenshots zeigen vor und nach der Grössenänderung eine leere Fläche.

## Nächste Schritte

1. Die [zentrale Graphansicht](SPEC.md#6-graphische-darstellung) mit Beispieldaten unter Xvfb prototypisieren. Bedienbarkeit, Layer-Anordnung und Layout-Stabilität beim Erweitern prüfen.
2. [Graphmodell und layerweise Rückverfolgung](SPEC.md#4-fachliches-graphmodell) als fensterlos testbare Engine entwickeln. Die öffentliche Datenquelle auf die [Vollständigkeitsstufen der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie), konsistente [Stichtage und Reorganisationen](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) sowie historisch doppelte Transaktions-IDs prüfen.

## Offene fachliche Konkretisierungen

- Nachweis gemäss Datenquelle. Festlegen, welche Belege für die Abdeckung zum Stichtag genügen und wie die Anwendung bei wechselnden, wiederholten oder ungültig gewordenen Seitenpositionen vorgeht. [Vollständigkeit der Adresshistorie](SPEC.md#121-vollständigkeit-der-adresshistorie)
- Fortsetzen nach Teilfehlern. Festlegen, welchen Layer die Anwendung nach einer nachträglichen Umstufung als nächsten anbietet, wenn mehrere Layer offene Aufgaben enthalten. [Analyseablauf](SPEC.md#5-ablauf-einer-analyse)
- Zeitbezug bei Aktualisierung. Festlegen, ob das Alter im neuen Analysestand auf den ursprünglichen Analysestart oder auf den Beginn der Aktualisierung bezogen wird. [Coinbase-Herkunft](SPEC.md#82-coinbase-herkunft) · [Aktualisierung](SPEC.md#101-aktualisierung)
- Kettenstatus offline. Festlegen, wie die App eine zuletzt bestätigte Stichtagszugehörigkeit kennzeichnet, solange sie den Kettenstatus offline nicht erneut prüfen kann. [Reorganisationen](SPEC.md#102-reorganisationen) · [Offline-Nutzung](SPEC.md#15-datenschutz)
- Externer Explorer. Festlegen, wie die App mit einem ausgewählten historischen Vorkommen umgeht, wenn der Explorer nur TXID-basierte Links unterstützt. [Graphansicht](SPEC.md#62-interaktionsmöglichkeiten) · [Knotenidentität](SPEC.md#41-knoten)
- Leistungsabnahme. Referenzhardware, Graphdichte und messbare Grenzwerte für Navigation, Filterung und Unterbrechen festlegen. [Performance](SPEC.md#13-performance-und-benutzerfreundlichkeit)
