# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) enthält die abgestimmten Anforderungen und [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien).
- `cargo run --locked` startet die Desktop-App mit vorausgefüllter Beispieladresse. «Historie laden» zeigt zwei Start-Outputs am festen Stichtag. Pro Klick untersucht die [Engine](DECISIONS.md#lokale-rückverfolgung) einen Layer und ergänzt Vorgänger und Kanten. Auswahl, Verschieben und Zoomen sind verfügbar. Offene Inputs sind am Knoten erkennbar und lassen sich gezielt erneut untersuchen.
- Die [Desktop-Arbeitsfläche](DECISIONS.md#graphansicht) zeigt den nächsten Layer direkt an und bietet [schwebende Bedienelemente für den Graphenausschnitt](SPEC.md#62-interaktionsmöglichkeiten). Output-Details bleiben auf breiten Fenstern neben dem Graphen und sind in schmalen Fenstern auf Abruf verfügbar.
- Die [Offline-Adresseingabe](DECISIONS.md#analyseablauf-und-desktop-start) zeigt den Abdeckungsstatus getrennt von Eingabefehlern. Vorläufige Outputs sind sichtbar und auswählbar. Die Rückverfolgung setzt bestätigte Abdeckung voraus.
- Eine eingegebene Mainnet-Adresse lässt sich fensterlos validieren und ihre [Adresshistorie am festen Stichtag](DECISIONS.md#adresshistorie-und-esplora-transport) mit dem simulierten Esplora-Transport ermitteln und an die Engine übergeben.
- Die [Graphknoten](SPEC.md#61-visuelle-unterscheidung) zeigen ab lesbarer Zoomstufe Output-Index, verkürzte Adresse oder Skript, BTC-Betrag und Blockhöhe. Coinbase-Knoten zeigen zusätzlich das Blockdatum. Die [Output-Details](SPEC.md#7-informationen-zu-einzelnen-knoten) enthalten verfügbare Transaktions-, Skript- und Blockdaten, das Alter bei Analysestart, den Ausgabestatus am Stichtag und exakte Pfadstatistiken.

## Implementierung und Prüfungen

- Die [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) waren mit Rust 1.100.1 erfolgreich. Fensterlose [Engine-Tests](../tests/ancestry.rs) prüfen Layer-Schritte, gemeinsame Vorfahren, historische Output-Identität, Coinbase, offene Inputs und kürzere Pfade nach erneuter Auflösung und exakte Pfadanzahlen über 2⁶⁴. Der [Beispieltest](../src/example.rs) prüft Referenzen, eindeutige Ausgaben, Coinbase-Reife, Ausgabeskripte und Gebühren. [Analyse-Tests](../tests/analysis.rs) prüfen die Sperre bei vorläufiger Historie und die Rückverfolgung über eine injizierte Quelle.
- [Offline-Integrationstests](../tests/esplora_history.rs) prüfen die Adressvalidierung, Skriptableitung und getrennte Quellenfehler sowie die Übergabe von Layer 0, Seitennavigation, Unterbrechungen, Abdeckung, Reorganisationen und doppelte historische TXIDs mit dokumentationsgetreuen Esplora-Antworten.
- [Semantische GUI-Tests](../src/desktop/tests.rs) prüfen Eingabefehler ohne Quellenzugriff, vorläufige und leere Historien, Layer-Schritte und Wiederholungen, Auswahl, Verschieben, die Position und Bedienung der Symbolschaltflächen sowie den Detaildialog bei minimaler Fenstergrösse.
- In der gestarteten App unter Xvfb mit Mesa-Software-Rendering wurden Adresseingabe per Enter, der Erhalt der Analyse bei Eingabefehlern, Layer-Schritte bis zur Coinbase, Output-Auswahl, Kopieren der Transaktions-ID, Zoomen, Verschieben und Einpassen geprüft. Screenshots zeigen die neuen Knotenbeschriftungen sowie Ausgabestatus und Pfadstatistik im Detailbereich und im Dialog bei minimaler Fenstergrösse.

## Nächste Schritte

1. Bei Freigabe des Online-Zugriffs die [offenen Anbieterprüfungen](DECISIONS.md#adresshistorie-und-esplora-transport) anhand des öffentlichen Dienstes durchführen.
2. Vor dem Einsatz einer Netzwerkquelle den [Analyseablauf für Hintergrundabfragen](DECISIONS.md#analyseablauf-und-desktop-start) erweitern.
