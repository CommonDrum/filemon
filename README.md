<div align="center">

# filemon

**A quick code reference in your terminal, using Claude, OpenAI or DeepSeek.**<br>
Ask, glance, get back to work.

<img src="docs/answer.png" alt="filemon showing a highlighted Rust answer, with the history panel and the kitten on the right" width="850">

</div>

## Run

You need Rust 1.89 or newer.

```sh
cargo run --release
# or install it on your PATH
cargo install --path .
```

Set a key for at least one provider:

```sh
export ANTHROPIC_API_KEY=...
export OPENAI_API_KEY=...
export DEEPSEEK_API_KEY=...
```

## How it works

A conversation is at most two questions: one, and a follow-up that is sent with
the first question and its answer. After that, or on Ctrl+N, the next question
starts fresh. The input box says which one you are about to ask.

The answers box shows only the current conversation: a new question or Ctrl+N
clears it. Look up older answers in history.

## Keys

| Key                 | Action                          |
|---------------------|---------------------------------|
| Enter               | ask                             |
| Alt+Enter / Ctrl+J  | new line                        |
| Ctrl+N              | clear and start a new question  |
| Tab                 | open or close the model list    |
| Ctrl+H              | select from history, or go back |
| Up, Down, Enter     | move and choose in a drawer     |
| PgUp, PgDn, Up, Down| scroll answers                  |
| Esc                 | close drawer / stop the answer  |
| Ctrl+C              | quit                            |

In the model drawer, green models have a working key; greyed ones cannot be
chosen. While history is selected, the answers box shows the saved question and answer
(PgUp/PgDn scroll it). Enter puts the question back in the input box; `c` copies the
answer (using `clip.exe`, `wl-copy` or `xclip`); `d` deletes the
selected entry at once, with no undo; Esc returns to the current answers. History stays visible in the side column when the
terminal is at least 80 columns wide.

Ctrl+Backspace also opens history in many terminals, because they send the same
code as Ctrl+H.

## History

Past questions stay in the side column. Select one to read its answer again.

<div align="center">
<img src="docs/history.png" alt="An older Python answer opened from history" width="850">
</div>

## Remembered between runs

The chosen model and your last 200 questions with their answers are saved in
`~/.config/filemon/state.json`, readable only by you. Delete the file to forget.
Pasted code or secrets end up there too. Asking the same question again keeps
only the newest good answer.

## Change things

- Models: `MODELS` in `src/api.rs`
- System prompt: `SYSTEM_PROMPT` in `src/api.rs`
- Colour theme: `Renderer::new` in `src/render.rs`
- The kitten: `src/cat.rs` (large at 100x30, small at 80x22, else hidden)
