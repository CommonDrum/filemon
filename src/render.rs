//! Turns Markdown-ish model output into wrapped, highlighted terminal lines.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use syntect::easy::HighlightLines;
use syntect::highlighting::Theme;
use syntect::parsing::SyntaxSet;
use two_face::theme::EmbeddedThemeName;
use unicode_width::UnicodeWidthChar;

type Piece = (String, Style);

pub struct Renderer {
    syntaxes: SyntaxSet,
    theme: Theme,
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            syntaxes: two_face::syntax::extra_newlines(),
            theme: two_face::theme::extra()
                .get(EmbeddedThemeName::OneHalfDark)
                .clone(),
        }
    }

    pub fn render(&self, text: &str, width: usize) -> Vec<Line<'static>> {
        let mut out = Vec::new();
        // Set while inside a code block: the opening fence and its highlighter.
        let mut block: Option<(String, HighlightLines)> = None;

        for raw in text.lines() {
            let line = clean(raw);
            let trimmed = line.trim();

            if let Some((fence, highlighter)) = &mut block {
                if trimmed.starts_with(fence.as_str())
                    && trimmed.trim_start_matches(&fence[..1]).is_empty()
                {
                    out.push(rule("", width));
                    block = None;
                    continue;
                }
                let with_newline = format!("{line}\n");
                let pieces = match highlighter.highlight_line(&with_newline, &self.syntaxes) {
                    Ok(ranges) => ranges
                        .into_iter()
                        .map(|(style, s)| {
                            let c = style.foreground;
                            let style = Style::new().fg(Color::Rgb(c.r, c.g, c.b));
                            (s.trim_end_matches('\n').to_owned(), style)
                        })
                        .collect(),
                    Err(_) => vec![(line.clone(), Style::new())],
                };
                out.extend(wrap(pieces, width, false));
            } else if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let mark = trimmed.chars().next().unwrap_or('`');
                let fence: String = trimmed.chars().take_while(|&c| c == mark).collect();
                let lang = trimmed[fence.len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                let syntax = self
                    .syntaxes
                    .find_syntax_by_token(lang)
                    .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text());
                out.push(rule(lang, width));
                block = Some((fence, HighlightLines::new(syntax, &self.theme)));
            } else if trimmed.starts_with('#') {
                let title = trimmed.trim_start_matches('#').trim().to_owned();
                let style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
                out.extend(wrap(vec![(title, style)], width, true));
            } else {
                out.extend(wrap(inline(&line), width, true));
            }
        }
        out
    }
}

/// Removes control characters so model output cannot mess with the terminal.
fn clean(line: &str) -> String {
    line.replace('\t', "    ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn rule(label: &str, width: usize) -> Line<'static> {
    let head = if label.is_empty() {
        String::new()
    } else {
        format!("── {label} ")
    };
    let fill = width.saturating_sub(head.chars().count());
    let text: String = format!("{head}{}", "─".repeat(fill))
        .chars()
        .take(width)
        .collect();
    Line::styled(text, Style::new().fg(Color::DarkGray))
}

/// Styles `inline code` and **bold**. Unmatched markers stay as typed.
fn inline(line: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut plain = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let found = [
            ("`", Style::new().fg(Color::Cyan)),
            ("**", Style::new().add_modifier(Modifier::BOLD)),
        ]
        .into_iter()
        .find_map(|(mark, style)| {
            let body = rest.strip_prefix(mark)?;
            let end = body.find(mark).filter(|&end| end > 0)?;
            Some((&body[..end], &body[end + mark.len()..], style))
        });
        if let Some((body, after, style)) = found {
            pieces.push((std::mem::take(&mut plain), Style::new()));
            pieces.push((body.to_owned(), style));
            rest = after;
        } else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    pieces.push((plain, Style::new()));
    pieces
}

/// Wraps styled text to `width` columns, at spaces when `words` is set.
pub fn wrap(pieces: Vec<Piece>, width: usize, words: bool) -> Vec<Line<'static>> {
    let width = width.max(2);
    let mut lines = Vec::new();
    let mut row: Vec<(char, Style)> = Vec::new();
    let mut used = 0;
    let columns = |c: char| c.width().unwrap_or(0);

    for (text, style) in &pieces {
        for c in text.chars() {
            if used + columns(c) > width {
                let cut = row
                    .iter()
                    .rposition(|(c, _)| *c == ' ')
                    .filter(|_| words)
                    .map_or(row.len(), |i| i + 1);
                let rest = row.split_off(cut);
                lines.push(to_line(&row));
                row = rest;
                used = row.iter().map(|(c, _)| columns(*c)).sum();
                // The carried-over word may still leave no room.
                if used + columns(c) > width {
                    lines.push(to_line(&row));
                    row.clear();
                    used = 0;
                }
            }
            row.push((c, *style));
            used += columns(c);
        }
    }
    lines.push(to_line(&row));
    lines
}

fn to_line(row: &[(char, Style)]) -> Line<'static> {
    let spans: Vec<Span> = row
        .chunk_by(|a, b| a.1 == b.1)
        .map(|run| Span::styled(run.iter().map(|(c, _)| *c).collect::<String>(), run[0].1))
        .collect();
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.to_string()).collect()
    }

    #[test]
    fn wraps_words_and_long_runs() {
        let plain = |s: &str| vec![(s.to_owned(), Style::new())];
        assert_eq!(
            text(&wrap(plain("one two three"), 8, true)),
            ["one two ", "three"]
        );
        assert_eq!(
            text(&wrap(plain("abcdefgh"), 3, true)),
            ["abc", "def", "gh"]
        );
        assert_eq!(text(&wrap(plain(""), 8, true)), [""]);
    }

    #[test]
    fn highlights_code_blocks() {
        let lines = Renderer::new().render("Use `x`:\n```rust\nfn main() {}\n```\ndone", 20);
        let shown = text(&lines);
        assert_eq!(shown[0], "Use x:");
        assert!(shown[1].starts_with("── rust "));
        assert_eq!(shown[2], "fn main() {}");
        assert_eq!(shown[4], "done");
        assert!(lines[2].spans.len() > 1, "code should have several colours");
    }

    #[test]
    fn inner_fence_does_not_close_a_longer_one() {
        let shown = text(&Renderer::new().render("````md\n```\n````\nafter", 10));
        assert_eq!(shown[1], "```");
        assert_eq!(shown[3], "after");
    }

    #[test]
    fn strips_escape_sequences() {
        assert_eq!(clean("a\x1b[31mb\tc"), "a[31mb    c");
    }
}
