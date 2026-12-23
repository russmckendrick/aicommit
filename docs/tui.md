# Terminal UI

`aic` opens a full-screen terminal UI for the commit workflow whenever it runs in an interactive terminal.

- `aic --fast` skips it for one run and uses the quick prompt flow.
- `AIC_TUI=false` makes the prompt flow the default; `aic --tui` then opens the UI on demand.

The whole workflow happens inside it: stage, write the message, commit, and push. When you quit, `aic` leaves a short summary of the commits it made (hash, branch, where they were pushed, and line counts) in your normal terminal scrollback.

The TUI is not used when stdin or stdout is not a terminal, or with `--yes`, `--dry-run`, `--amend`, `--json`, or `--quiet`.

On a CI runner plain `aic` uses the prompt flow as well, even when the runner attaches a terminal. A runner is detected from `TF_BUILD` (Azure Pipelines), `GITHUB_ACTIONS` (GitHub Actions), or the generic `CI` variable, unless the value is empty, `0`, or `false`. `aic --tui` still opens the terminal UI there.

## Commit screen

The header shows the installed version beside `aic` on every screen.

![Commit review in the Midnight theme](screens/commit.png)

- **Changes** keeps files in path order. The meter shows staged hunks against all changes, counting each untracked file as one. The totals beside it count added and removed lines in the staged patch.
- **Checkboxes** show whether a file is staged `[✓]`, partly staged `[−]` or unstaged `[ ]`. A single hunk shares its file row. Files with multiple hunks show individual rows in source order. On a partly staged file, Space stages the remaining changes. To unstage just one hunk, select its checked row.
- **Diff** shows old and new line numbers, syntax colours and changes within a line. Selecting a hunk isolates it. Selecting a partly staged file previews the remaining changes.
- **Header** shows the repository, branch, upstream status and ticket when available. The model and token count appear when space permits.
- **Commit message** starts automatically when changes are staged. The subject counter uses 72 characters as a guide. If you change staging during generation, the incomplete draft is cancelled. If a finished draft becomes outdated, press `g` to regenerate or `e` to review and save it before committing.
- **Footer** shows context-sensitive shortcuts and highlights the primary action. Committing and pushing are separate steps.

On terminals at least 100 columns wide the tree and diff sit side by side; narrower terminals stack them. Below 60×16 the TUI asks for a bigger window.

### Keys

| Key | Action |
|-----|--------|
| `↑` `↓` / `j` `k` | Move through files and hunks |
| `J` `K` / `PgUp` `PgDn` | Scroll the diff |
| `space` | Stage or unstage the selected hunk, file, or untracked file |
| `a` / `u` | Stage everything / unstage everything |
| `g` (or `r`) | Generate the message again |
| `esc` | Cancel a generation in progress |
| `e` / `tab` | Edit the message; `esc` or `tab` to finish |
| `ctrl-s` | Save the message and return to review. Press `c` separately to commit. |
| `s` | Split the staged changes into several commits |
| `c` | Commit (then push from the result screen) |
| `t` | Switch to the next theme for this session |
| `,` | Settings |
| `ctrl-k` / `:` | Command palette (type to filter, `enter` to run) |
| `?` | Show all shortcuts |
| `q` / `ctrl-c` | Quit without committing (staging changes are kept) |

Click a name to inspect it, even if it is already selected. Click its checkbox to change staging. Scroll the file list or diff with the mouse wheel. Single-action footer shortcuts are clickable. In help, use ↑ and ↓ to scroll, then Esc to close.

## Result screen

Committing (`c`) runs in the background with a progress panel, then opens a dedicated result screen:

```text
╭  Committed ─────────────────────────────────────────────────────────╮
│  a7d1032    main   +256 −102   4 files                             │
│   ✨ feat(explore): make release metadata complete                    │
│   - Replace round stickers with compact price-gun labels             │
│ ──────────────────────────────────────────────────────────────────── │
│  Push main to [ GitHub] origin?                                    │
╰──────────────────────────────────────────────────────────────────────╯
 s keep local  q quit                                    enter push
```

| Key | Action |
|-----|--------|
| `enter` / `p` | Push the branch (with several remotes, pick one with `↑` `↓` first) |
| `s` / `esc` | Skip pushing |
| `r` | After a rejected push: `git pull --rebase`, then push again |
| `enter` | Once pushed or skipped: back to the commit screen if anything is still changed, otherwise close |
| `q` | Quit |

If the remote has commits your branch doesn't, the push is rejected and the screen says so. Press `r` to rebase onto them and push again; the commit hashes shown are updated to the rebased commits. When other uncommitted changes make a rebase unsafe, the screen tells you to commit or stash them and run `git pull --rebase` yourself. Pushing is not offered when `AIC_GITPUSH=false` or the repository has no remotes.

Being behind the upstream no longer stops `aic` from starting in the terminal UI; the header shows it, and the push step handles it. The prompt flow (`--fast`) still checks before committing.

## Icons

With `AIC_ICONS=auto` (the default) the terminal UI uses Nerd Font icons whenever `AIC_REMOTE_ICON_STYLE` does, which is also its default: file-type icons in the tree, git icons for branches and commits, provider icons in brand colours in the header, and the Git host icon (GitHub, GitLab, and others) in push prompts. `auto` only uses icons that every Nerd Font has, including the copy of the symbols built into terminals such as Ghostty.

| `AIC_ICONS` | Icons |
|-------------|-------|
| `auto` (default) | Widely supported Nerd Font icons. GitHub Copilot, Azure, and Apple show their logos; OpenAI and Codex show a robot; Anthropic and Claude Code show `✻`. |
| `nerd` | Everything in `auto`, plus the real OpenAI and Claude logos. These need Nerd Fonts 3.5 or later as your terminal's font; older fonts and Ghostty's built-in symbols draw them as `�`. |
| `unicode` | Plain symbols that work in any font. |

To check whether your terminal can draw the OpenAI and Claude logos, run `printf '\uec81  \uec82\n'`. If you see two logos rather than `�`, `AIC_ICONS=nerd` will work. Ollama and Groq have no Nerd Font logo and always use a generic icon in their brand colour.

## Settings screen

![Settings with field guidance and a theme preview](screens/settings.png)

Click a field or scroll to select it. Wide terminals show help alongside the list and a colour preview when space permits.

Press `,` (or choose **Settings** in the command palette) to change your configuration without leaving the UI. Changes are saved to `~/.aicommit` as soon as you make them, using the same validation as `aic config set`.

| Group | Settings |
|-------|----------|
| AI provider | Provider, model, API key, API URL |
| Messages | GitMoji prefix, body bullets, one line only, omit scope, match repo style, language |
| Workflow | Offer to push, open this UI by default |
| Appearance | Theme, icons |

| Key | Action |
|-----|--------|
| `↑` `↓` / `j` `k` | Select a setting |
| `enter` / `space` | Toggle an on/off setting, or edit a text setting |
| `←` `→` / `h` `l` | Choose a provider, model, theme, or icon set |
| `enter` on Model | Type any model ID |
| `⌫` | Clear a text setting back to its default |
| `esc` / `,` | Back to the commit |

Changing the provider resets the model to that provider's default. The model list combines `aic`'s suggestions with chat models from `aic models --refresh`. API keys are masked. If an `AIC_*` environment variable is set for a key, the screen says so, because the environment wins over the config file.

### First run

If the configured provider needs an API key and none is set, `aic` opens straight onto the settings screen with a short welcome, the API key field selected. Add a key (or switch to a local provider such as `ollama` or `claude-code`), press `esc`, and `aic` starts writing your message. `q` quits.

## Split screen

Press `s` with at least two staged hunks. Each proposed commit appears in a list with its subject and hunks. The diff follows your selection. The bottom panel shows the selected message and why the changes belong together. Empty groups are skipped.

![Split review with a shared diff](screens/split.png)

`same file` marks a file whose hunks go to more than one commit.

| Key | Action |
|-----|--------|
| `↑` `↓` / `j` `k` | Select a hunk |
| `tab` `shift-tab` / `h` `l` | Move between commits |
| `←` `→` / `H` `L` | Move the selected hunk to the previous or next commit; moving right past the last commit creates a new one |
| drag | Drag a hunk to another group with the mouse |
| `J` `K` / `PgUp` `PgDn` | Scroll the selected diff |
| `n` | Add an empty commit (up to 6) |
| `m` | Merge the selected commit into its neighbour |
| `r` | Rewrite the selected commit's message |
| `e` | Edit the selected commit's message; `esc` saves |
| `enter` | Create all commits |
| `esc` | Go back to a single commit |

Generated messages refresh automatically after you move hunks. A manually edited message is preserved and marked for review when its group changes. Press `e` and save with Esc to confirm it, or press `r` to replace it. Commits are created the same way as the prompt-based split flow: from an index snapshot, never touching the working tree (see [Usage](usage.md#interactive-diff-splitting)).

## Themes and colour

The TUI uses the same palettes as `aic map`. `AIC_THEME=auto` (the default) picks `midnight` or `github-light` from the terminal background; set any theme name to pin one, or press `t` to cycle through them for the current session.

The TUI paints the theme background and panels. It uses 24-bit colour when the terminal advertises it (`COLORTERM=truecolor`, iTerm2, WezTerm, Ghostty, VS Code). Otherwise it falls back to the nearest 256-colour values.

See [Icons](#icons) for Nerd Font icons.

## Syntax highlighting

Diffs are highlighted with a small built-in highlighter: keywords, strings, comments, type names, and function calls for Rust, C-like languages (JavaScript, TypeScript, Go, C, Java, Swift, and others), Python, Ruby, shell, and TOML/YAML. Other files are shown with diff colours only.
