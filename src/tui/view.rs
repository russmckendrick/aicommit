//! Rendering for the TUI screens. Every frame also records hit-test
//! rectangles in `app.hits` so mouse clicks map back to rows and cards.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
};

use super::{
    app::{
        Action, App, DoneState, FileMarker, Focus, Gen, Hit, PushState, RowKind, Screen,
        SplitStatus,
    },
    highlight::{hunk_lines, hunk_stats},
    icons::{Icons, provider as provider_icon},
    theme::Palette,
};

pub const MIN_WIDTH: u16 = 60;
pub const MIN_HEIGHT: u16 = 16;
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn spinner(app: &App) -> &'static str {
    SPINNER[(app.started.elapsed().as_millis() / 80) as usize % SPINNER.len()]
}

fn block<'a>(palette: &Palette, title: impl Into<Line<'a>>, focused: bool) -> Block<'a> {
    Block::default()
        .style(Style::default().fg(palette.fg).bg(palette.surface))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if focused {
            palette.accent
        } else {
            palette.border
        }))
        .title(title)
        .padding(ratatui::widgets::Padding::horizontal(1))
}

/// Indeterminate "shimmer" bar: a bright segment sweeping across.
fn shimmer(app: &App, width: usize) -> Vec<Span<'static>> {
    let palette = &app.palette;
    let period = (width + 8) as u128;
    let head = (app.started.elapsed().as_millis() / 45 % period) as isize - 4;
    (0..width)
        .map(|i| {
            let distance = (i as isize - head).abs();
            let color = if distance <= 3 {
                palette.accent
            } else {
                palette.border
            };
            Span::styled("━", Style::default().fg(color))
        })
        .collect()
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().fg(app.palette.fg).bg(app.palette.bg)),
        area,
    );
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        draw_too_small(frame, app, area);
        return;
    }

    let bar_height = if area.height >= 28 { 3 } else { 1 };
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(bar_height),
        Constraint::Min(8),
        Constraint::Length(bar_height),
    ])
    .areas(area);
    for bar in [header, footer] {
        frame.render_widget(
            Block::default().style(Style::default().bg(app.palette.surface)),
            bar,
        );
    }
    let header = header.inner(Margin::new(1, bar_height / 2));
    let footer = footer.inner(Margin::new(1, bar_height / 2));

    draw_header(frame, app, header);
    match app.screen {
        Screen::Commit => draw_commit(frame, app, body),
        Screen::Split => draw_split(frame, app, body),
        Screen::Settings => draw_settings(frame, app, body),
        Screen::Done => draw_done(frame, app, body),
    }
    draw_footer(frame, app, footer);
    if app.committing.is_some() {
        draw_committing(frame, app, body);
    }

    if let Some((message, error, at)) = &app.toast {
        draw_toast(frame, &app.palette, body, message, *error, at.elapsed());
    }
    if app.palette_overlay.is_some() {
        draw_palette(frame, app, area);
    }
    if app.help {
        draw_help(frame, app, area);
    }
}

fn draw_too_small(frame: &mut Frame, app: &App, area: Rect) {
    let palette = &app.palette;
    let text = vec![
        Line::styled(
            concat!("❯❯· aic v", env!("CARGO_PKG_VERSION")),
            Style::default().fg(palette.accent),
        ),
        Line::from(""),
        Line::styled(
            "Terminal too small",
            Style::default().fg(palette.fg).add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            format!(
                "Need {MIN_WIDTH}×{MIN_HEIGHT}, have {}×{}",
                area.width, area.height
            ),
            Style::default().fg(palette.muted),
        ),
    ];
    let height = text.len() as u16;
    let y = area.y + area.height.saturating_sub(height) / 2;
    frame.render_widget(
        Paragraph::new(text).alignment(Alignment::Center),
        Rect::new(area.x, y, area.width, height.min(area.height)),
    );
}

fn icons(app: &App) -> Icons {
    Icons::from_config(&app.input.config.icons, &app.input.config.remote_icon_style)
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let palette = &app.palette;
    let icons = icons(app);
    let dot = Span::styled(" · ", Style::default().fg(palette.faint));
    let mut left = vec![
        Span::styled("❯", Style::default().fg(palette.string)),
        Span::styled("❯", Style::default().fg(palette.accent)),
        Span::styled("·", Style::default().fg(palette.keyword)),
        Span::styled(
            " aic",
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            concat!(" v", env!("CARGO_PKG_VERSION")),
            Style::default().fg(palette.muted),
        ),
        dot.clone(),
        Span::styled(
            match app.screen {
                Screen::Commit => truncate_right(&app.repo, 18),
                Screen::Split => format!("{} split", icons.split()),
                Screen::Settings => format!("{} settings", icons.settings()),
                Screen::Done => format!("{} committed", icons.check()),
            },
            Style::default().fg(palette.fg),
        ),
    ];
    if let Some(branch) = &app.branch {
        left.push(dot.clone());
        left.push(Span::styled(
            format!(
                "{} {}",
                icons.branch(),
                truncate_right(branch, (area.width as usize / 3).max(16))
            ),
            Style::default().fg(palette.accent),
        ));
        if let Some(sync) = &app.sync {
            let upstream = sync.upstream_ref.clone().unwrap_or_default();
            match sync.state {
                crate::git::GitSyncState::AheadOnly => left.push(Span::styled(
                    format!(" ↑{}", sync.ahead),
                    Style::default().fg(palette.muted),
                )),
                crate::git::GitSyncState::BehindOnly => left.push(Span::styled(
                    format!(" ↓{} behind {upstream}", sync.behind),
                    Style::default().fg(palette.warn),
                )),
                crate::git::GitSyncState::Diverged => left.push(Span::styled(
                    format!(" ↑{} ↓{} diverged from {upstream}", sync.ahead, sync.behind),
                    Style::default().fg(palette.warn),
                )),
                crate::git::GitSyncState::UpToDate => {
                    left.push(Span::styled(" ✓", Style::default().fg(palette.faint)))
                }
                crate::git::GitSyncState::NoUpstream => {}
            }
        }
    }
    if let Some(ticket) = &app.ticket {
        left.push(dot.clone());
        left.push(Span::styled("ticket ", Style::default().fg(palette.muted)));
        left.push(Span::styled(
            ticket.clone(),
            Style::default().fg(palette.fg),
        ));
    }

    let right = match (&app.screen, &app.split) {
        (Screen::Split, Some(split)) => {
            let hunks = split.staged.hunk_ids().len();
            let groups = split.groups.iter().filter(|g| !g.hunks.is_empty()).count();
            Line::styled(
                format!(
                    "{hunks} hunks · {} files → {groups} commits",
                    split.staged.files.len()
                ),
                Style::default().fg(palette.muted),
            )
        }
        _ => {
            let config = &app.input.config;
            let (name, glyph, brand) = provider_icon(icons, &config.ai_provider);
            let tokens = if app.prompt_tokens >= 1000 {
                format!("{:.1}k tok", app.prompt_tokens as f64 / 1000.0)
            } else {
                format!("{} tok", app.prompt_tokens)
            };
            let model = if config.model == "default" {
                String::new()
            } else {
                format!(" {}", config.model)
            };
            Line::from(vec![
                Span::styled(format!("{glyph} "), Style::default().fg(brand)),
                Span::styled(
                    name,
                    Style::default().fg(palette.fg).add_modifier(Modifier::BOLD),
                ),
                Span::styled(model, Style::default().fg(palette.muted)),
                Span::styled(" · ", Style::default().fg(palette.faint)),
                Span::styled(tokens, Style::default().fg(palette.faint)),
            ])
        }
    };
    let left = Line::from(left);
    let show_right = left.width() + right.width() + 2 <= area.width as usize;
    frame.render_widget(Paragraph::new(left), area);
    if show_right {
        frame.render_widget(Paragraph::new(right).alignment(Alignment::Right), area);
    }
}

fn hints_for(app: &App) -> Vec<(&'static str, &'static str)> {
    if app.committing.is_some() {
        return vec![("…", "committing")];
    }
    if let Some(done) = &app.done
        && app.screen == Screen::Done
    {
        return match &done.push {
            PushState::Offer if done.targets.len() > 1 => {
                vec![
                    ("↑↓", "remote"),
                    ("enter", "push"),
                    ("s", "keep local"),
                    ("q", "quit"),
                ]
            }
            PushState::Offer => vec![("enter", "push"), ("s", "keep local"), ("q", "quit")],
            PushState::Running { .. } => vec![("…", "pushing")],
            PushState::Rejected {
                can_rebase: true, ..
            } => vec![
                ("r", "pull --rebase and push"),
                ("s", "keep local"),
                ("q", "quit"),
            ],
            PushState::Rejected { .. } => vec![("s", "keep local"), ("q", "quit")],
            PushState::Failed(_) if !done.targets.is_empty() => {
                vec![("p", "try again"), ("enter", "continue"), ("q", "quit")]
            }
            _ => vec![("enter", "continue"), ("q", "quit")],
        };
    }
    if let Some(settings) = &app.settings
        && app.screen == Screen::Settings
    {
        if settings.editing.is_some() {
            return vec![("enter", "save"), ("esc", "cancel")];
        }
        let field = settings.field();
        let mut hints = vec![("↑↓", "select")];
        match field.kind {
            super::settings::FieldKind::Bool => hints.push(("enter", "toggle")),
            super::settings::FieldKind::Choice if field.key == "AIC_MODEL" => {
                hints.extend([("←→", "choose"), ("enter", "type a model")])
            }
            super::settings::FieldKind::Choice => hints.push(("←→", "choose")),
            _ => hints.extend([("enter", "edit"), ("⌫", "clear")]),
        }
        hints.extend([("?", "help"), ("esc", "done")]);
        if settings.first_run {
            hints.push(("q", "quit"));
        }
        return hints;
    }
    if let Some(split) = &app.split
        && app.screen == Screen::Split
    {
        if split.editing.is_some() {
            return vec![("esc", "save message")];
        }
        return match split.status {
            SplitStatus::Ready => {
                let mut hints = vec![
                    ("↑↓", "select"),
                    ("tab", "group"),
                    ("←→", "move hunk"),
                    ("e", "edit"),
                    ("esc", "back"),
                    ("?", "help"),
                    ("n", "new group"),
                    ("m", "merge"),
                    ("r", "regen message"),
                ];
                if split
                    .groups
                    .iter()
                    .filter(|g| !g.hunks.is_empty())
                    .all(|g| !g.generating && !g.stale && !g.message.trim().is_empty())
                {
                    hints.push(("enter", "commit all"));
                } else if split
                    .groups
                    .get(split.col)
                    .is_some_and(|g| g.stale && g.manual)
                {
                    hints.retain(|(key, _)| *key != "r");
                    hints.insert(0, ("r", "Rewrite"));
                }
                hints
            }
            _ => vec![("esc", "back")],
        };
    }
    if app.focus == Focus::Message {
        return vec![("esc", "finish editing"), ("ctrl-s", "save message")];
    }
    let mut hints = Vec::new();
    if let Some(row) = app.selected_row() {
        let label = match row {
            RowKind::Hunk { staged: true, .. } => "Unstage hunk",
            RowKind::Hunk { .. } => "Stage hunk",
            RowKind::File { staged: true, .. } => "Unstage file",
            RowKind::File {
                marker: FileMarker::Partial,
                ..
            } => "Stage rest",
            _ => "Stage file",
        };
        hints.push(("space", label));
    }
    if app.is_generating() {
        hints.push(("esc", "Cancel"));
    } else if !app.staged_files.is_empty() {
        hints.push(("e", "Edit"));
        hints.push((
            "g",
            if app.message.is_empty() {
                "Generate"
            } else {
                "Regenerate"
            },
        ));
        if app
            .staged
            .files
            .iter()
            .filter(|f| app.staged_files.contains(&f.path))
            .map(|f| f.hunks.len().max(1))
            .sum::<usize>()
            >= 2
        {
            hints.push(("s", "Split"));
        }
        if !app.message.is_empty() && !app.message_stale {
            hints.push(("c", "Commit"));
        }
    } else if !app.rows.is_empty() {
        hints.push(("a", "Stage all"));
    }
    hints.extend([
        ("?", "Help"),
        ("↑↓", "Select"),
        (",", "Settings"),
        ("^k", "Palette"),
        ("q", "Quit"),
    ]);
    hints
}

fn shortcut(key: &str) -> Option<Hit> {
    let code = match key {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "space" => KeyCode::Char(' '),
        "tab" => KeyCode::Tab,
        "⌫" => KeyCode::Backspace,
        "^k" => return Some(Hit::Shortcut(KeyCode::Char('k'), KeyModifiers::CONTROL)),
        "ctrl-s" => return Some(Hit::Shortcut(KeyCode::Char('s'), KeyModifiers::CONTROL)),
        _ if key.len() == 1 => KeyCode::Char(key.chars().next()?),
        _ => return None,
    };
    Some(Hit::Shortcut(code, KeyModifiers::NONE))
}

fn draw_footer(frame: &mut Frame, app: &mut App, area: Rect) {
    let p = &app.palette;
    let mut hints = hints_for(app);
    let primary = match app.screen {
        Screen::Commit if app.focus == Focus::Message => "ctrl-s",
        Screen::Commit if app.is_generating() => "esc",
        Screen::Commit if app.staged_files.is_empty() => "a",
        Screen::Commit if app.message_stale || app.message.is_empty() => "g",
        Screen::Commit => "c",
        Screen::Split
            if app.split.as_ref().is_some_and(|s| {
                s.editing.is_some() || !matches!(s.status, SplitStatus::Ready)
            }) =>
        {
            "esc"
        }
        Screen::Done
            if app
                .done
                .as_ref()
                .is_some_and(|d| matches!(d.push, PushState::Rejected { .. })) =>
        {
            "s"
        }
        Screen::Settings if app.settings.as_ref().is_some_and(|s| s.editing.is_none()) => "esc",
        _ => "enter",
    };
    let mut limit = area.width;
    if let Some(index) = hints.iter().position(|(key, _)| *key == primary) {
        let (key, label) = hints.remove(index);
        let text = if key == "c" {
            let n = app.staged.files.len();
            format!(" c  Commit {n} file{} ", if n == 1 { "" } else { "s" })
        } else {
            format!(" {key}  {label} ")
        };
        let width = unicode_width(&text) as u16;
        limit = limit.saturating_sub(width);
        let rect = Rect::new(area.x + limit, area.y, width, 1);
        frame.render_widget(
            Line::styled(
                text,
                Style::default()
                    .fg(p.bg)
                    .bg(p.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            rect,
        );
        if let Some(hit) = shortcut(key) {
            app.hits.push((rect, hit));
        }
    }
    let mut x = 0;
    for (key, label) in hints {
        let line = Line::from(vec![
            Span::styled(
                format!(" {key} "),
                Style::default().fg(p.bright).bg(p.key_bg),
            ),
            Span::styled(format!(" {label} "), Style::default().fg(p.fg)),
        ]);
        let w = line.width() as u16;
        if x + w > limit {
            continue;
        }
        let rect = Rect::new(area.x + x, area.y, w, 1);
        frame.render_widget(line, rect);
        if let Some(hit) = shortcut(key) {
            app.hits.push((rect, hit));
        }
        x += w;
    }
}

fn draw_commit(frame: &mut Frame, app: &mut App, area: Rect) {
    let message_height = message_height(app, area.height);
    let [top, message] =
        Layout::vertical([Constraint::Min(5), Constraint::Length(message_height)]).areas(area);
    let (tree, diff) = if area.width >= 100 {
        let tree_width = (area.width / 3).clamp(32, 48);
        let [tree, diff] =
            Layout::horizontal([Constraint::Length(tree_width), Constraint::Min(20)]).areas(top);
        (tree, diff)
    } else {
        let [tree, diff] =
            Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(top);
        (tree, diff)
    };
    draw_tree(frame, app, tree);
    draw_diff(frame, app, diff);
    draw_message(frame, app, message);
}

fn message_height(app: &App, available: u16) -> u16 {
    let lines = app.message.lines().len() as u16;
    (lines + 2).clamp(5, (available / 3).max(5))
}

fn draw_tree(frame: &mut Frame, app: &mut App, area: Rect) {
    let palette = app.palette.clone();
    let mut inner = area.inner(Margin::new(1, 0));
    let mut staged = 0;
    let mut total = 0;
    let (mut add, mut del) = (0, 0);
    for row in &app.rows {
        match row {
            RowKind::File {
                single: Some(stats),
                staged: included,
                ..
            }
            | RowKind::Hunk {
                staged: included,
                stats,
                ..
            } => {
                total += 1;
                if *included {
                    staged += 1;
                    add += stats.0;
                    del += stats.1;
                }
            }
            RowKind::Untracked { .. } => total += 1,
            _ => {}
        }
    }
    let n = app.staged.files.len();
    let title = Line::styled(
        "Changes",
        Style::default()
            .fg(palette.accent)
            .add_modifier(Modifier::BOLD),
    );
    let summary = Line::styled(
        format!("{n} file{} staged", if n == 1 { "" } else { "s" }),
        Style::default().fg(palette.muted),
    )
    .right_aligned();
    frame.render_widget(summary, inner);
    frame.render_widget(title, Rect::new(inner.x, inner.y, 7, 1));
    inner.y += 1;
    inner.height = inner.height.saturating_sub(1);
    if inner.height >= 4 {
        let mut meter = vec![
            Span::styled(
                format!(" {staged}/{total} hunks "),
                Style::default().fg(palette.muted),
            ),
            Span::styled(format!("+{add} "), Style::default().fg(palette.add)),
            Span::styled(format!("−{del}"), Style::default().fg(palette.del)),
        ];
        let width = (inner.width as usize).saturating_sub(meter.iter().map(Span::width).sum());
        let filled = width * staged / total.max(1);
        meter.insert(
            0,
            Span::styled(
                "━".repeat(width - filled),
                Style::default().fg(palette.border),
            ),
        );
        meter.insert(
            0,
            Span::styled("━".repeat(filled), Style::default().fg(palette.accent)),
        );
        frame.render_widget(Line::from(meter), inner);
        let gap = if inner.height > 8 { 2 } else { 1 };
        inner.y += gap;
        inner.height -= gap;
    }
    if app.rows.is_empty() {
        frame.render_widget(Line::from("Working tree clean"), inner);
    }
    let height = inner.height as usize;
    let offset = if app.selected >= height {
        app.selected + 1 - height
    } else {
        0
    };
    let width = inner.width as usize;
    let mut lines = Vec::new();
    for (index, row) in app.rows.iter().enumerate().skip(offset).take(height) {
        let selected = index == app.selected;
        let line = tree_line(&palette, icons(app), row, selected, width);
        app.hits.push((
            Rect::new(inner.x, inner.y + lines.len() as u16, inner.width, 1),
            Hit::TreeRow(index),
        ));
        let indent = if matches!(row, RowKind::Hunk { .. }) {
            3
        } else {
            1
        };
        app.hits.push((
            Rect::new(inner.x + indent, inner.y + lines.len() as u16, 3, 1),
            Hit::Checkbox(index),
        ));
        lines.push(line);
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn truncate_left(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        return text.to_owned();
    }
    let keep = width.saturating_sub(1);
    format!("…{}", text.chars().skip(count - keep).collect::<String>())
}

fn truncate_right(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn tree_line(
    palette: &Palette,
    icons: Icons,
    row: &RowKind,
    selected: bool,
    width: usize,
) -> Line<'static> {
    let bar = if selected {
        Span::styled("▌", Style::default().fg(palette.accent))
    } else {
        Span::raw(" ")
    };
    let base = if selected {
        Style::default().bg(palette.selection)
    } else {
        Style::default()
    };
    let mut spans = vec![bar];
    match row {
        RowKind::File {
            path,
            marker,
            single,
            ..
        } => {
            let (glyph, color) = match marker {
                FileMarker::Full => ("[✓]", palette.accent),
                FileMarker::Partial => ("[−]", palette.warn),
                FileMarker::Unstaged => ("[ ]", palette.muted),
            };
            spans.push(Span::styled(
                format!("{glyph} "),
                Style::default().fg(color),
            ));
            let mut used = 5;
            if let Some((icon, icon_color)) = icons.file(path) {
                spans.push(Span::styled(
                    format!("{icon} "),
                    Style::default().fg(icon_color),
                ));
                used += 2;
            }
            let reserved = single.map_or(0, |(add, del)| unicode_width(&format!(" +{add} −{del}")));
            let room = width.saturating_sub(used + reserved);
            let label = truncate_left(path, room);
            let pad = room.saturating_sub(unicode_width(&label));
            spans.push(Span::styled(label, Style::default().fg(palette.fg)));
            if let Some((add, del)) = single {
                spans.extend([
                    Span::raw(" ".repeat(pad)),
                    Span::styled(format!(" +{add}"), Style::default().fg(palette.add)),
                    Span::styled(format!(" −{del}"), Style::default().fg(palette.del)),
                ]);
            }
        }
        RowKind::Hunk {
            id,
            staged,
            label,
            stats,
            ..
        } => {
            let number = id.rsplit('#').next().unwrap_or("1");
            let (glyph, color) = if *staged {
                ("[✓]", palette.accent)
            } else {
                ("[ ]", palette.muted)
            };
            let stat = format!(" +{} −{}", stats.0, stats.1);
            let prefix = format!("  {glyph} #{number} ");
            let room = width
                .saturating_sub(prefix.chars().count() + stat.chars().count() + 1)
                .max(4);
            spans.push(Span::styled(prefix, Style::default().fg(color)));
            let label = truncate_right(label, room);
            let pad = room.saturating_sub(unicode_width(&label));
            spans.push(Span::styled(
                format!("{label}{}", " ".repeat(pad)),
                Style::default().fg(if *staged { palette.fg } else { palette.muted }),
            ));
            spans.push(Span::styled(
                format!(" +{}", stats.0),
                Style::default().fg(palette.add),
            ));
            spans.push(Span::styled(
                format!(" −{}", stats.1),
                Style::default().fg(palette.del),
            ));
        }
        RowKind::Untracked { path } => {
            spans.push(Span::styled("[ ] ", Style::default().fg(palette.faint)));
            spans.push(Span::styled(
                truncate_left(path, width.saturating_sub(9)),
                Style::default().fg(palette.muted),
            ));
            spans.push(Span::styled(" new", Style::default().fg(palette.add)));
        }
    }
    if selected {
        let used = spans.iter().map(Span::width).sum();
        spans.push(Span::raw(" ".repeat(width.saturating_sub(used))));
    }
    Line::from(spans).style(base)
}

fn draw_diff(frame: &mut Frame, app: &mut App, area: Rect) {
    let palette = app.palette.clone();
    let Some((path, hunks, selected)) = app.selected_diff() else {
        let outer = block(&palette, "", false);
        let inner = outer.inner(area);
        frame.render_widget(outer, area);
        frame.render_widget(
            Paragraph::new(Line::styled(
                "Select a file or hunk to see its diff",
                Style::default().fg(palette.faint),
            )),
            inner,
        );
        return;
    };

    let mut lines = Vec::new();

    for (index, text) in hunks.iter().enumerate() {
        if selected.is_some_and(|i| i != index) {
            continue;
        }
        if !lines.is_empty() {
            lines.push(Line::from(""));
        }
        lines.extend(hunk_lines(text, &path, &palette, true));
    }

    let scope = match app.selected_row() {
        Some(RowKind::File { staged: true, .. } | RowKind::Hunk { staged: true, .. }) => "Staged",
        _ => "Unstaged",
    };
    let counter = match selected {
        Some(index) => format!(" hunk {}/{} ", index + 1, hunks.len()),
        None if hunks.len() == 1 => " 1 hunk ".to_owned(),
        None => format!(" {} hunks ", hunks.len()),
    };
    let title = Line::from(vec![Span::styled(
        format!(
            " {} ",
            truncate_left(&path, area.width.saturating_sub(30) as usize)
        ),
        Style::default().fg(palette.fg),
    )]);
    let outer = block(&palette, title, false)
        .borders(Borders::LEFT | Borders::TOP)
        .style(Style::default().bg(palette.bg))
        .title(
            Line::styled(
                format!(" {scope} ·{counter}"),
                Style::default().fg(palette.muted),
            )
            .right_aligned(),
        );
    let inner = outer.inner(area);
    frame.render_widget(outer, area);
    draw_patch(
        frame,
        inner,
        lines,
        &mut app.diff_scroll,
        &mut app.diff_height,
        &mut app.hits,
    );
}

fn draw_patch(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<Line>,
    scroll: &mut u16,
    height: &mut u16,
    hits: &mut Vec<(Rect, Hit)>,
) {
    *height = area.height;
    hits.push((area, Hit::Diff));
    let max = lines
        .len()
        .saturating_sub(area.height as usize)
        .min(u16::MAX as usize) as u16;
    *scroll = (*scroll).min(max);
    for (i, line) in lines
        .into_iter()
        .skip(*scroll as usize)
        .take(area.height as usize)
        .enumerate()
    {
        frame.render_widget(line, Rect::new(area.x, area.y + i as u16, area.width, 1));
    }
}

fn draw_message(frame: &mut Frame, app: &mut App, area: Rect) {
    let palette = app.palette.clone();
    let focused = app.focus == Focus::Message;
    let (border, status): (_, Vec<Span>) = match &app.generation {
        Gen::Running { stage, started, .. } => {
            let mut spans = vec![Span::styled(
                format!("{} ", spinner(app)),
                Style::default().fg(palette.accent),
            )];
            if area.width >= 85 {
                spans.extend(shimmer(app, 18));
            }
            spans.push(Span::styled(
                format!(" {stage} {}s ", started.elapsed().as_secs()),
                Style::default().fg(palette.muted),
            ));
            (palette.accent, spans)
        }
        Gen::Failed(_) => (
            palette.del,
            vec![Span::styled(
                " couldn't generate · g to retry ",
                Style::default().fg(palette.del),
            )],
        ),
        Gen::Idle if focused => (
            palette.accent,
            vec![Span::styled(
                " editing · ctrl-s to save ",
                Style::default().fg(palette.accent),
            )],
        ),
        Gen::Idle if app.staged_files.is_empty() => (
            palette.keyword,
            vec![Span::styled(
                " Nothing staged ",
                Style::default().fg(palette.muted),
            )],
        ),
        Gen::Idle if app.message_stale => (
            palette.warn,
            vec![Span::styled(
                " Staging changed · e review / g rewrite ",
                Style::default().fg(palette.warn),
            )],
        ),
        Gen::Idle if !app.message.is_empty() && !app.staged_files.is_empty() => (
            palette.keyword,
            vec![Span::styled(
                " ✓ Ready ",
                Style::default().fg(palette.accent),
            )],
        ),
        Gen::Idle => (palette.keyword, Vec::new()),
    };

    let subject_len = app.message.lines().first().map_or(0, |l| l.chars().count());
    let subject_style = if subject_len > 72 {
        Style::default().fg(palette.warn)
    } else {
        Style::default().fg(palette.faint)
    };
    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .style(Style::default().fg(palette.fg).bg(palette.message))
        .border_style(Style::default().fg(border))
        .padding(ratatui::widgets::Padding::horizontal(1))
        .title(Line::styled(
            " ✦ Commit message ",
            Style::default()
                .fg(palette.keyword)
                .add_modifier(Modifier::BOLD),
        ))
        .title(Line::from(status).right_aligned())
        .title_bottom(Line::styled(format!(" {subject_len}/72 "), subject_style).right_aligned());
    let inner = outer.inner(area);
    frame.render_widget(outer, area);
    app.hits.push((inner, Hit::Message));

    if let Gen::Failed(error) = &app.generation {
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(error.clone(), Style::default().fg(palette.del)),
                Line::styled(
                    "Check the provider settings with `aic config get`, or run `aic setup`.",
                    Style::default().fg(palette.muted),
                ),
            ])
            .wrap(Wrap { trim: false }),
            inner,
        );
        return;
    }

    if (app.message.is_empty() || app.staged_files.is_empty()) && !app.is_generating() && !focused {
        let hint = if app.staged_files.is_empty() {
            "Space stages a change and starts a draft.".to_owned()
        } else {
            format!(
                "Press g to write a message with {}, or e to type your own.",
                app.input.config.ai_provider
            )
        };
        frame.render_widget(
            Paragraph::new(Line::styled(hint, Style::default().fg(palette.faint))),
            inner,
        );
        return;
    }

    if focused {
        draw_editor(frame, &app.message, &palette, inner);
        return;
    }
    let (cursor_row, _) = app.message.cursor();
    let height = inner.height as usize;
    let offset = if app.is_generating() {
        cursor_row.saturating_sub(height.saturating_sub(1))
    } else {
        0
    };
    let blink = (app.started.elapsed().as_millis() / 500).is_multiple_of(2);
    let last = app.message.lines().len().saturating_sub(1);
    let lines: Vec<Line> = app
        .message
        .lines()
        .iter()
        .enumerate()
        .skip(offset)
        .take(height)
        .map(|(index, text)| {
            let style = if index == 0 {
                Style::default()
                    .fg(palette.bright)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(palette.fg)
            };
            let mut spans = vec![Span::styled(text.clone(), style)];
            if app.is_generating() && index == last {
                spans.push(Span::styled(
                    if blink { "▌" } else { " " },
                    Style::default().fg(palette.accent),
                ));
            }
            Line::from(spans)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_editor(
    frame: &mut Frame,
    editor: &super::editor::TextEditor,
    palette: &Palette,
    inner: Rect,
) {
    let (row, col) = editor.cursor();
    let prefix: String = editor.lines()[row].chars().take(col).collect();
    let cell = unicode_width(&prefix);
    let x = cell.min(inner.width.saturating_sub(1) as usize);
    let y = row.min(inner.height.saturating_sub(1) as usize);
    let lines = editor
        .lines()
        .iter()
        .enumerate()
        .skip(row - y)
        .take(inner.height as usize)
        .map(|(index, text)| {
            let style = if index == 0 {
                Style::default()
                    .fg(palette.bright)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(palette.fg)
            };
            Line::styled(text.as_str(), style)
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(lines).scroll((0, (cell - x).min(u16::MAX as usize) as u16)),
        inner,
    );
    frame.set_cursor_position((inner.x + x as u16, inner.y + y as u16));
}

fn unicode_width(text: &str) -> usize {
    Line::from(text).width()
}

// ---------------------------------------------------------------------
// Split screen
// ---------------------------------------------------------------------

fn draw_split(frame: &mut Frame, app: &mut App, area: Rect) {
    let palette = app.palette.clone();
    let shared = app.shared_files();
    let preview_text = app
        .split
        .as_ref()
        .and_then(|split| split.selected_hunk().cloned())
        .and_then(|id| app.split_hunk_text(&id).map(|text| (id, text)));
    let spin = spinner(app);
    let shimmer_spans = shimmer(app, 24);
    let Some(split) = app.split.as_mut() else {
        return;
    };

    match &split.status {
        SplitStatus::Planning { started } => {
            let mut bar = shimmer_spans;
            bar.insert(0, Span::raw("  "));
            let lines = vec![
                Line::from(vec![
                    Span::styled(format!("{spin} "), Style::default().fg(palette.accent)),
                    Span::styled(
                        "Grouping hunks into commits",
                        Style::default().fg(palette.fg).add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(""),
                Line::from(bar),
                Line::from(""),
                Line::styled(
                    format!(
                        "{} hunks across {} files · {}s",
                        split.staged.hunk_ids().len(),
                        split.staged.files.len(),
                        started.elapsed().as_secs()
                    ),
                    Style::default().fg(palette.muted),
                ),
            ];
            let panel = centered(area, 56, 9);
            frame.render_widget(block(&palette, "", true), panel);
            frame.render_widget(
                Paragraph::new(lines).alignment(Alignment::Center),
                panel.inner(Margin::new(2, 1)),
            );
            return;
        }
        SplitStatus::Failed(error) => {
            let panel = centered(area, 70, 8);
            frame.render_widget(
                block(
                    &palette,
                    Line::styled(" Couldn't plan a split ", Style::default().fg(palette.del)),
                    false,
                )
                .border_style(Style::default().fg(palette.del)),
                panel,
            );
            frame.render_widget(
                Paragraph::new(vec![
                    Line::styled(error.clone(), Style::default().fg(palette.fg)),
                    Line::from(""),
                    Line::styled(
                        "Press esc to go back and make one commit.",
                        Style::default().fg(palette.muted),
                    ),
                ])
                .wrap(Wrap { trim: false }),
                panel.inner(Margin::new(2, 1)),
            );
            return;
        }
        SplitStatus::Ready => {}
    }

    let [top, message] = Layout::vertical([
        Constraint::Min(8),
        Constraint::Length((area.height / 4).clamp(4, 9)),
    ])
    .areas(area);
    let [list, preview] = if top.width >= 100 {
        Layout::horizontal([
            Constraint::Length((top.width * 2 / 5).min(54)),
            Constraint::Min(30),
        ])
        .areas(top)
    } else {
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(top)
    };
    let inner = list.inner(Margin::new(1, 0));
    let mut entries = Vec::new();
    let mut selected = 0;
    for (col, group) in split.groups.iter().enumerate() {
        let focused = col == split.col;
        let title = Style::default()
            .fg(if focused { palette.accent } else { palette.fg })
            .add_modifier(Modifier::BOLD);
        if focused {
            selected = entries.len();
        }
        entries.push((
            Line::styled(format!("{} {}", col + 1, group.title), title),
            Hit::SplitColumn(col),
        ));
        let (subject, color) = group_status(group, spin, &palette);
        entries.push((
            Line::styled(format!("  {subject}"), Style::default().fg(color)),
            Hit::SplitColumn(col),
        ));
        if group.hunks.is_empty() {
            entries.push((
                Line::styled(
                    "  Empty · move a hunk here",
                    Style::default().fg(palette.faint),
                ),
                Hit::SplitColumn(col),
            ));
        }
        for (row, id) in group.hunks.iter().enumerate() {
            let active = focused && row == split.row;
            let path = crate::git::diff::hunk_path(id);
            let number = id.rsplit('#').next().unwrap_or("1");
            let note = if shared.contains_key(path) {
                " same file"
            } else {
                ""
            };
            let room = (inner.width as usize).saturating_sub(4 + number.len() + note.len());
            let mut style = Style::default().fg(palette.fg);
            if active {
                selected = entries.len();
                style = style.bg(palette.selection).fg(palette.bright);
            }
            let line = Line::from(vec![
                Span::styled(
                    if active { "▌ " } else { "│ " },
                    Style::default().fg(if active {
                        palette.accent
                    } else {
                        palette.border
                    }),
                ),
                Span::raw(format!("{} #{number}", truncate_left(path, room))),
                Span::styled(note, Style::default().fg(palette.warn)),
            ])
            .style(style);
            entries.push((line, Hit::SplitCard(col, row)));
        }
        entries.push((Line::from(""), Hit::SplitColumn(col)));
    }
    let offset = (selected + 1).saturating_sub(inner.height as usize);
    for (i, (line, hit)) in entries
        .into_iter()
        .skip(offset)
        .take(inner.height as usize)
        .enumerate()
    {
        let rect = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        frame.render_widget(line, rect);
        app.hits.push((rect, hit));
    }
    let (title, lines) = if let Some((id, text)) = preview_text {
        let (add, del) = hunk_stats(&text);
        (
            format!(" {id}  +{add} −{del} "),
            hunk_lines(&text, crate::git::diff::hunk_path(&id), &palette, true),
        )
    } else {
        (
            " Preview ".to_owned(),
            vec![Line::from("Select a hunk to preview it")],
        )
    };
    let outer = block(
        &palette,
        Line::styled(title, Style::default().fg(palette.fg)),
        false,
    )
    .style(Style::default().bg(palette.bg))
    .borders(Borders::TOP | Borders::LEFT);
    let diff = outer.inner(preview);
    frame.render_widget(outer, preview);
    draw_patch(
        frame,
        diff,
        lines,
        &mut app.diff_scroll,
        &mut app.diff_height,
        &mut app.hits,
    );
    if let Some(group) = split.groups.get(split.col) {
        let (status, color) = group_status(group, spin, &palette);
        let title = Line::styled(
            format!(" ✦ Commit {} of {} ", split.col + 1, split.groups.len()),
            Style::default().fg(palette.keyword),
        );
        let outer = block(&palette, title, false)
            .style(Style::default().bg(palette.message))
            .title_bottom(Line::styled(
                format!(
                    " {} ",
                    truncate_right(&group.rationale, message.width.saturating_sub(5) as usize)
                ),
                Style::default().fg(palette.muted),
            ));
        let mut lines = vec![Line::styled(
            status,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )];
        if !group.stale && !group.generating {
            lines.extend(group.message.lines().skip(1).map(Line::from));
        }
        frame.render_widget(
            Paragraph::new(lines)
                .block(outer)
                .wrap(Wrap { trim: false }),
            message,
        );
    }
    if let Some(editor) = &split.editing {
        draw_group_editor(frame, &palette, area, editor, split.col);
    }
}

fn group_status(
    group: &super::app::GroupState,
    spin: &str,
    palette: &Palette,
) -> (String, ratatui::style::Color) {
    if group.hunks.is_empty() {
        return ("Excluded from commit".into(), palette.muted);
    }
    if group.manual && group.stale {
        return ("Hunks changed · e review / r rewrite".into(), palette.warn);
    }
    if group.generating || group.stale {
        return (format!("{spin} Writing message…"), palette.accent);
    }
    match group.message.lines().next() {
        Some(subject) => (subject.to_owned(), palette.bright),
        None => ("Needs a message · e edit / r retry".into(), palette.warn),
    }
}

fn draw_group_editor(
    frame: &mut Frame,
    palette: &Palette,
    area: Rect,
    editor: &super::editor::TextEditor,
    col: usize,
) {
    let panel = centered(area, 80, 12);
    frame.render_widget(Clear, panel);
    let outer = block(
        palette,
        Line::styled(
            format!(" Message for commit {} ", col + 1),
            Style::default().fg(palette.fg),
        ),
        true,
    )
    .title_bottom(
        Line::styled(" esc to save ", Style::default().fg(palette.faint)).right_aligned(),
    );
    let inner = outer.inner(panel);
    frame.render_widget(outer, panel);
    draw_editor(frame, editor, palette, inner);
}

// ---------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2));
    let height = height.min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn draw_toast(
    frame: &mut Frame,
    palette: &Palette,
    area: Rect,
    message: &str,
    error: bool,
    age: Duration,
) {
    let width = (unicode_width(message).saturating_add(6))
        .min(area.width.saturating_sub(4) as usize) as u16;
    // Slide up into place over the first 120 ms.
    let lift = 2u16.saturating_sub((age.as_millis() / 60) as u16);
    let rect = Rect::new(
        area.x + area.width.saturating_sub(width + 1),
        (area.y + area.height).saturating_sub(4) + lift,
        width,
        3,
    );
    if rect.bottom() > area.bottom() + 1 {
        return;
    }
    frame.render_widget(Clear, rect);
    let color = if error { palette.del } else { palette.accent };
    frame.render_widget(
        Paragraph::new(Line::styled(
            message.to_owned(),
            Style::default().fg(palette.fg),
        ))
        .block(
            Block::default()
                .style(Style::default().fg(palette.fg).bg(palette.surface))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(color))
                .padding(ratatui::widgets::Padding::horizontal(1)),
        ),
        rect,
    );
}

fn draw_palette(frame: &mut Frame, app: &App, area: Rect) {
    let palette = &app.palette;
    let Some(state) = &app.palette_overlay else {
        return;
    };
    let matches = state.matches();
    let height = (matches.len().max(1) as u16 + 4).min(area.height - 2);
    let width = 56u16.min(area.width.saturating_sub(4));
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, rect);
    let outer = block(
        palette,
        Line::styled(" ❯❯ Command palette ", Style::default().fg(palette.accent)),
        true,
    );
    let inner = outer.inner(rect);
    frame.render_widget(outer, rect);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("› ", Style::default().fg(palette.accent)),
            Span::styled(state.query.clone(), Style::default().fg(palette.bright)),
            Span::styled("▌", Style::default().fg(palette.accent)),
        ]),
        Line::styled(
            "─".repeat(inner.width as usize),
            Style::default().fg(palette.border),
        ),
    ];
    let offset = (state.selected + 3).saturating_sub(inner.height as usize);
    for (index, action) in matches.iter().enumerate().skip(offset) {
        let selected = index == state.selected;
        let label = action.label();
        let key = action.key();
        let pad = (inner.width as usize).saturating_sub(label.chars().count() + key.len() + 3);
        let style = if selected {
            Style::default().bg(palette.selection).fg(palette.bright)
        } else {
            Style::default().fg(palette.fg)
        };
        lines.push(Line::from(vec![
            Span::styled(
                if selected { "▌" } else { " " },
                Style::default().fg(palette.accent),
            ),
            Span::styled(format!("{label}{}", " ".repeat(pad)), style),
            Span::styled(
                format!(" {key} "),
                Style::default().fg(palette.bright).bg(palette.key_bg),
            ),
        ]));
    }
    if matches.is_empty() {
        lines.push(Line::styled(
            "No matching action",
            Style::default().fg(palette.faint),
        ));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_help(frame: &mut Frame, app: &mut App, area: Rect) {
    let palette = &app.palette;
    let rows: Vec<(&str, &str)> = match app.screen {
        Screen::Commit => {
            let mut rows = vec![("↑↓ / j k", "move"), ("J K / pgup pgdn", "scroll diff")];
            rows.extend(Action::ALL.iter().map(|a| (a.key(), a.label())));
            rows.extend([
                (":  /  ctrl-k", "command palette"),
                ("esc", "cancel generation"),
                ("ctrl-s", "save message and return to review"),
                ("mouse", "name selects · checkbox stages or unstages"),
            ]);
            rows
        }
        Screen::Done => vec![
            ("enter / p", "push the commit"),
            ("↑↓", "choose a remote when there are several"),
            ("s", "skip pushing"),
            ("r", "pull --rebase and push again after a rejection"),
            (
                "enter",
                "continue: next commit, or close when nothing is left",
            ),
            ("q", "quit"),
        ],
        Screen::Settings => vec![
            ("↑↓ / j k", "select a setting"),
            ("enter / space", "toggle, or edit text"),
            ("←→ / h l", "choose provider, model, theme, icons"),
            ("⌫", "clear a text value"),
            ("esc / ,", "back to the commit"),
        ],
        Screen::Split => vec![
            ("↑↓ / j k", "select hunk"),
            ("J K / pgup pgdn", "scroll diff"),
            ("tab / h l", "change commit"),
            ("←→ / H L", "move hunk to another commit"),
            ("drag", "move a hunk with the mouse"),
            ("n", "new empty commit"),
            ("m", "merge commit into its neighbour"),
            ("r", "rewrite this commit's message"),
            ("e", "edit this commit's message"),
            ("enter", "create all commits"),
            ("esc", "back to a single commit"),
        ],
    };
    let height = rows.len() as u16 + 4;
    let rect = centered(area, 62, height);
    frame.render_widget(Clear, rect);
    let outer = block(
        palette,
        Line::styled(
            " ❯❯ Keyboard shortcuts ",
            Style::default().fg(palette.accent),
        ),
        true,
    )
    .title_bottom(
        Line::styled(
            " ↑↓ scroll · esc close ",
            Style::default().fg(palette.faint),
        )
        .right_aligned(),
    );
    let inner = outer.inner(rect);
    frame.render_widget(outer, rect);
    let key_width = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(4)
        + 2;
    let lines: Vec<Line> = rows
        .into_iter()
        .map(|(key, label)| {
            Line::from(vec![
                Span::styled(
                    format!("{key:<key_width$}"),
                    Style::default().fg(palette.accent),
                ),
                Span::styled(label.to_owned(), Style::default().fg(palette.fg)),
            ])
        })
        .collect();
    let inner = inner.inner(Margin::new(0, 1));
    app.help_scroll = app
        .help_scroll
        .min((lines.len() as u16).saturating_sub(inner.height));
    frame.render_widget(Paragraph::new(lines).scroll((app.help_scroll, 0)), inner);
}

// ---------------------------------------------------------------------
// Settings screen
// ---------------------------------------------------------------------

fn draw_settings(frame: &mut Frame, app: &mut App, area: Rect) {
    use super::settings::{FIELDS, FieldKind, display_value, env_override, field_applies};

    let palette = app.palette.clone();
    let Some(state) = app.settings.as_ref() else {
        return;
    };
    let config = &app.input.config;

    let banner_height = if state.first_run { 4 } else { 0 };
    let [banner, content] =
        Layout::vertical([Constraint::Length(banner_height), Constraint::Min(6)]).areas(area);
    let wide = area.width >= 100;
    let [list_area, help_area] = if wide {
        Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(content)
    } else {
        Layout::vertical([Constraint::Min(6), Constraint::Length(4)]).areas(content)
    };
    if state.first_run {
        let lines = vec![
            Line::from(vec![
                Span::styled(
                    "❯❯· Welcome to aic. ",
                    Style::default()
                        .fg(palette.bright)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{} needs an API key.", config.ai_provider),
                    Style::default().fg(palette.fg),
                ),
            ]),
            Line::styled(
                "Enter adds a key. Or select a local provider.",
                Style::default().fg(palette.muted),
            ),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(block(&palette, "", true)),
            banner,
        );
    }

    let outer = block(
        &palette,
        Line::styled(
            " Settings · auto-save ",
            Style::default().fg(palette.accent),
        ),
        false,
    )
    .title(
        Line::styled(
            format!(
                " {} ",
                truncate_left(
                    &home_relative(&state.path),
                    list_area.width.saturating_sub(29) as usize
                )
            ),
            Style::default().fg(palette.faint),
        )
        .right_aligned(),
    );
    let inner = outer.inner(list_area);
    frame.render_widget(outer, list_area);

    let label_width = FIELDS
        .iter()
        .map(|f| f.label.chars().count())
        .max()
        .unwrap_or(10)
        + 2;
    let mut lines = Vec::new();
    let mut field_lines = Vec::new();
    let mut selected_line = 0;
    let mut group = "";
    for (index, field) in FIELDS.iter().enumerate() {
        if field.group != group {
            if !group.is_empty() {
                lines.push(Line::from(""));
            }
            group = field.group;
            lines.push(Line::styled(
                format!("◆ {group}"),
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        field_lines.push(lines.len());
        let selected = index == state.selected;
        if selected {
            selected_line = lines.len();
        }
        let applies = field_applies(field, config);
        let base = if selected {
            Style::default().bg(palette.selection)
        } else {
            Style::default()
        };
        let mut spans = vec![
            Span::styled(
                if selected { "▌ " } else { "  " },
                Style::default().fg(palette.accent),
            ),
            Span::styled(
                format!("{:<label_width$}", field.label),
                base.fg(if applies { palette.fg } else { palette.faint }),
            ),
        ];
        if !applies {
            spans.push(Span::styled(
                format!("not used by {}", config.ai_provider),
                base.fg(palette.faint).add_modifier(Modifier::ITALIC),
            ));
        } else if selected && let Some(editor) = &state.editing {
            spans.push(Span::styled("  ", base));
            let text = editor.lines().join(" ");
            let shown = if field.kind == FieldKind::Secret {
                "•".repeat(text.chars().count())
            } else {
                text
            };
            spans.push(Span::styled(shown, base.fg(palette.bright)));
            spans.push(Span::styled("▌", base.fg(palette.accent)));
        } else {
            let value = display_value(field, config);
            // Choices draw their own two-column "‹ " lead; align the rest.
            if field.kind != FieldKind::Choice {
                spans.push(Span::styled("  ", base));
            }
            match field.kind {
                FieldKind::Bool => {
                    let on = value == "true";
                    spans.push(Span::styled(
                        if on { "● on " } else { "○ off" },
                        base.fg(if on { palette.add } else { palette.faint }),
                    ));
                }
                FieldKind::Choice => {
                    spans.push(Span::styled(
                        if selected { "‹ " } else { "  " },
                        base.fg(palette.accent),
                    ));
                    spans.push(Span::styled(value, base.fg(palette.bright)));
                    if selected {
                        spans.push(Span::styled(" ›", base.fg(palette.accent)));
                    }
                }
                FieldKind::Secret if value == "not set" => {
                    spans.push(Span::styled(value, base.fg(palette.warn)));
                }
                _ => spans.push(Span::styled(
                    value.clone(),
                    base.fg(if value == "default" {
                        palette.faint
                    } else {
                        palette.fg
                    }),
                )),
            }
            if env_override(field.key) {
                spans.push(Span::styled(
                    format!("  ({} set in environment)", field.key),
                    base.fg(palette.warn),
                ));
            }
        }
        let width = spans.iter().map(|span| span.width()).sum::<usize>();
        spans.push(Span::styled(
            " ".repeat((inner.width as usize).saturating_sub(width)),
            base,
        ));
        lines.push(Line::from(spans));
    }
    let height = inner.height as usize;
    let offset = selected_line.saturating_sub(height.saturating_sub(2));
    frame.render_widget(Paragraph::new(lines).scroll((offset as u16, 0)), inner);

    for (index, line) in field_lines.into_iter().enumerate() {
        if (offset..offset + height).contains(&line) {
            app.hits.push((
                Rect::new(inner.x, inner.y + (line - offset) as u16, inner.width, 1),
                Hit::Setting(index),
            ));
        }
    }
    let field = state.field();
    let mut help = vec![
        Line::from(vec![
            Span::styled(field.key, Style::default().fg(palette.accent)),
            Span::styled(
                format!(
                    "  {}",
                    crate::config::config_description(field.key).unwrap_or("")
                ),
                Style::default().fg(palette.muted),
            ),
        ]),
        Line::styled(field.help, Style::default().fg(palette.fg)),
    ];
    if wide {
        help.insert(
            0,
            Line::styled(
                field.label,
                Style::default()
                    .fg(palette.bright)
                    .add_modifier(Modifier::BOLD),
            ),
        );
        help.insert(1, Line::from(""));
        help.insert(3, Line::from(""));
        if env_override(field.key) {
            help.extend([
                Line::from(""),
                Line::styled(
                    "Environment overrides this setting",
                    Style::default().fg(palette.warn),
                ),
            ]);
        }
        if help_area.height >= 18 {
            help.extend([
                Line::from(""),
                Line::styled(
                    "─".repeat(help_area.width.saturating_sub(4) as usize),
                    Style::default().fg(palette.border),
                ),
                Line::styled(
                    format!("{} · preview", palette.name),
                    Style::default().fg(palette.accent),
                ),
                Line::from(""),
                Line::styled(
                    "− previous value",
                    Style::default().fg(palette.del).bg(palette.del_bg),
                ),
                Line::styled(
                    "+ new value",
                    Style::default().fg(palette.add).bg(palette.add_bg),
                ),
                Line::from(""),
                Line::styled(" ✦ Commit message ", Style::default().fg(palette.keyword)),
                Line::styled(
                    " ✓ Ready ",
                    Style::default().fg(palette.bg).bg(palette.accent),
                ),
            ]);
        }
    }
    frame.render_widget(
        Paragraph::new(help).wrap(Wrap { trim: false }).block(
            block(
                &palette,
                Line::styled(" ✦ Selected setting ", Style::default().fg(palette.keyword)),
                false,
            )
            .style(Style::default().bg(palette.message)),
        ),
        help_area,
    );
}

fn home_relative(path: &std::path::Path) -> String {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match home.and_then(|home| path.strip_prefix(&home).ok().map(|rest| rest.to_path_buf())) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

// ---------------------------------------------------------------------
// Result screen
// ---------------------------------------------------------------------

fn draw_committing(frame: &mut Frame, app: &App, area: Rect) {
    let Some(committing) = &app.committing else {
        return;
    };
    let palette = &app.palette;
    let rect = centered(area, 52, 7);
    frame.render_widget(Clear, rect);
    let (done, total) = committing.progress;
    let label = if total > 1 {
        format!("{} · {done}/{total}", committing.label)
    } else {
        format!("{}…", committing.label)
    };
    let lines = vec![
        Line::from(vec![
            Span::styled(
                format!("{} ", spinner(app)),
                Style::default().fg(palette.accent),
            ),
            Span::styled(
                label,
                Style::default()
                    .fg(palette.bright)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(shimmer(app, 40)),
        Line::styled(
            format!("{}s", committing.started.elapsed().as_secs()),
            Style::default().fg(palette.faint),
        ),
    ];
    frame.render_widget(block(palette, "", true), rect);
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        rect.inner(Margin::new(2, 1)),
    );
}

fn draw_done(frame: &mut Frame, app: &App, area: Rect) {
    let Some(done) = &app.done else {
        return;
    };
    let palette = &app.palette;
    let icons = icons(app);
    let width = area.width.saturating_sub(8).min(96);
    let inner_width = width.saturating_sub(4) as usize;
    let lines = done_lines(app, done, icons, inner_width);
    let height = (lines.len() as u16 + 2).min(area.height.saturating_sub(2));
    let mut scroll = (lines.len() as u16 + 2).saturating_sub(height);
    if matches!(done.push, PushState::Offer) && done.targets.len() > 1 {
        let selected = lines.len().saturating_sub(done.targets.len()) + done.target;
        scroll = scroll.min(selected as u16);
    }
    let rect = centered(area, width, height);
    frame.render_widget(Clear, rect);

    let count = done.records.len();
    let title = Line::from(vec![
        Span::styled(
            format!(" {} ", icons.check()),
            Style::default()
                .fg(palette.add)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            if count == 1 {
                "Committed ".to_owned()
            } else {
                format!("{count} commits created ")
            },
            Style::default()
                .fg(palette.bright)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    // The border flashes green, then settles to the accent colour.
    let border = if done.appeared.elapsed() < Duration::from_millis(700) {
        palette.add
    } else {
        palette.accent
    };
    frame.render_widget(
        Paragraph::new(lines).scroll((scroll, 0)).block(
            Block::default()
                .style(Style::default().fg(palette.fg).bg(palette.surface))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border))
                .padding(ratatui::widgets::Padding::horizontal(1))
                .title(title),
        ),
        rect,
    );
}

fn done_lines(app: &App, done: &DoneState, icons: Icons, width: usize) -> Vec<Line<'static>> {
    let palette = &app.palette;
    let mut lines = vec![Line::from("")];
    let single = done.records.len() == 1;
    for record in &done.records {
        let mut meta = vec![
            Span::styled(
                format!("{} ", icons.commit()),
                Style::default().fg(palette.accent),
            ),
            Span::styled(
                record.short_hash.clone(),
                Style::default()
                    .fg(palette.bright)
                    .add_modifier(Modifier::BOLD),
            ),
        ];
        if let Some(branch) = &record.branch {
            meta.push(Span::raw("   "));
            meta.push(Span::styled(
                format!("{} {}", icons.branch(), truncate_right(branch, width / 3)),
                Style::default().fg(palette.keyword),
            ));
        }
        if let Some(adds) = record.insertions {
            meta.push(Span::styled(
                format!("   +{adds}"),
                Style::default().fg(palette.add),
            ));
        }
        if let Some(dels) = record.deletions {
            meta.push(Span::styled(
                format!(" −{dels}"),
                Style::default().fg(palette.del),
            ));
        }
        meta.push(Span::styled(
            format!(
                "   {} file{}",
                record.files.len(),
                if record.files.len() == 1 { "" } else { "s" }
            ),
            Style::default().fg(palette.muted),
        ));
        lines.push(Line::from(meta));
        lines.push(Line::styled(
            format!(
                "  {}",
                truncate_right(record.subject(), width.saturating_sub(2))
            ),
            Style::default()
                .fg(palette.bright)
                .add_modifier(Modifier::BOLD),
        ));
        if single {
            for body in record
                .message
                .lines()
                .skip(1)
                .filter(|line| !line.trim().is_empty())
                .take(5)
            {
                lines.push(Line::styled(
                    format!("  {}", truncate_right(body, width.saturating_sub(2))),
                    Style::default().fg(palette.muted),
                ));
            }
        }
        lines.push(Line::from(""));
    }
    lines.push(Line::styled(
        "─".repeat(width),
        Style::default().fg(palette.border),
    ));

    let branch = done
        .records
        .last()
        .and_then(|record| record.branch.clone())
        .unwrap_or_else(|| "this branch".to_owned());
    match &done.push {
        PushState::Offer => {
            if done.targets.len() == 1 {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{} ", icons.push()),
                        Style::default().fg(palette.accent),
                    ),
                    Span::styled("Push ", Style::default().fg(palette.fg)),
                    Span::styled(branch.clone(), Style::default().fg(palette.keyword)),
                    Span::styled(" to ", Style::default().fg(palette.fg)),
                    Span::styled(
                        done.targets[0].label.clone(),
                        Style::default()
                            .fg(palette.bright)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("?", Style::default().fg(palette.fg)),
                ]));
            } else {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{} ", icons.push()),
                        Style::default().fg(palette.accent),
                    ),
                    Span::styled(
                        format!("Push {branch} to which remote?"),
                        Style::default().fg(palette.fg),
                    ),
                ]));
                for (index, target) in done.targets.iter().enumerate() {
                    let selected = index == done.target;
                    lines.push(Line::from(vec![
                        Span::styled(
                            if selected { "  ▌ " } else { "    " },
                            Style::default().fg(palette.accent),
                        ),
                        Span::styled(
                            target.label.clone(),
                            if selected {
                                Style::default().fg(palette.bright).bg(palette.selection)
                            } else {
                                Style::default().fg(palette.fg)
                            },
                        ),
                    ]));
                }
            }
        }
        PushState::Running { started, rebasing } => {
            let target = done
                .targets
                .get(done.target)
                .map_or_else(|| "remote".to_owned(), |t| t.label.clone());
            let mut spans = vec![
                Span::styled(
                    format!("{} ", spinner(app)),
                    Style::default().fg(palette.accent),
                ),
                Span::styled(
                    if *rebasing {
                        format!("Pulling with rebase, then pushing to {target}")
                    } else {
                        format!("Pushing {branch} to {target}")
                    },
                    Style::default().fg(palette.fg),
                ),
                Span::styled(
                    format!("  {}s  ", started.elapsed().as_secs()),
                    Style::default().fg(palette.faint),
                ),
            ];
            spans.extend(shimmer(app, 16));
            lines.push(Line::from(spans));
        }
        PushState::Pushed { summary, url } => {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{} ", icons.check()),
                    Style::default()
                        .fg(palette.add)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("Pushed {branch} → {summary}"),
                    Style::default().fg(palette.add),
                ),
            ]));
            if let Some(url) = url {
                lines.push(Line::styled(
                    format!("  {url}"),
                    Style::default()
                        .fg(palette.faint)
                        .add_modifier(Modifier::UNDERLINED),
                ));
            }
        }
        PushState::Rejected {
            message,
            can_rebase,
        } => {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{} ", icons.warning()),
                    Style::default().fg(palette.warn),
                ),
                Span::styled(
                    "The remote has commits this branch doesn't. Your commit is saved locally.",
                    Style::default().fg(palette.warn),
                ),
            ]));
            for line in message.lines().filter(|l| !l.trim().is_empty()).take(3) {
                lines.push(Line::styled(
                    format!("  {}", truncate_right(line.trim(), width.saturating_sub(2))),
                    Style::default().fg(palette.faint),
                ));
            }
            if !can_rebase {
                lines.push(Line::styled(
                    "  Commit or stash other changes, run `git pull --rebase`, then push.",
                    Style::default().fg(palette.muted),
                ));
            }
        }
        PushState::Failed(error) => {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{} ", icons.cross()),
                    Style::default().fg(palette.del),
                ),
                Span::styled(
                    "Push failed. Your commit is saved locally.",
                    Style::default().fg(palette.del),
                ),
            ]));
            for line in error.lines().filter(|l| !l.trim().is_empty()).take(3) {
                lines.push(Line::styled(
                    format!("  {}", truncate_right(line.trim(), width.saturating_sub(2))),
                    Style::default().fg(palette.faint),
                ));
            }
        }
        PushState::Unavailable(reason) => lines.push(Line::styled(
            format!("{reason}. The commit is on your local {branch}."),
            Style::default().fg(palette.muted),
        )),
        PushState::Skipped => lines.push(Line::styled(
            format!("Not pushed. The commit is on your local {branch}."),
            Style::default().fg(palette.muted),
        )),
    }

    if done.push_settled() {
        lines.push(Line::from(""));
        let left = app
            .rows
            .iter()
            .filter(|row| !matches!(row, RowKind::Hunk { .. }))
            .count();
        lines.push(Line::styled(
            if left > 0 {
                format!(
                    "enter  next commit ({left} file{} still changed)   ·   q  quit",
                    if left == 1 { "" } else { "s" }
                )
            } else {
                "Working tree clean   ·   enter  close".to_owned()
            },
            Style::default().fg(palette.faint),
        ));
    }
    lines
}
