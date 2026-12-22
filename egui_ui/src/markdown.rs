//! Lightweight, zero-dependency GitHub-flavored Markdown renderer for egui.
//! Supports headings, bullet/numbered lists (with nesting), fenced code blocks,
//! blockquotes, horizontal rules, inline bold/italic/code/strikethrough, and clickable links.

use crate::theme::Palette;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, Ui};

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineSpan<'a> {
    Text {
        text: &'a str,
        bold: bool,
        italic: bool,
        code: bool,
        strike: bool,
    },
    Link {
        label: &'a str,
        url: &'a str,
    },
}

/// Renders Markdown content (such as GitHub Release notes) into `ui`.
pub fn show_markdown(ui: &mut Ui, source: &str) {
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut first_block = true;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();

        if trimmed.is_empty() {
            if !first_block {
                ui.add_space(4.0);
            }
            i += 1;
            continue;
        }

        // Fenced code block (``` or ~~~)
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence = if trimmed.starts_with("```") { "```" } else { "~~~" };
            i += 1;
            let start = i;
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                i += 1;
            }
            let code = lines[start..i].join("\n");
            if i < lines.len() {
                i += 1;
            }
            if !first_block {
                ui.add_space(3.0);
            }
            egui::Frame::new()
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(code)
                            .monospace()
                            .size(11.0)
                            .color(Palette::TEXT_PRIMARY),
                    );
                });
            first_block = false;
            continue;
        }

        // Horizontal rule (---, ***, ___)
        if is_horizontal_rule(trimmed) {
            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);
            i += 1;
            first_block = false;
            continue;
        }

        // Heading (# .. ####)
        if let Some((level, text)) = parse_heading(trimmed) {
            if !first_block {
                ui.add_space(if level <= 2 { 6.0 } else { 4.0 });
            }
            let (size, color) = match level {
                1 => (14.5, Color32::WHITE),
                2 => (13.0, Color32::WHITE),
                3 => (12.0, Palette::TEXT_PRIMARY),
                _ => (11.5, Palette::TEXT_MUTED),
            };
            render_inline_line(ui, text, size, color, true);
            ui.add_space(2.0);
            i += 1;
            first_block = false;
            continue;
        }

        // Blockquote (> ...)
        if let Some(quote) = trimmed.strip_prefix('>') {
            let quote = quote.strip_prefix(' ').unwrap_or(quote);
            if !first_block {
                ui.add_space(2.0);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(2.5, 14.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(1), Palette::ACCENT_BRAND);
                ui.vertical(|ui| {
                    render_inline_line(ui, quote, 11.5, Palette::TEXT_MUTED, false);
                });
            });
            i += 1;
            first_block = false;
            continue;
        }

        // Unordered list item (- / * / +)
        if let Some((indent, text)) = parse_unordered_item(raw) {
            let bullet = if indent == 0 { "•" } else { "◦" };
            let pad = 6.0 + (indent.min(3) as f32) * 12.0;
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(bullet)
                        .size(11.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.vertical(|ui| {
                    render_inline_line(ui, text, 11.5, Palette::TEXT_PRIMARY, false);
                });
            });
            i += 1;
            first_block = false;
            continue;
        }

        // Ordered list item (1. ...)
        if let Some((indent, num, text)) = parse_ordered_item(raw) {
            let pad = 6.0 + (indent.min(3) as f32) * 12.0;
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(format!("{num}."))
                        .size(11.5)
                        .color(Palette::TEXT_MUTED),
                );
                ui.vertical(|ui| {
                    render_inline_line(ui, text, 11.5, Palette::TEXT_PRIMARY, false);
                });
            });
            i += 1;
            first_block = false;
            continue;
        }

        // Plain paragraph line
        render_inline_line(ui, trimmed, 11.5, Palette::TEXT_PRIMARY, false);
        i += 1;
        first_block = false;
    }
}

fn is_horizontal_rule(s: &str) -> bool {
    if s.len() < 3 {
        return false;
    }
    let mut chars = s.chars().filter(|c| !c.is_whitespace());
    let Some(first) = chars.next() else {
        return false;
    };
    matches!(first, '-' | '*' | '_') && chars.clone().count() >= 2 && chars.all(|c| c == first)
}

fn parse_heading(s: &str) -> Option<(usize, &str)> {
    let hashes = s.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &s[hashes..];
        if let Some(after_space) = rest.strip_prefix(' ') {
            return Some((hashes, after_space.trim()));
        }
    }
    None
}

fn parse_unordered_item(raw: &str) -> Option<(usize, &str)> {
    let leading_spaces = raw.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
    let trimmed = &raw[leading_spaces..];
    let rest = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))?;
    Some((leading_spaces / 2, rest.trim()))
}

fn parse_ordered_item(raw: &str) -> Option<(usize, &str, &str)> {
    let leading_spaces = raw.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
    let trimmed = &raw[leading_spaces..];
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let after_digits = &trimmed[digits..];
    let rest = after_digits.strip_prefix(". ")?;
    Some((leading_spaces / 2, &trimmed[..digits], rest.trim()))
}

fn render_inline_line(ui: &mut Ui, text: &str, size: f32, base_color: Color32, force_bold: bool) {
    let spans = parse_inline(text);
    let has_links = spans
        .iter()
        .any(|s| matches!(s, InlineSpan::Link { .. }));

    if !has_links {
        let job = build_layout_job(&spans, size, base_color, force_bold);
        ui.label(job);
        return;
    }

    // Mix rich text runs and real clickable hyperlinks cleanly on wrapped lines.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut run: Vec<InlineSpan<'_>> = Vec::new();
        for span in spans {
            match span {
                InlineSpan::Link { label, url } => {
                    if !run.is_empty() {
                        ui.label(build_layout_job(&run, size, base_color, force_bold));
                        run.clear();
                    }
                    ui.hyperlink_to(RichText::new(label).size(size), url);
                }
                other => run.push(other),
            }
        }
        if !run.is_empty() {
            ui.label(build_layout_job(&run, size, base_color, force_bold));
        }
    });
}

fn build_layout_job(
    spans: &[InlineSpan<'_>],
    size: f32,
    base_color: Color32,
    force_bold: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    for span in spans {
        if let InlineSpan::Text {
            text,
            bold,
            italic,
            code,
            strike,
        } = span
        {
            let is_bold = force_bold || *bold;
            let family = if *code {
                FontFamily::Monospace
            } else {
                FontFamily::Proportional
            };
            let color = if *code {
                Color32::from_rgb(230, 210, 150)
            } else if is_bold {
                Color32::WHITE
            } else {
                base_color
            };
            let mut fmt = TextFormat {
                font_id: FontId::new(if *code { size - 0.5 } else { size }, family),
                color,
                italics: *italic,
                background: if *code {
                    Palette::BG_SURFACE
                } else {
                    Color32::TRANSPARENT
                },
                ..Default::default()
            };
            if *strike {
                fmt.strikethrough = Stroke::new(1.0, Palette::TEXT_MUTED);
            }
            // egui's default proportional font lacks a separate bold face; simulate weight via
            // white color + slightly stronger contrast, matching RichText::strong() convention.
            job.append(text, 0.0, fmt);
        }
    }
    job
}

fn parse_inline<'a>(input: &'a str) -> Vec<InlineSpan<'a>> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |out: &mut Vec<InlineSpan<'a>>, start: usize, end: usize| {
        if end > start {
            out.push(InlineSpan::Text {
                text: &input[start..end],
                bold: false,
                italic: false,
                code: false,
                strike: false,
            });
        }
    };

    while i < len {
        // Inline code: `...`
        if bytes[i] == b'`'
            && let Some(rel_end) = input[i + 1..].find('`')
            && rel_end > 0
        {
            flush_plain(&mut out, plain_start, i);
            let content = &input[i + 1..i + 1 + rel_end];
            out.push(InlineSpan::Text {
                text: content,
                bold: false,
                italic: false,
                code: true,
                strike: false,
            });
            i = i + 2 + rel_end;
            plain_start = i;
            continue;
        }

        // Bold: **...** or __...__
        if i + 1 < len
            && ((bytes[i] == b'*' && bytes[i + 1] == b'*')
                || (bytes[i] == b'_' && bytes[i + 1] == b'_'))
        {
            let delim = &input[i..i + 2];
            if let Some(rel_end) = input[i + 2..].find(delim)
                && rel_end > 0
            {
                flush_plain(&mut out, plain_start, i);
                let content = &input[i + 2..i + 2 + rel_end];
                out.push(InlineSpan::Text {
                    text: content,
                    bold: true,
                    italic: false,
                    code: false,
                    strike: false,
                });
                i = i + 4 + rel_end;
                plain_start = i;
                continue;
            }
        }

        // Strikethrough: ~~...~~
        if i + 1 < len && bytes[i] == b'~' && bytes[i + 1] == b'~' {
            if let Some(rel_end) = input[i + 2..].find("~~")
                && rel_end > 0
            {
                flush_plain(&mut out, plain_start, i);
                let content = &input[i + 2..i + 2 + rel_end];
                out.push(InlineSpan::Text {
                    text: content,
                    bold: false,
                    italic: false,
                    code: false,
                    strike: true,
                });
                i = i + 4 + rel_end;
                plain_start = i;
                continue;
            }
        }

        // Italic: *...* (avoid matching ** or space immediately after opening *)
        if bytes[i] == b'*'
            && i + 1 < len
            && bytes[i + 1] != b'*'
            && bytes[i + 1] != b' '
            && let Some(rel_end) = input[i + 1..].find('*')
            && rel_end > 0
        {
            flush_plain(&mut out, plain_start, i);
            let content = &input[i + 1..i + 1 + rel_end];
            out.push(InlineSpan::Text {
                text: content,
                bold: false,
                italic: true,
                code: false,
                strike: false,
            });
            i = i + 2 + rel_end;
            plain_start = i;
            continue;
        }

        // Markdown link: [label](url)
        if bytes[i] == b'['
            && let Some(close_bracket) = input[i + 1..].find("](")
        {
            let url_start = i + 1 + close_bracket + 2;
            if let Some(close_paren) = input[url_start..].find(')') {
                let label = &input[i + 1..i + 1 + close_bracket];
                let url = &input[url_start..url_start + close_paren];
                if !label.is_empty() && (url.starts_with("http://") || url.starts_with("https://"))
                {
                    flush_plain(&mut out, plain_start, i);
                    out.push(InlineSpan::Link { label, url });
                    i = url_start + close_paren + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Bare URL: https://... or http://...
        if (input[i..].starts_with("https://") || input[i..].starts_with("http://"))
            && (i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'(')
        {
            let end_rel = input[i..]
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\''))
                .unwrap_or(len - i);
            let mut url_end = i + end_rel;
            // Trim trailing sentence punctuation.
            while url_end > i && matches!(bytes[url_end - 1], b'.' | b',' | b';') {
                url_end -= 1;
            }
            if url_end > i + 8 {
                flush_plain(&mut out, plain_start, i);
                let url = &input[i..url_end];
                out.push(InlineSpan::Link { label: url, url });
                i = url_end;
                plain_start = i;
                continue;
            }
        }

        // Advance by one UTF-8 character.
        let ch_len = input[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }

    flush_plain(&mut out, plain_start, len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_and_rules() {
        assert_eq!(parse_heading("## What's New"), Some((2, "What's New")));
        assert_eq!(parse_heading("### Fixes"), Some((3, "Fixes")));
        assert_eq!(parse_heading("#NoSpace"), None);

        assert_eq!(parse_unordered_item("- Item 1"), Some((0, "Item 1")));
        assert_eq!(parse_unordered_item("  - Nested"), Some((1, "Nested")));
        assert_eq!(parse_ordered_item("1. First"), Some((0, "1", "First")));
        assert!(is_horizontal_rule("---"));
        assert!(!is_horizontal_rule("--"));
    }

    #[test]
    fn parses_inline_bold_code_italic_and_links() {
        let spans = parse_inline(
            "**Fix**: use `getDrop` and *fast* [notes](https://example.com/a) or https://example.com/b.",
        );
        assert_eq!(
            spans,
            vec![
                InlineSpan::Text {
                    text: "Fix",
                    bold: true,
                    italic: false,
                    code: false,
                    strike: false,
                },
                InlineSpan::Text {
                    text: ": use ",
                    bold: false,
                    italic: false,
                    code: false,
                    strike: false,
                },
                InlineSpan::Text {
                    text: "getDrop",
                    bold: false,
                    italic: false,
                    code: true,
                    strike: false,
                },
                InlineSpan::Text {
                    text: " and ",
                    bold: false,
                    italic: false,
                    code: false,
                    strike: false,
                },
                InlineSpan::Text {
                    text: "fast",
                    bold: false,
                    italic: true,
                    code: false,
                    strike: false,
                },
                InlineSpan::Text {
                    text: " ",
                    bold: false,
                    italic: false,
                    code: false,
                    strike: false,
                },
                InlineSpan::Link {
                    label: "notes",
                    url: "https://example.com/a",
                },
                InlineSpan::Text {
                    text: " or ",
                    bold: false,
                    italic: false,
                    code: false,
                    strike: false,
                },
                InlineSpan::Link {
                    label: "https://example.com/b",
                    url: "https://example.com/b",
                },
                InlineSpan::Text {
                    text: ".",
                    bold: false,
                    italic: false,
                    code: false,
                    strike: false,
                },
            ]
        );
    }

    #[test]
    fn renders_release_notes_without_panicking() {
        let ctx = egui::Context::default();
        let md = "## What's New in v0.7.2\n\n- **Bot**: Fixed `getDrop`\n  - Nested bullet\n\n```rust\nlet x = 1;\n```\n\n**Full Changelog**: https://github.com/Froztt13/Grimlite-Ri/compare/v0.7.1...v0.7.2";
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                show_markdown(ui, md);
            });
        });
        out.textures_delta.clear();
    }
}
