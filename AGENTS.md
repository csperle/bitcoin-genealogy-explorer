# AGENTS.md

## Konvention für Coding Docs

Jede Information hat einen verbindlichen Ablageort. Verweise aus anderen Dokumenten direkt auf den zuständigen Abschnitt.

- [AGENTS.md](AGENTS.md) regelt Arbeitsweise, Stack, Architektur und Prüfungen.
- [SPEC.md](docs/SPEC.md) ändert sich bei neuem oder geändertem Produktverhalten und fachlichen Abnahmekriterien. Beschreibe jede Regel einmal. Ergänze bei der Abnahme konkrete Fälle und erwartete Werte, die über die Regel hinausgehen.
- [DECISIONS.md](docs/DECISIONS.md#übersicht) dokumentiert langfristig relevante technische Entscheidungen als kompakte Architecture Decision Records (ADR). Vergib fortlaufende, stabile Kennungen (`ADR-001`, `ADR-002`, …) und verlinke jeden Eintrag mit Titel und Status in der Übersicht. Halte im Eintrag Status, Kontext, Entscheidung mit Begründung und Konsequenzen einschliesslich relevanter Nachteile fest. Ergänze belegte Alternativen und Referenzen bei Bedarf. Verweise für Produktregeln auf die Spezifikation. Verwende «Vorgeschlagen», «Akzeptiert» oder «Ersetzt». Bei einem Richtungswechsel bleibt der bisherige ADR mit Status «Ersetzt» und einem Link auf seinen Nachfolger erhalten.
- [STATUS.md](docs/STATUS.md) enthält nur laufende und nächste Arbeiten, offene Fragen, Einschränkungen und Blocker. Entferne umgesetzte Features aus dem Status und archiviere sie unter [docs/archive/](docs/archive/) in `YYYY-MM-DD-IMPLEMENTED.md` mit dem Abschlussdatum. Fasse die am selben Tag abgeschlossenen Features in einer Datei zusammen. Beschreibe je Feature kurz das Ergebnis und verlinke die zuständigen Abschnitte der Spezifikation und gegebenenfalls die ADRs. Entferne sonstige erledigte Punkte.
- Implementierungsdetails gehören in den Code, ausführbare Prüfungen in Tests und die Änderungshistorie in Git. Halte gewöhnliche Testläufe und erfolgreiche Standardprüfungen nicht dauerhaft fest.

Lies vor Produktänderungen die offenen Punkte und die relevanten Abschnitte der Spezifikation samt Abnahmekriterien. Ermittle sie über Überschriften, Verweise und gezielte Suche. Lies Entscheidungen, aktive Pläne, Quelltext und Logs nach Bedarf in Ausschnitten. Erweitere den Kontext bei unklaren Abhängigkeiten. Lies unveränderte Inhalte im selben Kontext nur bei Bedarf erneut.

Schliesse `docs/archive/` standardmässig aus der Kontextsuche und aus routinemässigen Dokumentationsprüfungen aus (bei `rg` mit `-g '!docs/archive/**'`). Lies Archivdokumente nur bei einem konkreten Archivauftrag oder wenn eine historische Frage anhand der aktiven Dokumentation offenbleibt. Beschränke dich dann auf die benötigten Dateien und Abschnitte. Beim Archivieren eines Features genügt die betroffene Tagesdatei.

Eine Codeänderung allein erfordert keine Dokumentationsänderung. Suche vor Ergänzungen nach vorhandenen Aussagen und aktualisiere diese. Lege Kapitel nur für eigenständige Themen an. Überführe vor dem Archivieren von Features und abgeschlossenen Plänen bleibende Vorgaben und Erkenntnisse an ihren Ablageort. Bewahre bestehende Archivdokumente bei der Bereinigung aktiver Dokumente als historische Stände auf. Aktive Regeln müssen ohne Archiv verständlich sein. Prüfe zum Abschluss betroffene Aussagen auf Redundanz, Aktualität und gültige Verweise.

## Sprachkonvention

- Verfasse Commit-Nachrichten einschliesslich Betreff und Beschreibung immer auf Englisch.
- Verwende im Code immer englische Namen für Variablen, Funktionen und Methoden. Verfasse Codekommentare einschliesslich Dokumentationskommentaren auf Englisch.

## Ziel und Stack

- Setze den [Produktumfang](docs/SPEC.md#1-ziel-der-anwendung) nativ unter Linux um. Verwende aktuelles stabiles Rust mit Edition 2024 und Cargo. `eframe` integriert egui, wgpu und winit.
- Nutze `eframe::egui` oder eine versionsgleiche direkte Abhängigkeit. Halte X11, Wayland, AccessKit und Systemzwischenablage aktiv und verwende die passende Version von `egui_kittest`. Ergänze Abhängigkeiten sparsam und führe `Cargo.lock` im Repository mit. [Manifest](Cargo.toml) · [Toolchain](rust-toolchain.toml)

## Architektur

- Engine-first nach dem Vorbild von ArtCraft. Trenne Fachlogik, Datenmodell, Befehle und Persistenz von der GUI. Die Desktop-App verwendet die Engine, die sich ohne Fenster testen lassen muss.
- Nutze klare Typen, kleine Module und bei Bedarf Cargo-Workspaces. Vermeide unnötiges `unsafe`, globale Zustände, blockierende UI-Operationen und unnötige Abstraktionen. Unterstütze Undo/Redo, falls fachlich sinnvoll.
- Kapsle die Kommunikation zwischen Modulen, Komponenten und Services hinter klaren Schnittstellen, die austauschbare Implementierungen erlauben. Über diese Schnittstellen werden ausschliesslich Value-Objekte als Daten ausgetauscht.
- Halte den Abhängigkeitsgraphen gerichtet und frei von Zyklen. Verwende bei Bedarf Dependency Injection und verdrahte die Implementierungen am Einstiegspunkt der Anwendung.
- Halte fachliche Erweiterungen möglichst lokal. Bündle zusammengehörige Regeln und Daten, trenne unabhängig veränderliche Verantwortlichkeiten und halte öffentliche Schnittstellen klein. Fachlogik soll sich ohne Netzwerk und GUI testen lassen.
- Gib jedem veränderlichen Zustand einen eindeutigen Eigentümer. Mache gültige Zustandsübergänge und Fehler durch Typen sichtbar. Berücksichtige bei Hintergrundarbeit Abbruch, verspätete Ergebnisse und Ressourcenfreigabe.
- Bevorzuge die einfachste tragfähige Lösung. Vermeide mehrfach gepflegte Fachregeln. Führe zusätzliche Abstraktionen nur bei konkretem Nutzen ein und verbessere die Struktur schrittweise.

## Arbeitsablauf

1. Anforderungen und Akzeptanzkriterien klären; vorhandenen Code und Dokumentation prüfen. Kritische GUI-Funktionen zuerst prototypisieren.
2. Kleine, testbare, in sich gekapselte Änderungen implementieren. Neue Funktionen und Fehlerkorrekturen mit Tests absichern.
3. Nach Änderungen als Hauptagent `cargo fmt --all` ausführen und den [vollständigen Prüflauf](#testdurchführung) beauftragen. Optional `cargo nextest run`, `cargo audit`, `cargo deny check`.
4. Bei UI-Änderungen die echte App starten, relevante Abläufe bedienen, Screenshots prüfen und Fehler selbstständig korrigieren. Tests wiederholen, bis Akzeptanzkriterien erfüllt sind.
5. Bei grösseren Änderungen vor dem Abschluss das [Architekturreview](#architekturreview) durchführen.
6. Änderungen zur Prüfung im Arbeitsbaum belassen. Einen Commit erst erstellen, wenn der Benutzer ausdrücklich darum bittet.

Berichte abschliessend kurz über Ergebnis, Prüfungen, relevante Entscheidungen, Reviewbefunde und offene Punkte. Vermeide vollständige Logs und Wiederholungen.

### Testdurchführung

- Gezielte Einzeltests führt der Hauptagent selbst aus. Für vollständige Prüfungen und [GUI-Läufe](#gui-tests) startet er den [test_runner](.codex/agents/test_runner.toml) ohne Gesprächshistorie (`fork_turns="none"`). Übergib nur Prüfumfang, benötigte Testdaten und GUI-Schritte. Bündle zusammengehörige Läufe.
- Der Runner führt [scripts/verify.sh --check](scripts/verify.sh) aus. Es prüft die Formatierung ohne Änderungen und führt mit festem Lockfile (`--locked`) `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` und `cargo build --workspace` aus. GUI-Läufe erfolgen bei Bedarf zusätzlich.
- Der Hauptagent wartet auf den Kurzbericht, übergibt die Bildpfade zur Sichtprüfung, korrigiert Fehler und beauftragt die erneute Prüfung. Vollständige Logs bleiben lokal. Falls die Rolle fehlt, nutze einen allgemeinen Agenten mit Modell, Aufwand und Anweisungen aus der Rollendatei. Ohne Delegationsmöglichkeit führt der Hauptagent die Prüfungen selbst aus.

### Architekturreview

Eine Änderung gilt als grösser, wenn sie mindestens eines dieser Kriterien erfüllt:

- Sie führt ein Modul, eine Komponente, einen Service oder einen Adapter ein, entfernt ihn oder verschiebt seine Verantwortung.
- Sie ändert eine Schnittstelle zwischen Komponenten, die darüber ausgetauschten Typen oder die Verdrahtung von Abhängigkeiten.
- Sie ändert einen fachlichen Ablauf über mehrere Komponenten hinweg, etwa zwischen GUI, Engine und Datenanbieter.

Nach Umsetzung und Prüfungen muss der Hauptagent bei jeder solchen Änderung den Subagenten [`architecture_reviewer`](.codex/agents/architecture_reviewer.toml) starten. Starte ihn mit eigenem Kontext ohne Gesprächshistorie (`fork_turns="none"`). Übergib Ziel, Diff-Basis, betroffene Pfade einschliesslich neuer Dateien und bei Bedarf relevante Anforderungen. Warte vor der Abschlussantwort auf das Ergebnis, berücksichtige die Befunde und fasse sie samt Umgang damit zusammen. Wenn infolge des Reviews erneut Modulgrenzen, Schnittstellen oder Abhängigkeiten geändert werden, lass den überarbeiteten Diff nochmals prüfen, mit Fokus auf die seit dem Review geänderten Grenzen und deren Auswirkungen. Falls die benannte Rolle nicht verfügbar ist, delegiere die Prüfung an einen allgemeinen Subagenten mit den Anweisungen aus der verlinkten Datei. Ist keine Delegation möglich, weise im Abschluss auf das ausstehende Architekturreview hin.

Priorisiere bestätigte [Architekturbefunde](.codex/agents/architecture_reviewer.toml) nach ihrer Auswirkung.

- **P1 – Kritisch**. Schwerwiegende Architekturverletzungen vor Abschluss beheben.
- **P2 – Hoch**. Konkrete Probleme mit erheblichen Folgen für Wartbarkeit oder Erweiterbarkeit im aktuellen Arbeitspaket beheben.
- **P3 – Mittel**. Bei begrenztem strukturellem Nutzen Aufwand und Wirkung abwägen.
- **P4 – Hinweis**. Langfristiges Verbesserungspotenzial bei Bedarf dokumentieren.

## GUI-Tests

- Prüfe Verhalten, Eingaben, Zustände, Texte und messbare Geometrie bevorzugt mit `egui_kittest`. Starte bei UI-Änderungen zusätzlich die echte App und prüfe die betroffenen Abläufe einschliesslich der Darstellung.
- [scripts/gui-smoke-test.sh](scripts/gui-smoke-test.sh) öffnet die Einstellungen und verkleinert das Fenster. Für weitere Abläufe startet [scripts/gui-start.sh](scripts/gui-start.sh) die App unter Xvfb mit X11 und Mesa/Vulkan, führt den übergebenen Befehl aus und beendet App und Display automatisch. Benötigt `xvfb-run`, `xauth`, `xdotool` und ImageMagick 7.
- Beispiel für einen Ausschnitt der Kopfzeile im Anwendungsfenster

  ```sh
  scripts/gui-start.sh bash -c 'xdotool mousemove --window "$GUI_WINDOW" 1180 28 click 1; sleep 0.5; scripts/screenshot.sh kopf 600x80+642+0'
  ```

- [scripts/screenshot.sh](scripts/screenshot.sh) speichert Originale unter `$GUI_DIR`, gibt für gleiche Bildinhalte denselben Pfad zurück und liefert standardmässig eine Vorschau bis 960 × 720. Nutze `FULL_SIZE=1` für Details. Erfasse nur relevante Zustände und bei lokalen Änderungen passende Ausschnitte.
- Beauftrage für die Sichtprüfung den [visual_reviewer](.codex/agents/visual_reviewer.toml) mit eigenem Kontext (`fork_turns="none"`, `gpt-6.1-terra`, `low`). Übergib zusammengehörige Bildpfade, Sollzustände und Kriterien gebündelt. Prüfe selbst nur unklare Bilder oder übernimm die Sichtprüfung bei fehlender Delegationsmöglichkeit. Behebe Fehler und prüfe die betroffenen Zustände erneut. Der Skripterfolg allein bestätigt kein korrektes Layout.

## Referenzen

[egui](https://github.com/emilk/egui) · [kittest_inspector](https://github.com/rerun-io/kittest_inspector) · [ArtCraft](https://github.com/storytold/photocraft)
