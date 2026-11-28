//! What is remembered between runs: the chosen model, past questions and their
//! answers. History is only for the user to read; it is never sent on its own.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const HISTORY_LIMIT: usize = 200;

/// One past question and what came back.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Item {
    pub question: String,
    /// For a follow-up, the question it followed.
    pub after: Option<String>,
    pub model: String,
    pub answer: String,
    /// Errors and warnings shown under the answer.
    pub notes: Vec<String>,
}

impl Item {
    fn same_question(&self, other: &Item) -> bool {
        self.question == other.question && self.after == other.after
    }

    fn has_good_answer(&self) -> bool {
        !self.answer.is_empty() && self.notes.is_empty()
    }

    fn to_json(&self) -> Value {
        json!({
            "question": self.question,
            "after": self.after,
            "model": self.model,
            "answer": self.answer,
            "notes": self.notes,
        })
    }

    /// A plain string is a question saved before answers were kept.
    fn from_json(v: &Value) -> Option<Self> {
        let text = |v: &Value| v.as_str().map(str::to_owned);
        if let Some(question) = text(v) {
            return Some(Self {
                question,
                ..Self::default()
            });
        }
        Some(Self {
            question: text(&v["question"])?,
            after: text(&v["after"]),
            model: text(&v["model"]).unwrap_or_default(),
            answer: text(&v["answer"]).unwrap_or_default(),
            notes: v["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(text)
                .collect(),
        })
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct State {
    pub model: Option<String>,
    /// Oldest first.
    pub history: Vec<Item>,
}

impl State {
    pub fn path() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
        Some(config.join("filemon").join("state.json"))
    }

    /// A missing or unreadable file just means nothing is remembered yet.
    pub fn load(path: &Path) -> Self {
        let Some(v) = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        else {
            return Self::default();
        };
        Self {
            model: v["model"].as_str().map(str::to_owned),
            history: v["history"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Item::from_json)
                .collect(),
        }
    }

    /// Writes a private file, replacing the old one in a single step.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension(format!("tmp{}", std::process::id()));
        let history: Vec<Value> = self.history.iter().map(Item::to_json).collect();
        let body = json!({"model": self.model, "history": history});
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)?
            .write_all(body.to_string().as_bytes())?;
        fs::rename(temp, path)
    }

    /// Makes a question the newest one as it is asked. Asking it again keeps
    /// the old answer until a new one arrives.
    pub fn begin(&mut self, asked: Item) {
        let old = self.history.iter().position(|i| i.same_question(&asked));
        let item = old.map_or(asked, |at| self.history.remove(at));
        self.history.push(item);
        let excess = self.history.len().saturating_sub(HISTORY_LIMIT);
        self.history.drain(..excess);
    }

    pub fn remove(&mut self, unwanted: &Item) {
        self.history.retain(|i| !i.same_question(unwanted));
    }

    /// Stores what came back. A failed retry never replaces a good answer.
    pub fn finish(&mut self, answered: Item) {
        if let Some(item) = self.history.iter_mut().find(|i| i.same_question(&answered))
            && (answered.has_good_answer() || !item.has_good_answer())
        {
            *item = answered;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(question: &str, answer: &str, notes: &[&str]) -> Item {
        Item {
            question: question.into(),
            model: "m".into(),
            answer: answer.into(),
            notes: notes.iter().map(|n| n.to_string()).collect(),
            ..Item::default()
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("filemon-{name}-{}", std::process::id()));
        dir.join("state.json")
    }

    #[test]
    fn questions_and_answers_survive_a_restart() {
        let path = temp("restart");
        assert_eq!(State::load(&path), State::default());

        let mut state = State {
            model: Some("deepseek-flash".into()),
            ..State::default()
        };
        for question in ["a", "b\nsecond line"] {
            state.begin(item(question, "", &[]));
            state.finish(item(question, "```sh\nls\n```", &[]));
        }
        state.save(&path).unwrap();

        assert_eq!(State::load(&path), state);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn asking_again_keeps_the_good_answer_until_a_new_one() {
        let mut state = State::default();
        state.begin(item("q", "", &[]));
        state.finish(item("q", "first", &[]));
        state.begin(item("other", "", &[]));

        state.begin(item("q", "", &[]));
        assert_eq!(state.history.len(), 2);
        assert_eq!(state.history[1].answer, "first");

        state.finish(item("q", "", &["HTTP 500"]));
        assert_eq!(state.history[1].answer, "first");
        state.finish(item("q", "second", &[]));
        assert_eq!(state.history[1].answer, "second");
    }

    #[test]
    fn removes_only_the_chosen_entry() {
        let mut state = State::default();
        state.begin(item("a", "", &[]));
        state.begin(item("b", "", &[]));
        state.remove(&item("a", "", &[]));
        assert_eq!(state.history, [item("b", "", &[])]);
        // An answer that arrives late does not bring it back.
        state.finish(item("a", "late", &[]));
        assert_eq!(state.history.len(), 1);
    }

    #[test]
    fn reads_history_saved_without_answers() {
        let path = temp("old");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"model":"m","history":["old question"]}"#).unwrap();

        let state = State::load(&path);
        assert_eq!(state.history[0].question, "old question");
        assert!(state.history[0].answer.is_empty());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
