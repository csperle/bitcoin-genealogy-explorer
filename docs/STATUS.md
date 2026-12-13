# Umsetzungsstand

Stand vom 13. Dezember 2026.

## Vorhanden

- Die [fachliche Spezifikation](SPEC.md) enthält die abgestimmten Anforderungen und [Abnahmekriterien](SPEC.md#17-fachliche-abnahmekriterien).
- `cargo run --locked` startet die Desktop-App mit vorausgefüllter Beispieladresse. «Historie laden» zeigt zwei Start-Outputs am festen Stichtag. Pro Klick untersucht die [Engine](DECISIONS.md#lokale-rückverfolgung) einen Layer und ergänzt Vorgänger und Kanten. Auswahl, Verschieben und Zoomen sind verfügbar. Offene Inputs sind am Knoten erkennbar und lassen sich gezielt erneut untersuchen.
- Die [Desktop-Arbeitsfläche](DECISIONS.md#graphansicht) zeigt den nächsten Layer direkt an und bietet [schwebende Bedienelemente für den Graphenausschnitt](SPEC.md#62-interaktionsmöglichkeiten). Output-Details bleiben auf breiten Fenstern neben dem Graphen und sind in schmalen Fenstern auf Abruf verfügbar.
- Die [Offline-Adresseingabe](DECISIONS.md#analyseablauf-und-desktop-start) zeigt den Abdeckungsstatus getrennt von Eingabefehlern. Vorläufige Outputs sind sichtbar und auswählbar. Die Rückverfolgung setzt bestätigte Abdeckung voraus.
- «Historie laden» läuft im [Hintergrund](DECISIONS.md#analyseablauf-und-desktop-start). Der bisherige Graph bleibt während des Abrufs bedienbar. Der Esplora-Adapter meldet geprüfte Seiten und gefundene Ausgangs-Outputs. Nach dem Abbruch bleiben geprüfte Teilergebnisse als vorläufiger Layer 0 sichtbar und auswählbar.
- «Layer untersuchen» läuft ebenfalls im [Hintergrund](DECISIONS.md#analyseablauf-und-desktop-start). Nach einem Abbruch bleibt der Fortschritt bis einschliesslich des laufenden Outputs erhalten. Offene Aufgaben lassen sich erneut untersuchen.
- Eine eingegebene Mainnet-Adresse lässt sich fensterlos validieren und ihre [Adresshistorie am festen Stichtag](DECISIONS.md#adresshistorie-und-esplora-transport) mit dem simulierten Esplora-Transport ermitteln und an die Engine übergeben.
- Die [Graphknoten](SPEC.md#61-visuelle-unterscheidung) verwenden verkürzte Adressen oder Skripte als Hauptbeschriftung. Die zuschaltbare Transaktionsgruppierung rahmt benachbarte Outputs eines historischen Vorkommens ein. Die [Output-Details](SPEC.md#7-informationen-zu-einzelnen-knoten) sind aufklappbar und weisen die [drei Input- und Kantenzahlen](SPEC.md#42-kanten) getrennt aus.

## Implementierung und Prüfungen

- Die [vorgeschriebenen Cargo-Prüfungen](../AGENTS.md#arbeitsablauf) waren mit Rust 1.100.1 erfolgreich. Fensterlose [Engine-Tests](../tests/ancestry.rs) prüfen Layer-Schritte, gemeinsame Vorfahren, historische Output-Identität, Coinbase, offene Inputs und kürzere Pfade nach erneuter Auflösung und exakte Pfadanzahlen über 2⁶⁴. Die [Beispieltests](../src/example.rs) prüfen Referenzen, eindeutige Ausgaben, Coinbase-Reife, Ausgabeskripte, Gebühren und die Pfadstatistiken des [Referenzgraphs](SPEC.md#17-fachliche-abnahmekriterien). [Analyse-Tests](../tests/analysis.rs) prüfen die Sperre bei vorläufiger Historie und die Rückverfolgung über eine injizierte Quelle.
- [Offline-Integrationstests](../tests/esplora_history.rs) prüfen die Adressvalidierung, Skriptableitung und getrennte Quellenfehler sowie die Übergabe von Layer 0, Seitennavigation, Unterbrechungen, Abdeckung, Reorganisationen und doppelte historische TXIDs mit dokumentationsgetreuen Esplora-Antworten.
- [Semantische GUI-Tests](../src/desktop/tests.rs) prüfen Eingabefehler ohne Quellenzugriff, vorläufige und leere Historien, Layer-Schritte und Wiederholungen, Auswahl, Verschieben, die Symbolschaltflächen, die Transaktionsgruppierung, die Detailbereiche und den Detaildialog bei minimaler Fenstergrösse.
- Ein [GUI-Test mit blockierbarer Historienquelle](../src/desktop/tests.rs) prüft Stichtag und Altersbezugspunkt, Auswahl und Zoom während des Abrufs, das Verwerfen der verspäteten Antwort nach Abbruch und einen erfolgreichen erneuten Abruf.
- Ein [Offline-Integrationstest](../tests/esplora_history.rs) prüft Seitenfortschritt, Abbruch während einer laufenden Transportanfrage und Ergebnisgleichheit nach erneutem Abruf am selben Stichtag. Ein [semantischer GUI-Test](../src/desktop/tests.rs) prüft die Fortschrittsanzeige, die Auswahl der vorläufigen Outputs, die gesperrte Rückverfolgung und die Freigabe nach erneutem Abruf.
- Ein [Engine-Test](../tests/ancestry.rs) vergleicht den nach einem Layer-Abbruch fortgesetzten Graphen mit einem ununterbrochenen Lauf. Ein [GUI-Test mit blockierbarer Input-Quelle](../src/desktop/tests.rs) prüft Auswahl und Zoom während des Layer-Schritts, die Abbruchanzeige, das Teilergebnis und die Fortsetzung.
- Unter Xvfb mit Mesa-Software-Rendering wurden das Laden von Layer 0, ein Layer-Schritt und eine ungültige Adresse in der gestarteten App geprüft. Mit einer verzögerten Testquelle wurden Auswahl und Zoom während des Abrufs, der Abbruch und der erneute Abruf geprüft.
- In der gestarteten App unter Xvfb zeigte eine verzögerte Testquelle den Seitenfortschritt auch im schmalen Fenster. Nach dem Abbruch liess sich der vorläufige Output auswählen. Nach erneutem Abruf zeigte die App beide Outputs und gab die Layer-Untersuchung frei.
- In der gestarteten App unter Xvfb mit Mesa-Software-Rendering wurden beide Layer-Schritte bis zur Coinbase geprüft. Mit einer verzögerten Input-Quelle wurden Auswahl und Zoom während der Layer-Untersuchung, der Abbruch, die erhaltenen Kanten und die Fortsetzung geprüft.
- In der gestarteten App unter Xvfb mit Mesa-Software-Rendering wurden die Layer-Schritte bis zur Coinbase, die Output-Auswahl, die Transaktionsgruppierung und die aufklappbaren Output-Details geprüft. Die Seitenleiste zeigt Betrag und Ausgabestatus des Coinbase-Outputs im Standardfenster einzeilig. Der Wechsel von der Seitenleiste zum Detaildialog wurde beim Verkleinern des Fensters geprüft.

## Nächste Schritte

1. Bei Freigabe des Online-Zugriffs die [offenen Anbieterprüfungen](DECISIONS.md#adresshistorie-und-esplora-transport) anhand des öffentlichen Dienstes durchführen.
2. Den [HTTP-Transport für die Adresshistorie](DECISIONS.md#adresshistorie-und-esplora-transport) mit Abbruch laufender Anfragen implementieren. Für die [Online-Input-Auflösung](DECISIONS.md#analyseablauf-und-desktop-start) bleiben Abbruch, Abruffortschritt und Stichtagsprüfung offen.
