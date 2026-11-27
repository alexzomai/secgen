# AGENTS.md

secgen is a Rust tool: `secgen <name> [--days <n>]` opens Neovim and saves what was typed to `~/secrets/<name>.txt`. The first run asks the user about auto-delete; if enabled, new files expire after 30 days and secgen adds a cleanup every 12 hours to the user's crontab. Do not answer that question for them.

## If you were given a path to a secret

- Read only the file whose path you were given. Do not browse anything else in `~/secrets`.
- The format is free-form: it is a note from a human.
- Do not print the contents to the chat, logs or reports. Do not copy secrets into repositories, commits or temporary files.
- Where possible, pass the value to a program through stdin or by substitution from the file, without displaying it. Do not paste the secret into the text of a command.
- Do not modify or delete the file unless asked.
- If the file is missing, it may have expired. Ask the human to create it again.
- `secgen` is interactive and meant to be run by a human. If you need a secret, ask them to run `secgen <name>`.

## If you are changing the code

- All code is in `src/main.rs` and there are no external dependencies. Do not add any without a real need.
- Before committing: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`.
- Test manually with a temporary `HOME` so the real `~/secrets` is not touched. `HOME` does not isolate the crontab: put a fake `crontab` first in `PATH`.
- User-facing messages and documentation are written in English.
- Do not weaken the protections: modes `0700` and `0600`, `nvim --clean`, disabled swap, backup, undo and shada, editing through a draft.
- Secret contents must never reach stdout, stderr or process arguments.
- If behavior changes, update `README.md` and this file.
