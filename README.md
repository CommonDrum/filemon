<div align="center">

# filemon

**A quick code reference in your terminal, using Claude, OpenAI or DeepSeek.**<br>
Ask, glance, get back to work.

<img src="docs/answer.png" alt="filemon showing a highlighted Rust answer, with the history panel and the kitten on the right" width="850">

</div>

## Run

Needs Rust 1.89 or newer, and a key for at least one provider in
`ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or `DEEPSEEK_API_KEY`.

```sh
cargo run --release      # or: cargo install --path .
```

## Use

Ask a question, with at most one follow-up. After that, or on Ctrl+N, you start
fresh.

| Key                | Action                       |
|--------------------|------------------------------|
| Enter              | ask                          |
| Alt+Enter / Ctrl+J | new line                     |
| Ctrl+N             | new question                 |
| Tab                | model list                   |
| Ctrl+H             | history                      |
| PgUp / PgDn        | scroll                       |
| Esc                | close list / stop the answer |
| Ctrl+C             | quit                         |

In history, Enter reuses a question, `c` copies the answer and `d` deletes it
(no undo).

<div align="center">
<img src="docs/history.png" alt="An older Python answer opened from history" width="850">
</div>

The chosen model and last 200 questions and answers, including anything you
paste, are saved in `~/.config/filemon/state.json`. Delete it to forget.

## Tweak

Models and system prompt are in `src/api.rs`, colours in `src/render.rs`, the
kitten in `src/cat.rs`.
