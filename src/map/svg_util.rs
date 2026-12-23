use svg::Document;
use svg::node::element::{Circle, Group, Path, Rectangle, Style, Text as SvgText};

use super::theme::Theme;

pub fn new_document(width: f64, height: f64) -> Document {
    Document::new()
        .set("viewBox", (0.0, 0.0, width, height))
        .set("width", width)
        .set("height", height)
        .set("xmlns", "http://www.w3.org/2000/svg")
        .add(base_style())
}

pub(super) fn map_document(
    width: f64,
    height: f64,
    padding: f64,
    command: &str,
    theme: &Theme,
) -> Document {
    let mark = group()
        .set(
            "transform",
            format!("translate({padding} {}) scale(0.5)", padding - 4.0),
        )
        .add(rounded_rect(0.0, 0.0, 96.0, 96.0, "#10131e", 20.0))
        .add(
            Path::new()
                .set("fill", "#80c5ff")
                .set("d", "M12 24h16l18 24-18 24H12l18-24z"),
        )
        .add(
            Path::new()
                .set("fill", "#66f5cf")
                .set("d", "M39 24h16l18 24-18 24H39l18-24z"),
        )
        .add(
            Circle::new()
                .set("cx", 77)
                .set("cy", 69)
                .set("r", 6)
                .set("fill", "#c4a3ff"),
        );
    let mut doc = new_document(width, height)
        .add(rounded_rect(
            0.0,
            0.0,
            width,
            height,
            &theme.background,
            18.0,
        ))
        .add(mark);
    // The wave stays in the header so it never covers the plotted data.
    for i in 0..9 {
        let offset = f64::from(i) * 4.0;
        let curve = format!(
            "M0 {} C60 {}, 86 {}, 150 {} S245 {}, 280 {}",
            20.0 + offset,
            -30.0 + offset * 2.0,
            78.0 - offset,
            28.0 - offset * 0.5,
            62.0 - offset,
            16.0 + offset
        );
        doc = doc.add(
            Path::new()
                .set(
                    "transform",
                    format!("translate({} {})", width - padding - 460.0, padding - 7.0),
                )
                .set("d", curve)
                .set("fill", "none")
                .set("stroke", theme.accent.as_str())
                .set("opacity", 0.32),
        );
    }
    doc.add(
        text(
            width - padding,
            padding + 24.0,
            &format!("❯ {command}"),
            14.0,
            theme,
        )
        .set("text-anchor", "end")
        .set("font-weight", "bold")
        .set("fill", theme.accent.as_str()),
    )
}

pub fn rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> Rectangle {
    Rectangle::new()
        .set("x", x)
        .set("y", y)
        .set("width", w)
        .set("height", h)
        .set("fill", fill)
}

pub fn rounded_rect(x: f64, y: f64, w: f64, h: f64, fill: &str, rx: f64) -> Rectangle {
    rect(x, y, w, h, fill).set("rx", rx).set("ry", rx)
}

pub fn text(x: f64, y: f64, content: &str, size: f64, theme: &Theme) -> SvgText {
    SvgText::new(content)
        .set("x", x)
        .set("y", y)
        .set("font-size", size)
        .set("fill", theme.secondary_text.as_str())
}

pub fn group() -> Group {
    Group::new()
}

pub fn title_text(x: f64, y: f64, content: &str, theme: &Theme) -> SvgText {
    text(x, y, content, 22.0, theme)
        .set("font-weight", "bold")
        .set("class", "title")
        .set("fill", theme.primary_text.as_str())
}

pub fn subtitle_text(x: f64, y: f64, content: &str, theme: &Theme) -> SvgText {
    text(x, y, content, 12.0, theme).set("fill", theme.tertiary_text.as_str())
}

fn base_style() -> Style {
    Style::new(
        "text { font-family: 'JetBrains Mono', Menlo, Consolas, monospace; } .title { font-family: 'Space Grotesk', system-ui, sans-serif; letter-spacing: -0.7px; }",
    )
}

/// Truncate a string to fit within an approximate pixel width at a given font size.
pub fn truncate_to_width(s: &str, max_width: f64, font_size: f64) -> String {
    let char_width = font_size * 0.6;
    let max_chars = (max_width / char_width).floor() as usize;
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else if max_chars > 3 {
        format!("{}...", s.chars().take(max_chars - 3).collect::<String>())
    } else {
        s.chars().take(max_chars).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::theme::{DEFAULT_THEME, load_theme};

    #[test]
    fn export_includes_the_command_and_mark() {
        let theme = load_theme(DEFAULT_THEME).unwrap();
        let svg = map_document(1040.0, 680.0, 40.0, "aic map tree", theme).to_string();
        assert!(svg.contains("❯ aic map tree"));
        assert!(svg.contains("#66f5cf"));
    }

    #[test]
    fn truncation_preserves_unicode_file_names() {
        assert_eq!(truncate_to_width("café_abc.rs", 42.0, 10.0), "café...");
    }
}
