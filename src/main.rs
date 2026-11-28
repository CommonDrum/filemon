//! filemon: ask a code question, read the answer, repeat.

mod api;
mod cat;
mod clipboard;
mod drawer;
mod render;
mod state;

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use ratatui_textarea::TextArea;

use api::{Exchange, MODELS, Provider, Status};
use cat::Cat;
use drawer::{Drawer, next_model};
use render::{Renderer, wrap};
use state::{Item, State};

/// Results of the background provider checks: (provider index, status).
type Checks = (Sender<(usize, Status)>, Receiver<(usize, Status)>);

/// A question and its answer, as shown on screen.
struct Entry {
    item: Item,
    /// Also show the question a follow-up came after, when read on its own.
    show_after: bool,
    /// Rendered lines and the width they were rendered for.
    cache: Option<(usize, Vec<Line<'static>>)>,
}

impl Entry {
    fn new(item: Item) -> Self {
        Self {
            item,
            show_after: false,
            cache: None,
        }
    }

    fn lines(&mut self, renderer: &Renderer, width: usize) -> &[Line<'static>] {
        if self.cache.as_ref().is_none_or(|(w, _)| *w != width) {
            let bold = |c| Style::new().fg(c).add_modifier(Modifier::BOLD);
            let item = &self.item;
            let mut lines = Vec::new();
            let mut ask = |arrow: &str, question: &str| {
                for line in question.lines() {
                    let line = format!("{arrow} {}", line.replace('\t', "    "));
                    lines.extend(wrap(vec![(line, bold(Color::Green))], width, true));
                }
            };
            if let Some(after) = item.after.as_deref().filter(|_| self.show_after) {
                ask(">", after);
            }
            ask(if item.after.is_some() { "↳" } else { ">" }, &item.question);
            if !item.model.is_empty() {
                lines.push(Line::styled(item.model.clone(), bold(Color::Magenta)));
            }
            lines.extend(renderer.render(&item.answer, width));
            for note in &item.notes {
                let note = note.replace(|c: char| c.is_control(), " ");
                lines.extend(wrap(
                    vec![(format!("! {note}"), bold(Color::Red))],
                    width,
                    true,
                ));
            }
            lines.push(Line::default());
            self.cache = Some((width, lines));
        }
        &self.cache.as_ref().expect("filled above").1
    }
}

/// What the next question should carry, once the answer to `entry` has ended.
/// A conversation is at most two questions: one and its follow-up.
fn context_after(before: Option<Exchange>, item: &Item, completed: bool) -> Option<Exchange> {
    let good = completed && item.notes.is_empty() && !item.answer.is_empty();
    match (good, item.after.is_some()) {
        // A failed follow-up can be tried again with the same context.
        (false, _) => before,
        (true, true) => None,
        (true, false) => Some(Exchange {
            question: item.question.clone(),
            answer: item.answer.clone(),
        }),
    }
}

struct App {
    renderer: Renderer,
    entries: Vec<Entry>,
    input: TextArea<'static>,
    model: usize,
    /// The exchange the next question follows up on, if any.
    context: Option<Exchange>,
    /// Present while an answer is streaming. Dropping it cancels the request.
    stream: Option<Receiver<api::Event>>,
    /// First visible line, or None to follow the newest output.
    scroll: Option<usize>,
    /// Updated on every draw, used by the scroll keys.
    max_scroll: usize,
    page: usize,
    quit: bool,
    /// The saved answer being read while history has the focus.
    preview: Option<(usize, Entry)>,
    preview_scroll: usize,
    /// A short message shown in the status bar until the next key press.
    flash: Option<&'static str>,
    /// The focused panel. With None, history is shown but typing goes to input.
    drawer: Option<Drawer>,
    /// Saved model and question history, and where they live on disk.
    state: State,
    state_path: Option<PathBuf>,
    /// One entry per provider, in `Provider::ALL` order.
    status: [Status; 3],
    checks: Checks,
}

/// A bordered box with one column of space inside each side.
fn boxed(title: &'static str) -> Block<'static> {
    Block::bordered()
        .title(title)
        .padding(Padding::horizontal(1))
}

fn new_input() -> TextArea<'static> {
    let mut input = TextArea::default();
    input.set_block(boxed(" new question "));
    input.set_cursor_line_style(Style::new());
    input.set_placeholder_text("Type a question and press Enter");
    input
}

impl App {
    fn new() -> Self {
        let state_path = State::path();
        let state = state_path.as_deref().map(State::load).unwrap_or_default();
        let model = MODELS
            .iter()
            .position(|m| Some(m.id) == state.model.as_deref())
            .unwrap_or(0);
        let mut app = Self {
            renderer: Renderer::new(),
            entries: Vec::new(),
            input: new_input(),
            model,
            context: None,
            stream: None,
            scroll: None,
            max_scroll: 0,
            page: 1,
            quit: false,
            preview: None,
            preview_scroll: 0,
            flash: None,
            drawer: None,
            state,
            state_path,
            status: [Status::Failed; 3],
            checks: mpsc::channel(),
        };
        app.check_providers();
        app
    }

    /// Checks, in the background, every provider that is not known to work.
    fn check_providers(&mut self) {
        for (i, provider) in Provider::ALL.into_iter().enumerate() {
            if matches!(self.status[i], Status::Connected | Status::Checking) {
                continue;
            }
            self.status[i] = Status::Checking;
            let tx = self.checks.0.clone();
            thread::spawn(move || tx.send((i, api::check(provider))));
        }
    }

    fn model_status(&self, model: usize) -> Status {
        let provider = MODELS[model].provider;
        let i = Provider::ALL.iter().position(|p| *p == provider);
        i.map_or(Status::Failed, |i| self.status[i])
    }

    /// Re-reads the file first so another open filemon does not lose history.
    fn update_state(&mut self, change: impl FnOnce(&mut State)) {
        // History may shift, so the preview has to be built again.
        self.preview = None;
        if let Some(path) = &self.state_path {
            let mut state = State::load(path);
            change(&mut state);
            // Not being able to save is no reason to interrupt the user.
            let _ = state.save(path);
            self.state = state;
        } else {
            change(&mut self.state);
        }
    }

    fn submit(&mut self) {
        let question = self.input.lines().join("\n").trim().to_owned();
        if question.is_empty() || self.stream.is_some() {
            return;
        }
        let model = &MODELS[self.model];
        let earlier = self.context.clone();
        let item = Item {
            question: question.clone(),
            after: earlier.as_ref().map(|e| e.question.clone()),
            model: model.id.to_owned(),
            ..Item::default()
        };
        self.update_state(|s| s.begin(item.clone()));

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || api::ask(model, earlier, &question, tx));
        // Only the current conversation is on screen: a new question replaces
        // it, and a follow-up (or its retry) goes under the first answer.
        self.entries.truncate(usize::from(item.after.is_some()));
        self.entries.push(Entry::new(item));
        self.stream = Some(rx);
        self.scroll = None;
        self.input = new_input();
    }

    /// Moves whatever has arrived from the network into the current entry.
    fn receive(&mut self) {
        while let Ok((i, status)) = self.checks.1.try_recv() {
            self.status[i] = status;
        }
        let (Some(rx), Some(entry)) = (&self.stream, self.entries.last_mut()) else {
            return;
        };
        let mut finished = false;
        let mut completed = false;
        loop {
            match rx.try_recv() {
                Ok(api::Event::Text(text)) => entry.item.answer.push_str(&text),
                Ok(api::Event::Notice(note)) => entry.item.notes.push(note),
                Ok(api::Event::Error(error)) => {
                    entry.item.notes.push(error);
                    finished = true;
                }
                Ok(api::Event::Done) => (finished, completed) = (true, true),
                Err(mpsc::TryRecvError::Disconnected) => finished = true,
                Err(mpsc::TryRecvError::Empty) => break,
            }
            entry.cache = None;
            if finished {
                break;
            }
        }
        if finished {
            self.stream = None;
            self.context = context_after(self.context.take(), &entry.item, completed);
            self.save_answer();
        }
    }

    fn cancel(&mut self) {
        if self.stream.take().is_some()
            && let Some(entry) = self.entries.last_mut()
        {
            entry.item.notes.push("stopped".into());
            entry.cache = None;
            self.save_answer();
        }
    }

    /// Writes the latest answer into the history.
    fn save_answer(&mut self) {
        if let Some(item) = self.entries.last().map(|e| e.item.clone()) {
            self.update_state(|s| s.finish(item));
        }
    }

    /// Clears the screen and context. The answers stay available in history.
    fn new_question(&mut self) {
        self.cancel();
        self.entries.clear();
        self.context = None;
        self.drawer = None;
        self.scroll = None;
    }

    fn scroll_by(&mut self, delta: isize) {
        let from = self.scroll.unwrap_or(self.max_scroll);
        let to = from.saturating_add_signed(delta);
        self.scroll = (to < self.max_scroll).then_some(to);
    }

    fn open_models(&mut self) {
        self.check_providers();
        let usable = |i| self.model_status(i) == Status::Connected;
        let selected = if usable(self.model) {
            self.model
        } else {
            next_model(self.model, 1, usable)
        };
        self.drawer = Some(Drawer::Models(selected));
    }

    fn open_history(&mut self) {
        self.preview = None;
        self.preview_scroll = 0;
        self.drawer = Some(Drawer::History(0));
    }

    /// Copies the answer at `index`, counting from the newest.
    fn copy_history(&mut self, index: usize) {
        let answer = self.state.history.iter().rev().nth(index);
        self.flash = Some(match answer.map(|item| item.answer.as_str()) {
            Some("") | None => "no answer to copy",
            Some(answer) => match clipboard::copy(answer) {
                Ok(()) => "answer copied",
                Err(problem) => problem,
            },
        });
    }

    /// Deletes the entry at `index`, counting from the newest.
    fn delete_history(&mut self, index: usize) {
        let Some(item) = self.state.history.iter().rev().nth(index).cloned() else {
            return;
        };
        self.update_state(|s| s.remove(&item));
        let oldest = self.state.history.len().saturating_sub(1);
        self.drawer = Some(Drawer::History(index.min(oldest)));
        self.preview_scroll = 0;
    }

    /// The saved question and answer at `index`, counting from the newest.
    fn load_preview(&mut self, index: usize) {
        if self.preview.as_ref().is_none_or(|(i, _)| *i != index) {
            let Some(saved) = self.state.history.iter().rev().nth(index) else {
                return;
            };
            let mut item = saved.clone();
            if item.answer.is_empty() && item.notes.is_empty() {
                item.notes.push("no answer saved".into());
            }
            let mut entry = Entry::new(item);
            entry.show_after = true;
            self.preview = Some((index, entry));
        }
    }

    fn drawer_key(&mut self, drawer: Drawer, code: KeyCode) {
        let usable = |i| self.model_status(i) == Status::Connected;
        let oldest = self.state.history.len().saturating_sub(1);
        match (drawer, code) {
            (Drawer::Models(_), KeyCode::Char('h')) => self.open_history(),
            (Drawer::History(_), KeyCode::Tab) => self.open_models(),
            (_, KeyCode::Esc)
            | (Drawer::Models(_), KeyCode::Tab)
            | (Drawer::History(_), KeyCode::Char('h')) => self.drawer = None,
            (Drawer::Models(i), KeyCode::Up) => {
                self.drawer = Some(Drawer::Models(next_model(i, -1, usable)));
            }
            (Drawer::Models(i), KeyCode::Down) => {
                self.drawer = Some(Drawer::Models(next_model(i, 1, usable)));
            }
            (Drawer::Models(i), KeyCode::Enter) if usable(i) => {
                self.model = i;
                self.update_state(|s| s.model = Some(MODELS[i].id.to_owned()));
                self.drawer = None;
            }
            (Drawer::History(i), KeyCode::Up) => {
                self.drawer = Some(Drawer::History(i.saturating_sub(1)));
                self.preview_scroll = 0;
            }
            (Drawer::History(i), KeyCode::Down) => {
                self.drawer = Some(Drawer::History((i + 1).min(oldest)));
                self.preview_scroll = 0;
            }
            (Drawer::History(_), KeyCode::PageUp) => {
                self.preview_scroll = self.preview_scroll.saturating_sub(self.page);
            }
            // Clamped to the length of the answer when drawn.
            (Drawer::History(_), KeyCode::PageDown) => self.preview_scroll += self.page,
            (Drawer::History(i), KeyCode::Enter) => {
                // Put it back in the input, to edit or send again.
                if let Some(item) = self.state.history.iter().rev().nth(i) {
                    let question = item.question.clone();
                    self.input = new_input();
                    self.input.insert_str(question);
                }
                self.drawer = None;
            }
            _ => {}
        }
    }

    fn key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let single_line = self.input.lines().len() == 1;
        let page = self.page as isize;
        if ctrl && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if ctrl && key.code == KeyCode::Char('n') {
            self.new_question();
            return;
        }
        self.flash = None;
        if let Some(Drawer::History(index)) = self.drawer
            && !ctrl
        {
            match key.code {
                KeyCode::Char('c') => return self.copy_history(index),
                KeyCode::Char('d') => return self.delete_history(index),
                _ => {}
            }
        }
        if let Some(drawer) = self.drawer {
            // A plain "h" must not close the history drawer, only Ctrl+H.
            if ctrl || !matches!(key.code, KeyCode::Char(_)) {
                self.drawer_key(drawer, key.code);
            }
            return;
        }
        match key.code {
            KeyCode::Esc => self.cancel(),
            KeyCode::Tab => self.open_models(),
            KeyCode::Char('h') if ctrl => self.open_history(),
            KeyCode::Enter if alt => self.input.insert_newline(),
            KeyCode::Char('j') if ctrl => self.input.insert_newline(),
            KeyCode::Enter => self.submit(),
            KeyCode::PageUp => self.scroll_by(-page),
            KeyCode::PageDown => self.scroll_by(page),
            // Many terminals send the mouse wheel as arrow keys.
            KeyCode::Up if single_line => self.scroll_by(-1),
            KeyCode::Down if single_line => self.scroll_by(1),
            _ => {
                self.input.input(key);
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let input_height = self.input.lines().len().clamp(1, 8) as u16 + 2;
        // The side column holds the panel, with Filemon sitting below it.
        let area = frame.area();
        let side_width = match area.width {
            100.. => 34,
            80.. => 30,
            // Too narrow to keep it open: show it only while it is in use.
            _ if self.drawer.is_some() => 30,
            _ => 0,
        };
        let cat = Cat::fitting(area.width, area.height);

        let [main, side] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(side_width)]).areas(area);
        let [chat, input, status] = Layout::vertical([
            Constraint::Min(1),
            Constraint::Length(input_height),
            Constraint::Length(1),
        ])
        .areas(main);
        let [panel, corner] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(cat.map_or(0, Cat::height)),
        ])
        .areas(side);

        // With history focused, this box shows the selected saved answer.
        let browsing = match self.drawer {
            Some(Drawer::History(i)) if !self.state.history.is_empty() => Some(i),
            _ => None,
        };
        let title = if browsing.is_some() {
            " saved answer · PgUp/PgDn · Esc back "
        } else {
            " answers "
        };
        let answers = boxed(title).border_style(Style::new().fg(Color::DarkGray));
        let inner = answers.inner(chat);
        let width = inner.width as usize;
        let height = inner.height as usize;
        self.page = height.saturating_sub(1).max(1);

        let visible: Vec<Line> = if let Some(index) = browsing {
            self.load_preview(index);
            let lines = match &mut self.preview {
                Some((_, entry)) => entry.lines(&self.renderer, width).to_vec(),
                None => Vec::new(),
            };
            self.preview_scroll = self.preview_scroll.min(lines.len().saturating_sub(height));
            lines
                .into_iter()
                .skip(self.preview_scroll)
                .take(height)
                .collect()
        } else {
            let total: usize = self
                .entries
                .iter_mut()
                .map(|e| e.lines(&self.renderer, width).len())
                .sum();
            self.max_scroll = total.saturating_sub(height);
            let top = self.scroll.unwrap_or(self.max_scroll).min(self.max_scroll);
            self.entries
                .iter()
                .filter_map(|e| e.cache.as_ref())
                .flat_map(|(_, lines)| lines)
                .skip(top)
                .take(height)
                .cloned()
                .collect()
        };
        frame.render_widget(Paragraph::new(visible).block(answers), chat);
        let title = if self.context.is_some() {
            " follow-up · ^N for new "
        } else {
            " new question "
        };
        self.input.set_block(boxed(title));
        frame.render_widget(&self.input, input);
        if let Some(cat) = cat {
            let [_, centred, _] = Layout::horizontal([
                Constraint::Min(0),
                Constraint::Length(cat.width()),
                Constraint::Min(0),
            ])
            .areas(corner);
            frame.render_widget(Paragraph::new(cat.lines()), centred);
        }

        let busy = self.stream.is_some();
        let keys = if let Some(message) = self.flash {
            format!("  {message}")
        } else if status.width >= 64 {
            let first = if busy { "Esc stop" } else { "Tab models" };
            format!("  {first} · ^H history · ^N new · ^C quit")
        } else {
            let first = if busy { "Esc stop" } else { "Tab model" };
            format!("  {first} · ^H hist · ^N new")
        };
        let bar = Line::from(vec![
            Span::styled(
                format!(" {} ", MODELS[self.model].id),
                Style::new().add_modifier(Modifier::REVERSED),
            ),
            Span::styled(keys, Style::new().fg(Color::DarkGray)),
        ]);
        frame.render_widget(bar, status);

        if side_width == 0 {
            return;
        }
        let history = &self.state.history;
        match self.drawer {
            Some(Drawer::Models(selected)) => {
                drawer::draw_models(frame, panel, selected, self.model, |i| self.model_status(i));
            }
            Some(Drawer::History(selected)) => {
                drawer::draw_history(frame, panel, Some(selected), history);
            }
            None => drawer::draw_history(frame, panel, None, history),
        }
    }

    fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        while !self.quit {
            self.receive();
            terminal.draw(|frame| self.draw(frame))?;
            // Wake up often only while something is arriving from the network.
            let busy = self.stream.is_some() || self.status.contains(&Status::Checking);
            let wait = if busy { 50 } else { 500 };
            if !event::poll(Duration::from_millis(wait))? {
                continue;
            }
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
                Event::Paste(text) if self.drawer.is_none() => {
                    let text = text.replace("\r\n", "\n").replace('\r', "\n");
                    self.input.insert_str(text);
                }
                _ => {}
            }
        }
        // Keep what had arrived of an answer still streaming.
        self.cancel();
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    // Bracketed paste keeps a pasted snippet from being sent line by line.
    let result =
        execute!(io::stdout(), EnableBracketedPaste).and_then(|()| App::new().run(&mut terminal));
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(question: &str, follow_up: bool, notes: &[&str]) -> Item {
        Item {
            question: question.into(),
            after: follow_up.then(|| "q1".into()),
            answer: "answer".into(),
            notes: notes.iter().map(|n| n.to_string()).collect(),
            ..Item::default()
        }
    }

    #[test]
    fn context_lasts_for_one_follow_up() {
        let first = context_after(None, &item("q1", false, &[]), true);
        assert_eq!(first.as_ref().map(|e| e.question.as_str()), Some("q1"));

        // A follow-up that fails or is stopped keeps the context for a retry.
        let failed = item("q2", true, &["HTTP 500"]);
        assert_eq!(context_after(first.clone(), &failed, true), first);
        assert_eq!(
            context_after(first.clone(), &item("q2", true, &[]), false),
            first
        );

        assert_eq!(context_after(first, &item("q2", true, &[]), true), None);
        assert_eq!(context_after(None, &failed, false), None);
    }
}
