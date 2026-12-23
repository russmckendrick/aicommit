# Documentation

This folder is the detailed documentation entry point for `aic`, the Rust CLI for generating Git commit messages, PR drafts, and reviews with AI.

## Start Here

- [Installation](installation.md): install `aic` with Homebrew, WinGet, direct binaries, or from source.
- [Usage](usage.md): run the commit-message workflow and pass Git flags through.
- [Configuration](configuration.md): set provider, model, prompt, token, hook, and output behavior.
- [Providers](providers.md): choose between OpenAI, Azure OpenAI, Anthropic, Groq, Ollama, Claude Code, Codex, GitHub Copilot CLI, and Apple Foundation Models.
- [Terminal UI](tui.md): the interactive `aic --tui` screens, key bindings, and themes.
- [Demo tapes](tapes/README.md): `vhs` scripts that record the terminal UI demos.
- [Automation](automation.md): use `--json` and `--quiet` from scripts, CI, and coding agents.
- [Hooks](hooks.md): install or remove the Git `prepare-commit-msg` hook.
- [Visualization](map.md): generate SVG treemaps, timelines, heatmaps, and activity graphs.
- [Architecture](architecture.md): understand the Rust modules and data flow.
- [Testing](testing.md): run the verification suite.
- [Roadmap](roadmap.md): see deferred v1 items.
- [Plan - 0.1.0](plans/0.1.0.md): the plan behind 0.1.0, with what shipped and what is still open.
- [Interactive TUI concept](plans/mockups/refresh.html) — open locally in a browser to try the proposed staging, split and push screens with sample data.
- [Release Notes - Unreleased](releases/unreleased.md): upcoming changes not yet shipped in a tagged release.
- [Release Notes - 1.0.0](releases/1.0.0.md): latest release notes.
- [Release Notes - 0.1.2](releases/0.1.2.md): previous release notes.
- [Release Notes - 0.1.1](releases/0.1.1.md): previous release notes.
- [Release Notes - 0.1.0](releases/0.1.0.md): previous release notes.
- [Release Notes - 0.0.10](releases/0.0.10.md): previous release notes.
- [Release Notes - 0.0.9](releases/0.0.9.md): previous release notes.
- [Release Notes - 0.0.8](releases/0.0.8.md): previous release notes.
- [Release Notes - 0.0.7](releases/0.0.7.md): previous release notes.
- [Release Notes - 0.0.6](releases/0.0.6.md): previous release notes.
- [Release Notes - 0.0.5](releases/0.0.5.md): previous release notes.
- [Release Notes - 0.0.4](releases/0.0.4.md): previous release notes.
- [Release Notes - 0.0.3](releases/0.0.3.md): previous release notes.
- [Release Notes - 0.0.2](releases/0.0.2.md): previous release notes.
- [Release Notes - 0.0.1](releases/0.0.1.md): initial release notes.

## Workflow Map

```mermaid
flowchart TD
    A["Install aic"] --> B["Run aic setup"]
    B --> C{"Which command?"}
    C -->|aic| D["Stage files with git add (optional)"]
    C -->|aic map| MAP["Choose visualization"]
    C -->|aic review| REV["AI diff review"]
    C -->|aic log| LOG["Rewrite commit messages"]
    C -->|aic pr| PR["Draft PR title + description"]
    MAP --> TREE["aic map tree"]
    MAP --> HIST["aic map history"]
    MAP --> HEAT["aic map heat"]
    MAP --> ACT["aic map activity"]
    TREE --> SVG["SVG output"]
    HIST --> SVG
    HEAT --> SVG
    ACT --> SVG
    D --> STAGE{"Anything staged?"}
    STAGE -->|No| PICK["Stage all, choose files, or cancel"]
    STAGE -->|Yes| SPLIT{"Split into multiple commits?"}
    PICK --> SPLIT
    SPLIT -->|No| E["Review generated message"]
    SPLIT -->|Yes| SG["Preview split groups + messages"]
    SG --> GC["Create grouped commits"]
    E --> DRY{"--dry-run?"}
    DRY -->|Yes| PRINT["Print message and exit"]
    DRY -->|No| F{"Accept message?"}
    F -->|Yes| G["Create commit"]
    F -->|No| H["Regenerate, edit, or abort"]
    G --> I{"Push enabled?"}
    I -->|Yes| J["git push"]
    I -->|No| K["Done"]
    GC --> I
    AMEND["Run aic --amend"] --> E
```
