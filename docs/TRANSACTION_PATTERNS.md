# Implementierungsplan – Transaktionsmuster

## 1. Ziel

Der Bitcoin Genealogy Explorer soll auffällige Transaktionsmuster im Graphen, in der Kurzinfo und in den Knotendetails sichtbar machen. Gewöhnliche Zahlungen und Einzeltransfers ohne zusätzliche Datenausgabe bleiben in allen drei Ansichten unverändert.

Jeder Knoten steht weiterhin für einen historischen Output. Die Einordnung beschreibt die **erzeugende Transaktion**. Alle Outputs desselben historischen Transaktionsvorkommens erhalten dieselbe Einordnung, auch wenn nur ein Teil davon im Graphen sichtbar ist.

Die Oberfläche zeigt weder Wahrscheinlichkeiten noch Vertrauensstufen wie «Bestätigt», «Typisches Muster» oder «Mehrdeutig». Sie nennt das beobachtete Muster und führt mögliche wirtschaftliche Erklärungen getrennt auf. Sie ordnet keinem einzelnen Output eine Wechselgeldrolle oder einen Besitzer zu.

## 2. Fachliche Grundlagen

| Muster | Mögliche Erklärungen |
|---|---|
| Standardzahlung | Zahlung mit Wechselgeld |
| Einzeltransfer | Vollständige Überweisung, exakte Zahlung oder Wallet-Transfer |
| Mehrfachzahlung | Zahlung an mehrere Empfänger |
| Kleine Konsolidierung oder Konsolidierung | Zusammenführung kleiner Guthaben oder eingegangener Zahlungen |
| Zahlung mit vielen Inputs | Finanzierung einer Zahlung aus vielen kleinen Guthaben |
| Sammelzahlung | Börsenauszahlung, Mining-Pool-Auszahlung oder andere gebündelte Zahlungen |
| Aufteilung | Vorbereitung kleinerer Guthaben oder gleichartige Zahlungen |
| Betragsgleiche Outputs | CoinJoin, gleichartige Sammelzahlung oder Aufteilung von Guthaben |
| Komplexe Transaktion | Kombination aus Konsolidierung und Sammelzahlung oder gemeinschaftliche Transaktion |
| Datenausgabe | Verankerung von Daten oder Protokollinformationen |
| Coinbase | Blockbelohnung einschliesslich Gebühren |

Viele Outputs allein belegen keine Börsenauszahlung. [Coinbase](https://www.coinbase.com/en-gb/blog/coinbase-rolls-out-bitcoin-transaction-batching) beschreibt das Bündeln von Auszahlungen, [Bitcoin Optech](https://bitcoinops.org/en/payment-batching/) auch die Verwendung durch Mining-Pools. Eine Wallet kann ausserdem [eigene Guthaben aufteilen](https://developers.bitgo.com/docs/wallets-unspents-fan-out) oder [kleine Guthaben konsolidieren](https://bitcoinops.org/en/newsletters/2018/07/31/).

Gleiche Beträge können auf CoinJoin hinweisen. Verfahren wie [WabiSabi](https://cryptoeconomicsystems.pubpub.org/pub/ficsor-wabisabi-coordinated/release/3) unterstützen auch variable Beträge. Das Fehlen identischer Beträge schliesst CoinJoin daher nicht aus. [OP_RETURN-Ausgaben](https://developer.bitcoin.org/devguide/transactions.html) werden separat erfasst.

## 3. Klassifikationsalgorithmus

Die Engine wertet die vollständige Transaktion mit deterministischen Regeln aus. Alle Schwellenwerte sind anfängliche Heuristiken und werden zentral definiert.

### 3.1 Merkmale ermitteln

1. Coinbase-Eigenschaft und tatsächliche Anzahl aller Inputs und Outputs erfassen. Die Input-Anzahl umfasst auch noch nicht aufgelöste Referenzen.
2. OP_RETURN-Outputs zählen. Für die folgenden Strukturregeln zählen nur positive Nicht-OP_RETURN-Outputs als **relevante Outputs**. Die ursprünglichen Gesamtzahlen bleiben erhalten.
3. Unter den relevanten Outputs unterschiedliche Ausgabeskripte und Beträge zählen. Beträge exakt in Satoshis vergleichen.
4. Für jeden Betrag die Anzahl der Outputs und der unterschiedlichen Ausgabeskripte bestimmen. Die Grösse der häufigsten Betragsgruppe und ihren Anteil an allen relevanten Outputs ermitteln.

### 3.2 Sonderfälle behandeln

- Coinbase behält die vorhandene Kennzeichnung, auch bei zahlreichen Outputs oder OP_RETURN.
- Fehlen erforderliche Daten, entfällt die betreffende Einordnung. Eine fehlende Klassifikation blockiert die Rückverfolgung nicht.
- Bestehen alle Outputs aus OP_RETURN, liegt eine reine Datentransaktion vor.
- Bei null relevanten Outputs entfällt das Grundmuster. Ein festgestelltes OP_RETURN-Merkmal bleibt sichtbar.

### 3.3 Grundmuster bestimmen

| Inputs | Relevante Outputs | Grundmuster | Anzeigen |
|---:|---:|---|:---:|
| 1–5 | 1 | Einzeltransfer | Nein |
| 1–5 | 2 | Standardzahlung | Nein |
| 1–5 | 3–9 | Mehrfachzahlung | Ja |
| 1–5 | ≥ 10 | Sammelzahlung | Ja |
| 6–9 | 1 | Kleine Konsolidierung | Ja |
| ≥ 10 | 1 | Konsolidierung | Ja |
| ≥ 6 | 2 | Zahlung mit vielen Inputs | Ja |
| ≥ 6 | ≥ 3 | Komplexe Transaktion | Ja |

### 3.4 Spezifischere Muster prüfen

Die erste passende Regel ersetzt das Grundmuster. Trifft keine zu, bleibt das Grundmuster bestehen.

1. **Betragsgleiche Outputs** gelten ab fünf Inputs, wenn eine Betragsgruppe mindestens fünf unterschiedliche Ausgabeskripte umfasst und mindestens 30 % aller relevanten Outputs enthält. CoinJoin erscheint nur als mögliche Erklärung.
2. **Aufteilung** gilt bei höchstens fünf Inputs und mindestens fünf relevanten Outputs, wenn mindestens 80 % der relevanten Outputs denselben Betrag haben.
3. **Sammelzahlung** gilt auch bei vielen Inputs, wenn mindestens zehn relevante Outputs vorliegen und ihre Anzahl mindestens das Dreifache der Input-Anzahl beträgt.

Die Regeln müssen unabhängig von der Reihenfolge der Inputs und Outputs funktionieren. Die Anteile dienen nur der internen Berechnung.

**Datenausgabe** wird unabhängig vom Grundmuster erfasst. Bei einer sonst unauffälligen Transaktion erscheint nur die Datenausgabe. Bei einem bereits auffälligen Muster bleibt dessen Symbol bestehen. Kurzinfo und Details nennen zusätzlich die Datenausgabe.

## 4. Darstellung

### 4.1 Graph

Zuerst die Platzierung in den bestehenden 174 × 82 logischen Pixel grossen Knoten prototypisieren. Ab Zoomstufe 0,9 erscheint rechts unten neben der Blockhöhe ein neutrales Vektorsymbol. Die vorhandenen Beschriftungen, Statusfarben, Markierungen, Knotengrössen und Positionen bleiben erhalten.

| Muster | Symbol |
|---|---|
| Mehrfachzahlung | Wenige verzweigende Pfeile |
| Sammelzahlung | Stark verzweigender Pfeil |
| Kleine Konsolidierung und Konsolidierung | Zusammenlaufende Pfeile |
| Zahlung mit vielen Inputs | Zusammenlaufende Pfeile mit zwei Ausgängen |
| Aufteilung | Gleich grosse Rechtecke |
| Betragsgleiche Outputs | Parallele Gleichheitszeichen |
| Komplexe Transaktion | Gekreuzte Pfeile |
| Datenausgabe | Dokument |

Symbole mit egui-Zeichenoperationen zeichnen. Das sichtbare Muster unabhängig von der Zoomstufe in die zugängliche Knotenbeschreibung aufnehmen.

### 4.2 Kurzinfo

Bei auffälligen Transaktionen die vorhandene Kurzinfo um Muster, Messwerte und mögliche Erklärungen ergänzen. Diese Angaben stehen auch bei ausgeblendetem Symbol und bei hohem Zoom zur Verfügung.

```text
Sammelzahlung

2 Inputs → 87 Outputs

Mögliche Erklärungen
• Börsenauszahlung
• Mining-Pool-Auszahlung
• Andere gebündelte Zahlungen
```

### 4.3 Knotendetails

Nur für auffällige Transaktionen unmittelbar nach «Transaktion und Block» den aufklappbaren Abschnitt «Transaktionsmuster» ergänzen. Die Messwerte sollen die Einordnung nachvollziehbar machen. Weicht die Zahl relevanter Outputs von der Gesamtzahl ab, beide Zahlen eindeutig benennen.

```text
⌄ Transaktionsmuster

  Sammelzahlung

  2 Inputs → 87 Outputs
  86 unterschiedliche Ausgabeskripte
  83 unterschiedliche Beträge

  Mögliche Erklärungen
  • Auszahlung einer Bitcoin-Börse
  • Auszahlung eines Mining-Pools
  • Andere gebündelte Zahlungen
```

```text
⌄ Transaktionsmuster

  Betragsgleiche Outputs

  12 Inputs → 15 Outputs
  10 Outputs mit je 0.10000000 BTC

  Mögliche Erklärungen
  • CoinJoin
  • Gleichartige Sammelzahlung
  • Aufteilung von Guthaben
```

```text
⌄ Transaktionsmuster

  Konsolidierung

  43 Inputs → 1 Output

  Mögliche Erklärungen
  • Zusammenführung kleiner Guthaben
  • Vorbereitung zukünftiger Zahlungen
  • Zusammenführung von Einzahlungen
```

## 5. Technische Umsetzung

### Engine

- Das fachliche Modul `transaction_pattern` kapselt Merkmalsextraktion und Klassifikation. Es ist ohne Netzwerk und GUI testbar.
- `TransactionFeatures` enthält die Messwerte. `TransactionPattern` bündelt das primäre Muster (`TransactionPatternKind`), zusätzliche Merkmale, relevante Messwerte und mögliche Erklärungen (`TransactionInterpretation`).
- `OutputMetadata` erhält ein optionales Klassifikationsergebnis. Die Engine liefert fachliche Werte ohne lokalisierte Texte.

### Datenanbieter

- Die bereits von Esplora gelieferten Inputs, Output-Beträge und Skripte sowohl beim Laden der Adresshistorie als auch bei der Rückverfolgung auswerten.
- Pro geladener Transaktion einmal klassifizieren und das Ergebnis für alle zugehörigen Outputs wiederverwenden. Keine dauerhafte Speicherung vollständiger Transaktionen, zusätzlichen Netzwerkanfragen oder externen Adressdatenbanken.
- Historische Vorkommen anhand von Block-Hash und Transaktionsposition auseinanderhalten. Eine TXID allein genügt bei BIP30-Duplikaten nicht.

### Desktop-Anwendung und Dokumentation

- Symbole, Kurzinfos, zugängliche Beschreibungen und Detailabschnitt integrieren. Deutsche Texte zentral in der Darstellungsschicht pflegen und vorhandene Betrags- und Zahlenformatierung verwenden.
- Repräsentative Offline-Beispiele ergänzen. Für diese Umsetzung sind keine neuen Bibliotheken vorgesehen.
- Bei der Implementierung die Abschnitte 6, 7, 16 und 17 der [Spezifikation](SPEC.md) anpassen. Beobachtete Merkmale und mögliche Zwecke klar trennen. Die bisherige Einschränkung für heuristische Wechselgelderkennung einzelner Outputs bleibt bestehen.

### Vorgehen in vier Schritten

Jeder Schritt ist ein eigener Implementierungsauftrag und baut auf dem geprüften, funktionsfähigen Zwischenstand des vorherigen Schritts auf. Tests und Dokumentation einschliesslich der betroffenen Abschnitte von [SPEC.md](SPEC.md) im jeweiligen Schritt mitführen. Vor dem nächsten Auftrag die für die Änderung vorgesehenen Prüfungen und Reviews gemäss [AGENTS.md](../AGENTS.md) abschliessen.

#### Schritt 1 – Klassifikation in der Engine

Das Modul `transaction_pattern` mit den fachlichen Typen, der Merkmalsextraktion und den zentralen Schwellenwerten aus Abschnitt 3 implementieren. Die Regeln einschliesslich ihrer Priorität und der unabhängigen Datenausgabe ohne Netzwerk und GUI testen.

**Abnahme** · Alle Fälle und Grenzwertprüfungen aus [Abschnitt 6.1](#61-klassifikation) bestehen.

#### Schritt 2 – Datenintegration und Offline-Beispiele

`OutputMetadata` um das optionale Ergebnis erweitern. In Adresshistorie und Rückverfolgung die vollständige geladene Transaktion jeweils einmal klassifizieren und das Ergebnis für ihre Outputs wiederverwenden. Repräsentative Offline-Beispiele für die folgenden GUI-Schritte bereitstellen.

**Abnahme** · Die Integritätsprüfungen aus [Abschnitt 6.2](#62-fachliche-integrität) bestehen. Beide Ladewege liefern für dasselbe historische Vorkommen identische Ergebnisse. BIP30-Duplikate bleiben getrennt.

#### Schritt 3 – Graphdarstellung und Barrierefreiheit

Zuerst die Platzierung im bestehenden Knoten mit den Offline-Beispielen prototypisieren. Danach die Vektorsymbole, die Zoomgrenze und die zugängliche Knotenbeschreibung gemäss Abschnitt 4.1 umsetzen. Die deutschen Musterbezeichnungen für alle Ansichten zentral bereitstellen.

**Abnahme** · Die graphbezogenen Kriterien aus [Abschnitt 6.3](#63-benutzeroberfläche) mit `egui_kittest` und in der nativen App prüfen. Unmittelbar unter und ab Zoom 0,9 bleiben Beschriftungen und Markierungen lesbar und die Knotengeometrie unverändert. Die zugängliche Beschreibung nennt das Muster auf beiden Zoomstufen.

#### Schritt 4 – Kurzinfo, Knotendetails und Gesamtabnahme

Kurzinfo und aufklappbaren Detailabschnitt gemäss den Abschnitten 4.2 und 4.3 ergänzen. Die gemeinsamen Musterbezeichnungen wiederverwenden und die deutschen Texte für Messwerte und mögliche Erklärungen zentral ergänzen.

**Abnahme** · Alle drei Ansichten gemeinsam anhand von [Abschnitt 6.3](#63-benutzeroberfläche) prüfen, einschliesslich gewöhnlicher Transaktionen und schmaler Fenster. Die Gesamtabnahme gemäss [Abschnitt 6.4](#64-abschluss-der-implementierung) abschliessen.

## 6. Tests und Abnahme

### 6.1 Klassifikation

Sofern nicht anders angegeben, haben die Testfälle positive Outputs mit unterschiedlichen Beträgen und ohne OP_RETURN.

| Testfall | Erwartetes Ergebnis |
|---|---|
| 1 Input, 1 Output | Einzeltransfer, keine Anzeige |
| 2 oder 5 Inputs, 2 Outputs | Standardzahlung, keine Anzeige |
| 6 Inputs, 2 Outputs | Zahlung mit vielen Inputs |
| 2 Inputs, 4 Outputs | Mehrfachzahlung |
| 1 Input, 10 Outputs | Sammelzahlung |
| 2 Inputs, 87 Outputs | Sammelzahlung |
| 8 Inputs, 1 Output | Kleine Konsolidierung |
| 43 Inputs, 1 Output | Konsolidierung |
| 1 Input, 20 identische Beträge | Aufteilung |
| 12 Inputs, 15 Outputs, davon 10 betragsgleich mit unterschiedlichen Skripten | Betragsgleiche Outputs |
| 5 Inputs, 5 gleiche Beträge an 5 verschiedene Skripte | Betragsgleiche Outputs vor Aufteilung |
| 5 Inputs, 5 gleiche Beträge an ein Skript | Aufteilung |
| 10 Inputs, 30 Outputs | Sammelzahlung |
| 15 Inputs, 12 Outputs | Komplexe Transaktion |
| 2 Inputs, 2 positive Outputs und OP_RETURN | Nur Datenausgabe sichtbar |
| 2 Inputs, 10 positive Outputs und OP_RETURN | Sammelzahlung mit zusätzlicher Datenausgabe |
| Ausschliesslich OP_RETURN-Outputs | Reine Datentransaktion |
| Coinbase mit zahlreichen Outputs | Nur bestehende Coinbase-Kennzeichnung |
| Fehlende Pflichtmerkmale für die Klassifikation | Keine zusätzliche Anzeige |

Alle Schwellenwerte unmittelbar unterhalb, auf und oberhalb der Grenze prüfen. Zusätzlich Reihenfolgen variieren, gleich grosse Betragsgruppen und wiederholte Skripte abdecken.

### 6.2 Fachliche Integrität

- Geschwister-Outputs desselben historischen Vorkommens erhalten über beide Ladewege dieselbe Klassifikation. Historische Duplikate bleiben getrennt.
- Fehlende Klassifikationsdaten, offene Referenzen und ausgeblendete Layer verfälschen weder die Strukturmerkmale noch die Rückverfolgung.
- Keine zusätzlichen Anbieterabfragen und keine Änderungen an Kanten, Layern, Pfadstatistiken oder Untersuchungszuständen.
- Keine Zuordnung einzelner Outputs zu vermuteten Besitzern oder Wechselgeldrollen.

### 6.3 Benutzeroberfläche

Mit `egui_kittest` und der nativen Anwendung prüfen.

- Gewöhnliche Transaktionen ohne zusätzliche Datenausgabe bleiben in Graph, Kurzinfo und Details unverändert.
- Symbole sind unterscheidbar und verdecken keine Beschriftungen. Zoomstufen unmittelbar unter und ab 0,9 prüfen.
- Kurzinfos und zugängliche Beschreibungen enthalten das Muster auch bei ausgeblendetem Symbol.
- Detailabschnitte erscheinen ausschliesslich bei auffälligen Mustern. Seitenansicht und Dialog bei schmalen Fenstern prüfen.
- Auswahl, Untersuchungsstatus, gemeinsame Vorfahren und Transaktionsgruppierung bleiben gleichzeitig erkennbar.
- Keine Wahrscheinlichkeiten oder Vertrauensstufen für Transaktionsmuster in irgendeiner Ansicht.

### 6.4 Abschluss der Implementierung

Gemäss [AGENTS.md](../AGENTS.md) die Formatierung mit `cargo fmt --all`, den vollständigen Prüflauf mit `scripts/verify.sh --check`, native GUI-Tests, Sichtprüfung, Dokumentationsprüfung, fachliche Abnahme und Architekturreview durchführen. Änderungen zur Prüfung im Arbeitsbaum belassen.

## 7. Abgrenzung

Für spätere Erweiterungen zurückgestellt bleiben statistische Wahrscheinlichkeitsmodelle, Peeling Chains, Lightning-Kanäle, PayJoin, Dust-Angriffe, transaktionsübergreifende Verhaltensanalysen, Musterfilter, Statistiken nach Muster und manuelle Klassifikationen.

Die Identifikation bestimmter Anbieter oder Besitzer, Wallet-Clustering, Risikobewertungen und die Bestimmung einzelner Wechselgeld-Outputs bleiben ausgeschlossen.
