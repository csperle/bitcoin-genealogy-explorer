# AGENTS.md

## Dokumentation

- Prüfe vor Produktänderungen selbst oder über die [Anforderungsrecherche](#delegation) die offenen Punkte und Abnahmen in [STATUS.md](docs/STATUS.md), die relevanten Produktanforderungen in [SPEC.md](docs/SPEC.md) und die zugehörigen Tests. Nutze Überschriften, Verweise und gezielte Suche. Lies weitere Quellen in Ausschnitten, erweitere den Kontext bei unklaren Abhängigkeiten und lies Unverändertes nur bei Bedarf erneut.
- Schliesse `docs/archive/` bei Suchen und Routineprüfungen aus (`rg -g '!docs/archive/**'`). Lies nur die benötigten Archivabschnitte bei einem Archivauftrag oder einer sonst ungeklärten historischen Frage.
- Passe betroffene Dokumente als Hauptagent selbst an und nur, wenn sich Anforderungen, Bedienung, langfristige Entscheidungen oder offene Punkte ändern. Ablageorte und Kürzungsregeln stehen in der Rollendatei des [documentation_maintainer](.codex/agents/documentation_maintainer.toml). Beauftrage ihn nur bei umfangreichen Dokumentationsarbeiten über mehrere Dokumente, einmal am Ende mit Ziel, Diff-Basis, Entscheidungen und Prüfergebnissen.
- [scripts/check-docs.sh](scripts/check-docs.sh) prüft lokale Markdown-Verweise und Abschnittsanker in README.md, AGENTS.md und `docs/*.md` (ohne Archiv). Nutze es nach Änderungen an Dokumenten, Überschriften oder verlinkten Dateien. Einzelne Dateien lassen sich als Argumente übergeben.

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
3. Den Prüfumfang nach der [Änderungsstufe](#änderungsstufen) wählen, `cargo fmt --all` ausführen und die [Prüfungen](#testdurchführung) selbst starten. Optional `cargo nextest run`, `cargo audit`, `cargo deny check`.
4. Die [fachliche Abnahme](#fachliche-abnahme) selbst prüfen. Bestätigte Fehler korrigieren und danach nur die betroffenen Prüfungen wiederholen.
5. Änderungen zur Prüfung im Arbeitsbaum belassen. Einen Commit erst erstellen, wenn der Benutzer ausdrücklich darum bittet.

Berichte abschliessend kurz über Ergebnis, Prüfungen, relevante Entscheidungen, Reviewbefunde und offene Punkte. Vermeide vollständige Logs und Wiederholungen.

### Änderungsstufen

Der Hauptagent arbeitet standardmässig allein. Wähle im Zweifel die kleinere Stufe, ausser bei Nebenläufigkeit, Persistenz, Netzwerk oder Datenschutz.

| Stufe | Beispiele | Prüfung | Subagenten zur Prüfung |
|---|---|---|---|
| Klein | Texte, Farben, Abstände, lokale Korrekturen | gezielter Test, einmal `scripts/verify.sh --check` | keine |
| Normal | Funktion innerhalb bestehender Struktur | neue Tests, einmal `scripts/verify.sh --check`, bei sichtbarer Änderung ein eigener Screenshot | keine |
| Gross oder riskant | neue oder verschobene Modulgrenzen, wesentliche Änderungen an Nebenläufigkeit, Persistenz, Netzwerk oder Datenschutz | wie Normal | einmal [reviewer](#review) |
| GUI-Umbau | neues Layout, neue Ansichten oder Bedienabläufe | wie Normal | einmal [gui_tester](#gui-tests) |

- Treffen die beiden letzten Stufen zu, gelten beide. Reine Änderungen an Dokumentation oder Agentenkonfiguration benötigen keine Cargo-Prüfungen.
- Starte jede prüfende Rolle höchstens einmal pro Auftrag. Korrekturen aus ihren Befunden prüft der Hauptagent selbst mit gezielten Tests. Ein weiterer Durchgang erfolgt nur auf Wunsch des Benutzers.

### Delegation

- Der Hauptagent verantwortet Planung, Architektur, Schnittstellen, Integration und Abschluss. Er implementiert Funktionen und Fehlerkorrekturen selbst. Die einzige Ausnahme für delegierte Änderungen am Produktcode sind [mechanische Refactorings](#mechanische-refactorings).
- Delegiere nur, wenn eine Aufgabe die Kriterien der Rolle klar erfüllt und die Übergabe weniger Aufwand verursacht als die eigene Ausführung. Starte Rollen mit eigenem Kontext ohne Gesprächshistorie (in Codex `fork_turns="none"`). Bündle verwandte Fragen, nutze denselben Agenten für passende Folgeaufträge und bearbeite unabhängige Aufgaben möglichst parallel. Übergib nur den nötigen Kontext.
- Für Übergaben und Reviews schreibt [scripts/review-diff.sh](scripts/review-diff.sh) den vollständigen Diff zur optional angegebenen Basis (Standard `HEAD`) einschliesslich unversionierter, nicht ignorierter Dateien nach `target/review.patch` und gibt eine Statistik samt Liste der unversionierten Dateien aus.
- Verwende beim Start eines Subagenten den vollständigen Rollennamen; in Codex als `task_name`, etwa `code_researcher`. Wenn du dieselbe Rolle im selben Kontext mehrfach startest, ergänze bei Bedarf ein eindeutiges Suffix, etwa `code_researcher_2`.
- Pflege Beschreibung und Anweisungen jeder Rolle in [.codex/agents](.codex/agents) und [.opencode/agents](.opencode/agents) gleichlautend und prüfe Metadaten, Rollenverweise, Prompts und verfügbare OpenCode-Modelle mit [scripts/check-agents.sh](scripts/check-agents.sh).
- [.opencode/opencode.json](.opencode/opencode.json) deaktiviert den eingebauten Agenten `explore`, da der [code_researcher](.codex/agents/code_researcher.toml) dessen Aufgabe mit einem günstigeren Modell übernimmt.
- Fehlt eine Rolle oder die Delegationsmöglichkeit, übernimmt der Hauptagent die Aufgabe selbst. Starte keine allgemeinen Agenten als Ersatz.
- Beauftrage bei umfangreicher oder verteilter Anforderungslage den [requirements_researcher](.codex/agents/requirements_researcher.toml) mit Ziel und Umfang. Kläre Widersprüche und entscheide selbst über die Auslegung.

### Code-Recherche

- Delegiere umfangreiche oder ergebnisoffene Recherchen zu Quellcode, Bibliotheks-APIs und Git-Historie an den [code_researcher](.codex/agents/code_researcher.toml).
- Nutze die gemeldeten Fundstellen beider Recherche-Rollen. Lies gezielt entscheidende Stellen nach und vermeide doppelte Suchen. Erledige eng begrenzte Recherchen selbst, wenn die Übergabe aufwendiger wäre.

### Fehleranalyse

- Beauftrage bei unklaren, unregelmässigen oder modulübergreifenden Fehlern den [bug_investigator](.codex/agents/bug_investigator.toml) mit Symptom, erwartetem Verhalten, bekannten Schritten, Logpfaden und verdächtiger Diff-Basis. Offensichtliche Fehler behebst du direkt.
- Prüfe die Belegkette, setze die Korrektur selbst um und sichere sie mit einem Regressionstest ab.

### Mechanische Refactorings

- Delegiere umfangreiche, eindeutig vorgegebene Umformungen ohne Verhaltensänderung an den [refactoring_worker](.codex/agents/refactoring_worker.toml), etwa Umbenennungen, das Verschieben unveränderter Funktionen oder das Anpassen von Importen und Aufrufstellen.
- Lege Zielzustand, betroffene Symbole und erlaubte Dateien fest. Weise keine parallel bearbeiteten Dateien zu. Übernimm unklare Fälle selbst und prüfe den Diff vor dem Prüflauf auf Vollständigkeit und unverändertes Verhalten. Der Agent prüft die Kompilierbarkeit mit [scripts/check.sh](scripts/check.sh).

### Tests schreiben

- Delegiere klar abgrenzbare Testaufgaben an den [test_writer](.codex/agents/test_writer.toml). Gib Schnittstellen, erwartetes Verhalten und die erlaubten reinen Testdateien und Testdaten vor. Weise keine parallel bearbeiteten Dateien zu. Der Agent führt seine Tests gezielt mit [scripts/test.sh](scripts/test.sh) aus.
- Prüfe die Änderungen vor der Integration. Tests in Dateien mit Produktcode und nötige Anpassungen am Produkt übernimmt der Hauptagent selbst.

### Fachliche Abnahme

- Leite die Abnahme aus Auftrag und Produktanforderungen ab. Halte ausstehende Nachweise ausschliesslich unter [Offene Abnahmen](docs/STATUS.md#offene-abnahmen) fest. Prüfe auch nach reinen Teständerungen, welche Nachweise noch fehlen. Entferne erledigte Punkte nach erfolgreicher manueller Abnahme oder automatisierter Abdeckung.
- Wiederhole bei Änderungen an der [Routenbindung](docs/SPEC.md#141-adressen-und-routenbindung) die Kontrolle der tatsächlichen Netzwerk- und DNS-Zugriffe unter Linux mit echten Diensten und bei deren Ausfall. Prüfe bei Änderungen an [externen Links](docs/SPEC.md#15-datenschutz) die Übergabe an den Systembrowser nach Freigabe und Abbruch.

### Testdurchführung

- Für einen schnellen Kompilier-Check während der Entwicklung nutzt der Hauptagent [scripts/check.sh](scripts/check.sh). Es führt `cargo check --workspace --locked --all-targets` aus, zeigt bei Fehlern nur die relevanten Auszüge und nennt den Logpfad. Es ergänzt die gezielten Tests und den vollständigen Prüflauf, ersetzt sie aber nicht.
- Gezielte Einzeltests führt er mit [scripts/test.sh](scripts/test.sh) aus, etwa `scripts/test.sh graph_search` oder `scripts/test.sh --test analysis`. Es zeigt nur Fehler und Summen und schlägt fehl, wenn kein Test ausgeführt wurde.
- Den vollständigen Prüflauf startet er am Ende selbst mit [scripts/verify.sh --check](scripts/verify.sh) und ausreichendem Zeitlimit. Es prüft die Formatierung ohne Änderungen und führt mit festem Lockfile (`--locked`) `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` und `cargo build --workspace` aus.
- Die Ausgabe beschränkt sich auf Ergebnisse, Fehlerauszüge und den Logpfad. Lies vollständige Logs nur in relevanten Ausschnitten. Wiederhole den Prüflauf nur nach weiteren Codeänderungen.

### Review

- Beauftrage nur bei [grossen oder riskanten Änderungen](#änderungsstufen) nach Umsetzung und Prüfungen einmal den [reviewer](.codex/agents/reviewer.toml). Er prüft Korrektheit und Architektur in einem Durchgang. Übergib Ziel, Diff-Basis, betroffene Pfade einschliesslich neuer Dateien und relevante Anforderungen.
- Prüfe die Befunde, behebe bestätigte Probleme nach Priorität und fasse den Umgang damit im Abschluss zusammen.

- **P1 – Kritisch**. Schwerwiegende Fehler, Sicherheitsprobleme oder Architekturverletzungen vor Abschluss beheben.
- **P2 – Hoch**. Konkrete Probleme mit erheblichen Folgen für Verhalten, Wartbarkeit oder Erweiterbarkeit im aktuellen Arbeitspaket beheben.
- **P3 – Mittel**. Bei begrenztem Nutzen Aufwand und Wirkung abwägen.
- **P4 – Hinweis**. Langfristiges Verbesserungspotenzial bei Bedarf dokumentieren.

## GUI-Tests

- Prüfe Verhalten, Eingaben, Zustände, Texte und messbare Geometrie bevorzugt mit `egui_kittest`. Bei reinen Textänderungen genügt das; prüfe in engen Bereichen wie der Statuszeile, ob der Text Platz hat. Bei anderen sichtbaren Änderungen prüft der Hauptagent zusätzlich einen passenden Screenshot der echten App.
- [scripts/gui-smoke-test.sh](scripts/gui-smoke-test.sh) öffnet die Einstellungen und verkleinert das Fenster. Für weitere Abläufe startet [scripts/gui-do.sh](scripts/gui-do.sh) die App, führt Eingaben nacheinander aus, wartet jeweils auf ein ruhiges Bild und erstellt Screenshots. Jeder Aufruf startet die App neu. Ein Aufruf ohne Argumente listet die Aktionen auf. Koordinaten sind Fensterpixel, mit `--norm` Werte von 0 bis 1000 relativ zur Fenstergrösse. Verwende `--norm` für Koordinaten aus Screenshots, da Vorschauen verkleinert sind und manche Modelle Bildpositionen normiert angeben. Eingaben ohne sichtbare Wirkung werden gemeldet. Verzögerte Anzeigen wie Tooltips benötigen zusätzlich `wait`.
- Beispiel für geöffnete Einstellungen und einen Ausschnitt der Kopfzeile

  ```sh
  scripts/gui-do.sh click 1180 28 shot einstellungen shot kopf:600x80+642+0
  ```

- Für eigene Skripte startet [scripts/gui-start.sh](scripts/gui-start.sh) die App unter Xvfb mit X11 und Mesa/Vulkan, führt den übergebenen Befehl aus und beendet App und Display automatisch. Ein Absturz oder Panic der App gilt als Fehler. Benötigt `xvfb-run`, `xauth`, `xdotool` und ImageMagick 7.
- [scripts/screenshot.sh](scripts/screenshot.sh) speichert Originale unter `$GUI_DIR`, gibt für gleiche Bildinhalte denselben Pfad zurück und liefert standardmässig eine Vorschau bis 960 × 720. Nutze `FULL_SIZE=1` für Details. Erfasse nur relevante Zustände und bei lokalen Änderungen passende Ausschnitte innerhalb des Fensters. Test-, Prüf- und GUI-Skripte behalten je die zehn neusten Ausgabeordner unter `target/`.
- Beauftrage den [gui_tester](.codex/agents/gui_tester.toml) nur bei einem [GUI-Umbau](#änderungsstufen), einmal nach Abschluss der Umsetzung. Übergib Abläufe, Sollzustände und Kriterien gebündelt, bei vorhandenen Screenshots deren Pfade. In OpenCode endet ein Lauf nach 25 Schritten (`steps`). Behebe Fehler und prüfe die betroffenen Zustände selbst nach. Der Skripterfolg allein bestätigt kein korrektes Layout.

## Referenzen

[egui](https://github.com/emilk/egui) · [kittest_inspector](https://github.com/rerun-io/kittest_inspector) · [ArtCraft](https://github.com/storytold/photocraft)
