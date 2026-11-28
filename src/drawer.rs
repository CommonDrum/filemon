//! The panel on the right, above the kitten: past questions or the model list.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState};

use crate::api::{MODELS, Status};
use crate::state::Item;

#[derive(Clone, Copy)]
pub enum Drawer {
    /// Index into `MODELS`.
    Models(usize),
    /// 0 is the newest question.
    History(usize),
}

/// The next usable model going `step` (+1 or -1) from `from`, wrapping around.
/// Stays put if no other model is usable.
pub fn next_model(from: usize, step: isize, usable: impl Fn(usize) -> bool) -> usize {
    let count = MODELS.len() as isize;
    (1..=count)
        .map(|i| (from as isize + i * step).rem_euclid(count) as usize)
        .find(|&i| usable(i))
        .unwrap_or(from)
}

pub fn draw_models(
    frame: &mut Frame,
    area: Rect,
    selected: usize,
    current: usize,
    status: impl Fn(usize) -> Status,
) {
    let items = MODELS.iter().enumerate().map(|(i, model)| {
        let mark = if i == current { "✓" } else { " " };
        let status = status(i);
        if status == Status::Connected {
            let green = Style::new().fg(Color::Green);
            ListItem::new(format!("{mark}● {}", model.id)).style(green)
        } else {
            let grey = Style::new().fg(Color::DarkGray);
            let text = format!("{mark}○ {:<17} {}", model.id, status.label());
            ListItem::new(text).style(grey)
        }
    });
    // Nothing is highlighted unless it can actually be chosen.
    let highlight = (status(selected) == Status::Connected).then_some(selected);
    let panel = Panel {
        title: " models ",
        help: " ↑↓ · Enter · Esc ",
        focused: true,
        selected: highlight,
    };
    panel.draw(frame, area, items.collect());
}

/// `selected` is None while the panel is only there to be read.
pub fn draw_history(frame: &mut Frame, area: Rect, selected: Option<usize>, history: &[Item]) {
    let items: Vec<ListItem> = history
        .iter()
        .rev()
        .map(|item| {
            let words: Vec<_> = item.question.split_whitespace().collect();
            let one_line = words.join(" ").replace(|c: char| c.is_control(), "");
            let arrow = if item.after.is_some() { "↳ " } else { "" };
            ListItem::new(format!("{arrow}{one_line}"))
        })
        .collect();
    let help = match selected {
        _ if items.is_empty() => " no questions yet ",
        Some(_) => " ⏎ edit · c copy · d del ",
        None => " ^H to select ",
    };
    let panel = Panel {
        title: " history ",
        help,
        focused: selected.is_some(),
        selected: selected.filter(|_| !items.is_empty()),
    };
    panel.draw(frame, area, items);
}

struct Panel {
    title: &'static str,
    help: &'static str,
    focused: bool,
    selected: Option<usize>,
}

impl Panel {
    fn draw(self, frame: &mut Frame, area: Rect, items: Vec<ListItem>) {
        let border = if self.focused {
            Color::Cyan
        } else {
            Color::DarkGray
        };
        let block = Block::bordered()
            .title(self.title)
            .title_bottom(self.help)
            .border_style(Style::new().fg(border));
        let text = if self.focused {
            Style::new()
        } else {
            Style::new().fg(Color::Gray)
        };
        let list = List::new(items)
            .block(block)
            .style(text)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
        let mut state = ListState::default().with_selected(self.selected);
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(list, area, &mut state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_skip_models_that_are_not_connected() {
        let usable = |i| i == 1 || i == 4;
        assert_eq!(next_model(1, 1, usable), 4);
        assert_eq!(next_model(4, 1, usable), 1);
        assert_eq!(next_model(1, -1, usable), 4);
        assert_eq!(next_model(2, 1, |_| false), 2);
    }
}
