# Umsetzungsstand

Stand der Bestandsaufnahme am 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) ist als abgestimmt dokumentiert. Die [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien) liegen vor.
- [Stack, Architektur und Prüfablauf](../AGENTS.md#ziel-und-stack) sind vorgegeben. Das [Entscheidungsprotokoll](DECISIONS.md) ist leer.

## Implementierung und Prüfungen

- Im Workspace fehlen Rust-Quellcode, `Cargo.toml`, `Cargo.lock` und `rust-toolchain.toml`. Die in `AGENTS.md` verlinkten Manifest- und Toolchain-Dateien sind daher noch nicht vorhanden.
- Die vorgeschriebenen Cargo-Prüfungen für Formatierung, Kompilierung, Clippy, Tests und Build konnten ohne `Cargo.toml` nicht ausgeführt werden. GUI-Prüfungen setzen eine startbare Anwendung voraus.

## Nächste Schritte

1. Cargo-Projekt und Toolchain gemäss [Stackvorgaben](../AGENTS.md#ziel-und-stack) einrichten.
2. Die [zentrale Graphansicht](SPEC.md#6-graphische-darstellung) mit Beispieldaten unter Xvfb prototypisieren. Bedienbarkeit, Layer-Anordnung und Layout-Stabilität beim Erweitern prüfen.
3. [Graphmodell und layerweise Rückverfolgung](SPEC.md#4-fachliches-graphmodell) als fensterlos testbare Engine entwickeln. Die öffentliche Datenquelle auf vollständige Adresshistorie, konsistente [Stichtage und Reorganisationen](SPEC.md#10-blockchain-stichtag-und-reproduzierbarkeit) sowie historisch doppelte Transaktions-IDs prüfen.
