# AGENTS.md

## Konvention für Coding Docs

- [AGENTS.md](AGENTS.md) enthält die Arbeitsregeln für das Repository, einschließlich Stack, Architektur und verbindlicher Prüfkommandos.
- [SPEC.md](docs/SPEC.md) definiert das abgestimmte Produktverhalten, alle fachlichen Anforderungen und die Abnahmekriterien.
- [STATUS.md](docs/STATUS.md) zeigt den aktuellen Umsetzungsstand, sowie die nächsten Schritte und Blocker.
- [DECISIONS.md](docs/DECISIONS.md) hält technische Entscheidungen, ihre Gründe und Belege sowie technische Prüfaufträge fest.

Lies vor Produktänderungen die Spezifikation und den Umsetzungsstand. Pflege jede Information an ihrer zuständigen Stelle und verlinke aus anderen Dateien direkt auf den passenden Abschnitt. Die Dokumentation soll schlank und frei von Duplikationen sein. Aktualisiere beim Abschluss die betroffenen Einträge und prüfe geänderte Verweise.

## Sprachkonvention

- Verfasse Commit-Nachrichten einschliesslich Betreff und Beschreibung immer auf Englisch.
- Verwende im Code immer englische Namen für Variablen, Funktionen und Methoden. Verfasse Codekommentare einschliesslich Dokumentationskommentaren auf Englisch.

## Ziel und Stack

- Setze den [Produktumfang](docs/SPEC.md#1-ziel-der-anwendung) nativ unter Linux um. Verwende aktuelles stabiles Rust mit Edition 2024 und Cargo. `eframe` integriert egui, wgpu und winit.
- Nutze `eframe::egui` oder eine versionsgleiche direkte Abhängigkeit. Halte X11, Wayland, AccessKit und Systemzwischenablage aktiv und verwende die passende Version von `egui_kittest`. Ergänze Abhängigkeiten sparsam und führe `Cargo.lock` im Repository mit. [Manifest](Cargo.toml) · [Toolchain](rust-toolchain.toml)

## Architektur

- Engine-first nach dem Vorbild von ArtCraft. Trenne Fachlogik, Datenmodell, Befehle und Persistenz von der GUI. Die Desktop-App verwendet die Engine, die sich ohne Fenster testen lassen muss.
- Nutze klare Typen, kleine Module und bei Bedarf Cargo-Workspaces. Vermeide unnötiges `unsafe`, globale Zustände, blockierende UI-Operationen und unnötige Abstraktionen. Unterstütze Undo/Redo, falls fachlich sinnvoll.
- Ziehe sinnvolle Schnittstellen zwischen den Modulen / Services ein, so dass Implementierungen ausgetauscht werden könnten.
- Der Abhängigkeiten-Graph zwischen den Modulen / Services sollte sauber und gerichtet sein. Falls notwendig verwende Dependency Injection, um das zu erreichen. Die Kommunikation der Module / in sich gekapselter Bestandteile sollte über Schnittstellen gekapselt werden.

## Arbeitsablauf

1. Anforderungen und Akzeptanzkriterien klären; vorhandenen Code und Dokumentation prüfen. Kritische GUI-Funktionen zuerst prototypisieren.
2. Kleine, testbare, in sich gekapselte Änderungen implementieren. Neue Funktionen und Fehlerkorrekturen mit Tests absichern.
3. Nach Änderungen `cargo fmt --all`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` und `cargo build --workspace` ausführen. Optional `cargo nextest run`, `cargo audit`, `cargo deny check`.
4. Bei UI-Änderungen die echte App starten, relevante Abläufe bedienen, Screenshots prüfen und Fehler selbstständig korrigieren. Tests wiederholen, bis Akzeptanzkriterien erfüllt sind.
5. Änderungen zur Prüfung im Arbeitsbaum belassen. Einen Commit erst erstellen, wenn der Benutzer ausdrücklich darum bittet.

## GUI-Tests

- Xvfb mit X11 und Mesa-Software-Rendering verwenden; kein physischer Bildschirm oder GPU nötig, sofern das gewählte Backend unterstützt wird. Beispiel in derselben Shell (PID beim Beenden aufräumen):
  ```sh
  export XDG_RUNTIME_DIR=$(mktemp -d)
  export DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 WGPU_BACKEND=vulkan
  Xvfb :99 -screen 0 1920x1080x24 -nolisten tcp &
  xvfb_pid=$!
  trap 'kill "$xvfb_pid" 2>/dev/null; rm -rf "$XDG_RUNTIME_DIR"' EXIT
  sleep 1
  cargo run
  ```
- Während die App läuft, in einem Terminal mit demselben `DISPLAY` (`:99`) z. B. `xdotool mousemove 400 300 click 1`, `xdotool key Return` und `magick import -window root screenshot.png` ausführen. Screenshots mit einem bildfähigen Modell auswerten. Bei wgpu-Problemen Vulkan/Lavapipe prüfen; optional Glow/OpenGL als bewusst konfigurierten Fallback testen.
- Optional bevorzugt semantisch über egui-MCP testen: kompatible `eframe`-Version mit Feature `inspection`, App mit `EGUI_INSPECTION=1` starten; `cargo install --locked --git https://github.com/rerun-io/kittest_inspector egui_mcp` (Revision fixieren) und MCP-Server in OpenCode konfigurieren. AccessKit-Baum, Eingaben und Screenshots nutzen; Inspection nur lokal in der Entwicklungs-/Testumgebung aktivieren.

## Referenzen

[egui](https://github.com/emilk/egui) · [kittest_inspector](https://github.com/rerun-io/kittest_inspector) · [ArtCraft](https://github.com/storytold/photocraft)
