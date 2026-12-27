# AGENTS.md

## Documentation

- Before making product changes, check the open items and acceptance checks in [STATUS.md](docs/STATUS.md), the relevant product requirements in [SPEC.md](docs/SPEC.md) and the associated tests, either yourself or through [requirements research](#delegation). Use headings, references and targeted searches. Read further sources in excerpts, widen the context when dependencies are unclear, and reread unchanged content only when needed.
- Exclude `docs/archive/` from searches and routine checks (`rg -g '!docs/archive/**'`). Read only the archive sections you need, and only for an archive task or a historical question that cannot be resolved otherwise.
- As the main agent, update affected documents yourself, and only when requirements, usage, long-term decisions or open items change. The role file of the [documentation_maintainer](.codex/agents/documentation_maintainer.toml) defines where content belongs and how to condense it. Assign this role only for extensive documentation work across several documents, once at the end, providing the goal, diff base, decisions and check results.
- [scripts/check-docs.sh](scripts/check-docs.sh) checks local Markdown links and section anchors in README.md, AGENTS.md and `docs/*.md` (excluding the archive). Use it after changing documents, headings or linked files. Individual files can be passed as arguments.

## Language Conventions

- The UI is in German. Support for additional UI languages is unnecessary.
- All documentation under `docs/` is in German.
- Always write commit messages, including subject and body, in English.
- Always use English names for variables, functions and methods in code. Write code comments, including documentation comments, in English.

## Goal and Stack

- Implement the [product scope](docs/SPEC.md#1-ziel-der-anwendung) natively on Linux. Use current stable Rust with Edition 2024 and Cargo. `eframe` integrates egui, wgpu and winit.
- Use `eframe::egui` or a direct dependency of the same version. Keep X11, Wayland, AccessKit and the system clipboard enabled, and use the matching version of `egui_kittest`. Add dependencies sparingly and keep `Cargo.lock` in the repository. [Manifest](Cargo.toml) · [Toolchain](rust-toolchain.toml)

## Architecture

- Engine-first, modelled on ArtCraft. Separate domain logic, data model, commands and persistence from the GUI. The desktop app uses the engine, which must be testable without a window.
- Use clear types, small modules and, where needed, Cargo workspaces. Avoid unnecessary `unsafe`, global state, blocking UI operations and unnecessary abstractions. Support undo/redo where it makes sense for the domain.
- Encapsulate communication between modules, components and services behind clear interfaces that allow interchangeable implementations. Only value objects are exchanged as data across these interfaces.
- Keep the dependency graph directed and free of cycles. Use dependency injection where needed and wire up the implementations at the application's entry point.
- Keep domain extensions as local as possible. Group related rules and data, separate responsibilities that change independently, and keep public interfaces small. Domain logic should be testable without network or GUI.
- Give every piece of mutable state a single, clear owner. Make valid state transitions and errors visible through types. For background work, account for cancellation, late results and the release of resources.
- Prefer the simplest viable solution. Avoid maintaining domain rules in more than one place. Introduce additional abstractions only when they bring a concrete benefit, and improve the structure incrementally.

## Workflow

1. Clarify requirements and acceptance criteria; review existing code and documentation. Prototype critical GUI features first.
2. Implement small, testable, self-contained changes. Cover new features and bug fixes with tests.
3. Choose the scope of checks according to the [change level](#change-levels), run `cargo fmt --all` and start the [checks](#running-tests) yourself. Optionally run `cargo nextest run`, `cargo audit`, `cargo deny check`.
4. Perform the [functional acceptance](#functional-acceptance) yourself. Fix confirmed bugs, then repeat only the affected checks.
5. Leave changes in the working tree for review. Create a commit only when the user explicitly asks for one.

Finish with a brief report on the outcome, checks, relevant decisions, review findings and open items. Avoid full logs and repetition.

### Change Levels

The main agent works alone by default. When in doubt, choose the lower level, except for concurrency, persistence, networking or privacy.

| Level | Examples | Checks | Subagents for checking |
|---|---|---|---|
| Small | Text, colours, spacing, local fixes | targeted test, `scripts/verify.sh --check` once | none |
| Normal | Feature within the existing structure | new tests, `scripts/verify.sh --check` once, your own screenshot for visible changes | none |
| Large or risky | New or moved module boundaries, substantial changes to concurrency, persistence, networking or privacy | same as Normal | [reviewer](#review) once |
| GUI overhaul | New layout, new views or interaction flows | same as Normal | [gui_tester](#gui-tests) once |

- If the last two levels both apply, follow both. Changes solely to documentation or agent configuration do not require Cargo checks.
- Start each checking role at most once per task. The main agent verifies fixes for its findings itself with targeted tests. A further pass takes place only at the user's request.

### Delegation

- The main agent is responsible for planning, architecture, interfaces, integration and completion. It implements features and bug fixes itself. The only exception for delegated changes to product code is [mechanical refactoring](#mechanical-refactoring).
- Delegate only when a task clearly meets the role's criteria and the handover takes less effort than doing it yourself. Start roles with their own context and without conversation history (in Codex `fork_turns="none"`). Bundle related questions, reuse the same agent for suitable follow-up tasks, and work on independent tasks in parallel where possible. Pass on only the necessary context.
- For handovers and reviews, [scripts/review-diff.sh](scripts/review-diff.sh) writes the full diff against an optionally specified base (default `HEAD`), including untracked files that are not ignored, to `target/review.patch` and prints statistics along with a list of the untracked files.
- Use the full role name when starting a subagent; in Codex, pass it as `task_name`, for example `code_researcher`. If you start the same role several times in the same context, add a unique suffix if needed, for example `code_researcher_2`.
- Keep the description and instructions of each role identical in [.codex/agents](.codex/agents) and [.opencode/agents](.opencode/agents), and check metadata, role references, prompts and available OpenCode models with [scripts/check-agents.sh](scripts/check-agents.sh).
- [.opencode/opencode.json](.opencode/opencode.json) disables the built-in `explore` agent because the [code_researcher](.codex/agents/code_researcher.toml) handles its task with a cheaper model.
- If a role or the ability to delegate is unavailable, the main agent takes on the task itself. Do not start general-purpose agents as a substitute.
- When requirements are extensive or scattered, assign the [requirements_researcher](.codex/agents/requirements_researcher.toml), specifying the goal and scope. Resolve contradictions and decide on the interpretation yourself.

### Code Research

- Delegate extensive or open-ended research into source code, library APIs and Git history to the [code_researcher](.codex/agents/code_researcher.toml).
- Use the locations reported by both research roles. Read the decisive passages yourself and avoid duplicate searches. Do narrowly scoped research yourself if the handover would take more effort.

### Bug Analysis

- For unclear, intermittent or cross-module bugs, assign the [bug_investigator](.codex/agents/bug_investigator.toml), providing the symptom, expected behaviour, known steps, log paths and suspicious diff base. Fix obvious bugs directly.
- Check the chain of evidence, implement the fix yourself and cover it with a regression test.

### Mechanical Refactoring

- Delegate extensive, clearly specified transformations without behavioural changes to the [refactoring_worker](.codex/agents/refactoring_worker.toml), such as renames, moving unchanged functions, or adjusting imports and call sites.
- Define the target state, affected symbols and permitted files. Do not assign files that are being edited in parallel. Handle unclear cases yourself and, before the verification run, check the diff for completeness and unchanged behaviour. The agent checks that the code compiles with [scripts/check.sh](scripts/check.sh).

### Writing Tests

- Delegate clearly delimited testing tasks to the [test_writer](.codex/agents/test_writer.toml). Specify interfaces, expected behaviour, and the permitted test-only files and test data. Do not assign files that are being edited in parallel. The agent runs its own tests selectively with [scripts/test.sh](scripts/test.sh).
- Review the changes before integrating them. The main agent itself handles tests in files containing product code and any necessary product changes.

### Functional Acceptance

- Derive the acceptance checks from the task and product requirements. Record outstanding evidence exclusively under [Offene Abnahmen](docs/STATUS.md#offene-abnahmen) (open acceptance checks). Even after test-only changes, check which evidence is still missing. Remove completed items after successful manual acceptance or automated coverage.
- When changing [route binding](docs/SPEC.md#141-adressen-und-routenbindung), repeat the check of actual network and DNS access on Linux with real services and during their outage. When changing [external links](docs/SPEC.md#15-datenschutz), check the handover to the system browser after approval and after cancellation.

### Running Tests

- For a quick compile check during development, the main agent uses [scripts/check.sh](scripts/check.sh). It runs `cargo check --workspace --locked --all-targets`, shows only the relevant excerpts on errors and gives the log path. It complements the targeted tests and the full verification run but does not replace them.
- It runs targeted individual tests with [scripts/test.sh](scripts/test.sh), for example `scripts/test.sh graph_search` or `scripts/test.sh --test analysis`. The script shows only failures and totals, and fails if no test was run.
- It starts the full verification run itself at the end with [scripts/verify.sh --check](scripts/verify.sh) and a sufficient timeout. The script checks formatting without making changes and, with a fixed lockfile (`--locked`), runs `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` and `cargo build --workspace`.
- Output is limited to results, error excerpts and the log path. Read only relevant excerpts of full logs. Repeat the verification run only after further code changes.

### Review

- Only for [large or risky changes](#change-levels), assign the [reviewer](.codex/agents/reviewer.toml) once after implementation and checks. It reviews correctness and architecture in a single pass. Provide the goal, diff base, affected paths including new files, and relevant requirements.
- Check the findings, fix confirmed problems by priority and summarise how they were handled in the final report.

- **P1 – Critical**. Fix serious bugs, security problems or architecture violations before completion.
- **P2 – High**. Fix concrete problems with significant consequences for behaviour, maintainability or extensibility in the current work package.
- **P3 – Medium**. Weigh effort against impact when the benefit is limited.
- **P4 – Note**. Document long-term potential for improvement where needed.

## GUI Tests

- Prefer `egui_kittest` for checking behaviour, input, states, text and measurable geometry. This is sufficient for text-only changes; in tight areas such as the status bar, check that the text fits. For other visible changes, the main agent also checks a suitable screenshot of the real app.
- [scripts/gui-smoke-test.sh](scripts/gui-smoke-test.sh) opens the settings and shrinks the window. For other flows, [scripts/gui-do.sh](scripts/gui-do.sh) starts the app, performs inputs one after another, waits for a stable image each time and takes screenshots. Each call restarts the app. A call without arguments lists the actions. Coordinates are window pixels or, with `--norm`, values from 0 to 1000 relative to the window size. Use `--norm` for coordinates taken from screenshots, since previews are scaled down and some models give image positions in normalised form. Inputs without a visible effect are reported. Delayed elements such as tooltips additionally require `wait`.
- Example for opened settings and a crop of the header

  ```sh
  scripts/gui-do.sh click 1180 28 shot settings shot header:600x80+642+0
  ```

- For custom scripts, [scripts/gui-start.sh](scripts/gui-start.sh) starts the app under Xvfb with X11 and Mesa/Vulkan, runs the given command and shuts down the app and display automatically. A crash or panic of the app counts as a failure. Requires `xvfb-run`, `xauth`, `xdotool` and ImageMagick 7.
- [scripts/screenshot.sh](scripts/screenshot.sh) saves originals under `$GUI_DIR`, returns the same path for identical image content and by default provides a preview of up to 960 × 720. Use `FULL_SIZE=1` for details. Capture only relevant states and, for local changes, suitable crops within the window. Test, verification and GUI scripts each keep the ten most recent output directories under `target/`.
- Assign the [gui_tester](.codex/agents/gui_tester.toml) only for a [GUI overhaul](#change-levels), once after implementation is complete. Provide flows, expected states and criteria together, along with the paths of any existing screenshots. In OpenCode, a run ends after 25 steps (`steps`). Fix bugs and recheck the affected states yourself. A successful script run alone does not confirm a correct layout.

## References

[egui](https://github.com/emilk/egui) · [kittest_inspector](https://github.com/rerun-io/kittest_inspector) · [ArtCraft](https://github.com/storytold/photocraft)
