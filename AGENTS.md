# AGENTS.md

## Dokumentation

- Prüfe vor Produktänderungen selbst oder über die [Anforderungsrecherche](#delegation) die offenen Punkte und Abnahmen in [STATUS.md](docs/STATUS.md), die relevanten Produktanforderungen in [SPEC.md](docs/SPEC.md) und die zugehörigen Tests. Nutze Überschriften, Verweise und gezielte Suche. Lies weitere Quellen in Ausschnitten, erweitere den Kontext bei unklaren Abhängigkeiten und lies Unverändertes nur bei Bedarf erneut.
- Schliesse `docs/archive/` bei Suchen und Routineprüfungen aus (`rg -g '!docs/archive/**'`). Lies nur die benötigten Archivabschnitte bei einem Archivauftrag oder einer sonst ungeklärten historischen Frage.
- Beauftrage als Hauptagent nach jeder Änderung den [documentation_maintainer](.codex/agents/documentation_maintainer.toml) mit eigenem Kontext ohne Gesprächshistorie. Starte ihn erst nach Prüflauf, fachlicher Abnahme und Reviews. Übergib Ziel, Diff-Basis, neue Dateien, fachliche Änderungen, technische Entscheidungen samt Begründungen sowie die Prüf- und Abnahmeergebnisse. Falls die Rolle fehlt, nutze einen allgemeinen Agenten mit den Vorgaben der Rollendatei.
- [scripts/check-docs.sh](scripts/check-docs.sh) prüft lokale Markdown-Verweise und Abschnittsanker in README.md, AGENTS.md und `docs/*.md` (ohne Archiv). Nutze es nach Änderungen an Dokumenten, Überschriften oder verlinkten Dateien. Einzelne Dateien lassen sich als Argumente übergeben.
- Gleiche als Hauptagent die Rückmeldung für SPEC, STATUS, DECISIONS und README mit dem finalen Diff zur Ausgangsbasis und den tatsächlichen Dateiinhalten ab. Berücksichtige neue Dateien und spätere Korrekturen. Kläre Widersprüche und prüfe nach Verschiebungen die Verweise in aktiven Dokumenten. Bei beauftragten Commits kontrolliere auch den eingecheckten Stand. Ohne Delegationsmöglichkeit übernimm die Pflege gemäss Rollendatei selbst.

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
5. Prüfe die [fachliche Abnahme](#fachliche-abnahme). Bei grösseren Änderungen vor dem Abschluss das [Architekturreview](#architekturreview) durchführen.
6. Änderungen zur Prüfung im Arbeitsbaum belassen. Einen Commit erst erstellen, wenn der Benutzer ausdrücklich darum bittet.

Berichte abschliessend kurz über Ergebnis, Prüfungen, relevante Entscheidungen, Reviewbefunde und offene Punkte. Vermeide vollständige Logs und Wiederholungen.

### Delegation

- Der Hauptagent verantwortet Planung, Architektur, Schnittstellen, Integration und Abschluss. Er implementiert Funktionen und Fehlerkorrekturen selbst. Die einzige Ausnahme für delegierte Änderungen am Produktcode sind [mechanische Refactorings](#mechanische-refactorings).
- Starte die folgenden Rollen mit eigenem Kontext ohne Gesprächshistorie (in Codex `fork_turns="none"`). Bündle verwandte Fragen, nutze denselben Agenten für passende Folgeaufträge und bearbeite unabhängige Aufgaben möglichst parallel. Übergib nur den nötigen Kontext.
- Für Übergaben und Reviews schreibt [scripts/review-diff.sh](scripts/review-diff.sh) den vollständigen Diff zur optional angegebenen Basis (Standard `HEAD`) einschliesslich unversionierter, nicht ignorierter Dateien nach `target/review.patch` und gibt eine Statistik samt Liste der unversionierten Dateien aus.
- Verwende beim Start eines Subagenten den vollständigen Rollennamen; in Codex als `task_name`, etwa `test_runner`. Wenn du dieselbe Rolle im selben Kontext mehrfach startest, ergänze bei Bedarf ein eindeutiges Suffix, etwa `test_runner_2`.
- Pflege Beschreibung und Anweisungen jeder Rolle in [.codex/agents](.codex/agents) und [.opencode/agents](.opencode/agents) gleichlautend und prüfe Metadaten, Rollenverweise, Prompts und verfügbare OpenCode-Modelle mit [scripts/check-agents.sh](scripts/check-agents.sh).
- [.opencode/opencode.json](.opencode/opencode.json) deaktiviert den eingebauten Agenten `explore`, da der [code_researcher](.codex/agents/code_researcher.toml) dessen Aufgabe mit einem günstigeren Modell übernimmt.
- Falls eine Rolle fehlt, nutze einen allgemeinen Agenten mit Modell, Aufwand und Anweisungen der Rollendatei. Ohne Delegationsmöglichkeit übernimmt der Hauptagent die Aufgabe selbst.
- Beauftrage bei umfangreicher oder verteilter Anforderungslage den [requirements_researcher](.codex/agents/requirements_researcher.toml) mit Ziel und Umfang. Kläre Widersprüche und entscheide selbst über die Auslegung.

### Code-Recherche

- Delegiere umfangreiche oder ergebnisoffene Recherchen zu Quellcode, Bibliotheks-APIs und Git-Historie an den [code_researcher](.codex/agents/code_researcher.toml).
- Nutze die gemeldeten Fundstellen beider Recherche-Rollen. Lies gezielt entscheidende Stellen nach und vermeide doppelte Suchen. Erledige eng begrenzte Recherchen selbst, wenn die Übergabe aufwendiger wäre.

### Fehleranalyse

- Beauftrage bei unklaren, unregelmässigen oder modulübergreifenden Fehlern den [bug_investigator](.codex/agents/bug_investigator.toml) mit Symptom, erwartetem Verhalten, bekannten Schritten, Logpfaden und verdächtiger Diff-Basis. Offensichtliche Fehler behebst du direkt.
- Prüfe die Belegkette, setze die Korrektur selbst um und sichere sie mit einem Regressionstest ab.

### Code-Review

- Beauftrage bei Änderungen an Produktcode den [code_reviewer](.codex/agents/code_reviewer.toml) mit Ziel, Diff-Basis, betroffenen Pfaden und relevanten Kriterien. Er prüft konkrete Verhaltensfehler, Regressionen, Randfälle, Sicherheitsrisiken und Testlücken.
- Übernimm belegte Befunde oder begründe, warum du ihnen nicht folgst. Bei grösseren Änderungen kommt das [Architekturreview](#architekturreview) hinzu; es prüft strukturelle Fragen und ersetzt das Code-Review nicht.

### Mechanische Refactorings

- Delegiere umfangreiche, eindeutig vorgegebene Umformungen ohne Verhaltensänderung an den [refactoring_worker](.codex/agents/refactoring_worker.toml), etwa Umbenennungen, das Verschieben unveränderter Funktionen oder das Anpassen von Importen und Aufrufstellen.
- Lege Zielzustand, betroffene Symbole und erlaubte Dateien fest. Weise keine parallel bearbeiteten Dateien zu. Übernimm unklare Fälle selbst und prüfe den Diff vor dem Prüflauf auf Vollständigkeit und unverändertes Verhalten. Der Agent prüft die Kompilierbarkeit mit [scripts/check.sh](scripts/check.sh).

### Tests schreiben

- Delegiere klar abgrenzbare Testaufgaben an den [test_writer](.codex/agents/test_writer.toml). Gib Schnittstellen, erwartetes Verhalten und die erlaubten reinen Testdateien und Testdaten vor. Weise keine parallel bearbeiteten Dateien zu. Der Agent führt seine Tests gezielt mit [scripts/test.sh](scripts/test.sh) aus.
- Prüfe die Änderungen vor der Integration. Tests in Dateien mit Produktcode und nötige Anpassungen am Produkt übernimmt der Hauptagent selbst.

### Fachliche Abnahme

- Leite die Abnahme aus Auftrag und Produktanforderungen ab. Halte ausstehende Nachweise ausschliesslich unter [Offene Abnahmen](docs/STATUS.md#offene-abnahmen) fest. Prüfe auch nach reinen Teständerungen, welche Nachweise noch fehlen. Entferne erledigte Punkte nach erfolgreicher manueller Abnahme oder automatisierter Abdeckung.
- Wiederhole bei Änderungen an der [Routenbindung](docs/SPEC.md#141-adressen-und-routenbindung) die Kontrolle der tatsächlichen Netzwerk- und DNS-Zugriffe unter Linux mit echten Diensten und bei deren Ausfall. Prüfe bei Änderungen an [externen Links](docs/SPEC.md#15-datenschutz) die Übergabe an den Systembrowser nach Freigabe und Abbruch.
- Beauftrage bei Produktänderungen nach den Prüfungen den [acceptance_reviewer](.codex/agents/acceptance_reviewer.toml). Übergib Ziel, Kriterien, Diff-Basis, betroffene und neue Dateien, aktuelle Prüf- und Sichtbefunde sowie neue Anforderungen, die noch nicht in der Spezifikation stehen.
- Kläre Abweichungen und fehlende Nachweise, korrigiere bestätigte Fehler und prüfe betroffene Kriterien erneut. Die abschliessende Bewertung bleibt beim Hauptagenten.

### Testdurchführung

- Für einen schnellen Kompilier-Check während der Entwicklung nutzt der Hauptagent [scripts/check.sh](scripts/check.sh). Es führt `cargo check --workspace --locked --all-targets` aus, zeigt bei Fehlern nur die relevanten Auszüge und nennt den Logpfad. Es ergänzt die gezielten Tests und den vollständigen Prüflauf, ersetzt sie aber nicht.
- Gezielte Einzeltests führt der Hauptagent selbst mit [scripts/test.sh](scripts/test.sh) aus, etwa `scripts/test.sh graph_search` oder `scripts/test.sh --test analysis`. Es zeigt nur Fehler und Summen und schlägt fehl, wenn kein Test ausgeführt wurde. Für vollständige Prüfungen startet er den [test_runner](.codex/agents/test_runner.toml) mit eigenem Kontext ohne Gesprächshistorie und übergibt nur den Prüfumfang. [GUI-Läufe](#gui-tests) übernimmt der gui_tester. Bündle zusammengehörige Läufe.
- Der Runner führt [scripts/verify.sh --check](scripts/verify.sh) aus. Es prüft die Formatierung ohne Änderungen und führt mit festem Lockfile (`--locked`) `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` und `cargo build --workspace` aus.
- Der Runner meldet Fehler und offensichtliche Ursachen. Der Hauptagent wartet auf den Kurzbericht, beauftragt bei unklarer Ursache die [Fehleranalyse](#fehleranalyse), korrigiert Fehler und veranlasst die erneute Prüfung. Vollständige Logs bleiben lokal. Falls die Rolle fehlt, nutze einen allgemeinen Agenten mit Modell, Aufwand und Anweisungen aus der Rollendatei. Ohne Delegationsmöglichkeit führt der Hauptagent die Prüfungen selbst aus.

### Architekturreview

Eine Änderung gilt als grösser, wenn sie mindestens eines dieser Kriterien erfüllt:

- Sie führt ein Modul, eine Komponente, einen Service oder einen Adapter ein, entfernt ihn oder verschiebt seine Verantwortung.
- Sie ändert eine Schnittstelle zwischen Komponenten, die darüber ausgetauschten Typen oder die Verdrahtung von Abhängigkeiten.
- Sie ändert einen fachlichen Ablauf über mehrere Komponenten hinweg, etwa zwischen GUI, Engine und Datenanbieter.

Nach Umsetzung und Prüfungen muss der Hauptagent bei jeder solchen Änderung den Subagenten [`architecture_reviewer`](.codex/agents/architecture_reviewer.toml) starten. Starte ihn mit eigenem Kontext ohne Gesprächshistorie. Übergib Ziel, Diff-Basis, betroffene Pfade einschliesslich neuer Dateien und bei Bedarf relevante Anforderungen. Warte vor der Abschlussantwort auf das Ergebnis, berücksichtige die Befunde und fasse sie samt Umgang damit zusammen. Wenn infolge des Reviews erneut Modulgrenzen, Schnittstellen oder Abhängigkeiten geändert werden, lass den überarbeiteten Diff nochmals prüfen, mit Fokus auf die seit dem Review geänderten Grenzen und deren Auswirkungen. Falls die benannte Rolle nicht verfügbar ist, delegiere die Prüfung an einen allgemeinen Subagenten mit den Anweisungen aus der verlinkten Datei. Ist keine Delegation möglich, weise im Abschluss auf das ausstehende Architekturreview hin.

Priorisiere bestätigte [Architekturbefunde](.codex/agents/architecture_reviewer.toml) nach ihrer Auswirkung.

- **P1 – Kritisch**. Schwerwiegende Architekturverletzungen vor Abschluss beheben.
- **P2 – Hoch**. Konkrete Probleme mit erheblichen Folgen für Wartbarkeit oder Erweiterbarkeit im aktuellen Arbeitspaket beheben.
- **P3 – Mittel**. Bei begrenztem strukturellem Nutzen Aufwand und Wirkung abwägen.
- **P4 – Hinweis**. Langfristiges Verbesserungspotenzial bei Bedarf dokumentieren.

## GUI-Tests

- Prüfe Verhalten, Eingaben, Zustände, Texte und messbare Geometrie bevorzugt mit `egui_kittest`. Starte bei UI-Änderungen zusätzlich die echte App und prüfe die betroffenen Abläufe einschliesslich der Darstellung.
- [scripts/gui-smoke-test.sh](scripts/gui-smoke-test.sh) öffnet die Einstellungen und verkleinert das Fenster. Für weitere Abläufe startet [scripts/gui-do.sh](scripts/gui-do.sh) die App, führt Eingaben nacheinander aus, wartet jeweils auf ein ruhiges Bild und erstellt Screenshots. Jeder Aufruf startet die App neu. Ein Aufruf ohne Argumente listet die Aktionen auf. Koordinaten sind Fensterpixel, mit `--norm` Werte von 0 bis 1000 relativ zur Fenstergrösse. Verwende `--norm` für Koordinaten aus Screenshots, da Vorschauen verkleinert sind und manche Modelle Bildpositionen normiert angeben. Eingaben ohne sichtbare Wirkung werden gemeldet. Verzögerte Anzeigen wie Tooltips benötigen zusätzlich `wait`.
- Beispiel für geöffnete Einstellungen und einen Ausschnitt der Kopfzeile

  ```sh
  scripts/gui-do.sh click 1180 28 shot einstellungen shot kopf:600x80+642+0
  ```

- Für eigene Skripte startet [scripts/gui-start.sh](scripts/gui-start.sh) die App unter Xvfb mit X11 und Mesa/Vulkan, führt den übergebenen Befehl aus und beendet App und Display automatisch. Ein Absturz oder Panic der App gilt als Fehler. Benötigt `xvfb-run`, `xauth`, `xdotool` und ImageMagick 7.
- [scripts/screenshot.sh](scripts/screenshot.sh) speichert Originale unter `$GUI_DIR`, gibt für gleiche Bildinhalte denselben Pfad zurück und liefert standardmässig eine Vorschau bis 960 × 720. Nutze `FULL_SIZE=1` für Details. Erfasse nur relevante Zustände und bei lokalen Änderungen passende Ausschnitte innerhalb des Fensters. Test-, Prüf- und GUI-Skripte behalten je die zehn neusten Ausgabeordner unter `target/`.
- Beauftrage für Bedienung und Sichtprüfung den [gui_tester](.codex/agents/gui_tester.toml) mit eigenem Kontext ohne Gesprächshistorie. Übergib Abläufe, Sollzustände und Kriterien gebündelt, bei vorhandenen Screenshots deren Pfade. In OpenCode endet ein Lauf nach 25 Schritten (`steps`); teile umfangreiche Prüfungen auf. Prüfe selbst nur unklare Bilder oder übernimm den Ablauf bei fehlender Delegationsmöglichkeit. Behebe Fehler und prüfe die betroffenen Zustände erneut. Der Skripterfolg allein bestätigt kein korrektes Layout.

## Referenzen

[egui](https://github.com/emilk/egui) · [kittest_inspector](https://github.com/rerun-io/kittest_inspector) · [ArtCraft](https://github.com/storytold/photocraft)
