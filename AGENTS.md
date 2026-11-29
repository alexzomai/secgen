# AGENTS.md

secgen is a Rust tool: `secgen <name> [--days <n>]` opens Neovim and saves what was typed to `~/secrets/<name>.txt`. The first run asks the user about auto-delete; if enabled, new files expire after 30 days and secgen adds a cleanup every 12 hours to the user's crontab. Do not answer that question for them. `secgen <path/to/file>...` moves existing files into `~/secrets`.

## If you were asked to install secgen

1. Check that `cargo` and `nvim` are available. If something is missing, tell the user how to install it and ask for permission before installing system packages.
2. Run `cargo install --git https://github.com/alexzomai/secgen --root ~/.local`.
3. Check that `~/.local/bin` is in `PATH` (if not, suggest what to add) and that `secgen --help` works.
4. Check that the `crontab` command is available and the cron daemon is running. It is needed only for scheduled auto-delete; ask before installing or enabling it.
5. Do not run `secgen <name>` or `secgen --setup`. Tell the user that the first run will ask about auto-delete.
6. Follow the rules below for handling secrets. Do not read any files in `~/secrets` during installation.

## If you were asked to update secgen

Run `cargo install --git https://github.com/alexzomai/secgen --root ~/.local --force`, then check that `secgen --help` works. The installation rules about `--setup` and `~/secrets` apply here too.

## If you were given a path to a secret

- Read only the file whose path you were given. Do not browse anything else in `~/secrets`.
- The format is free-form: it is a note from a human.
- Do not print the contents to the chat, logs or reports. Do not copy secrets into repositories, commits or temporary files.
- Where possible, pass the value to a program through stdin or by substitution from the file, without displaying it. Do not paste the secret into the text of a command.
- Do not modify or delete the file unless asked.
- If the file is missing, it may have expired. Ask the human to create it again.
- `secgen <name>` is interactive and meant to be run by a human. If you need a secret, ask them to run it.
- Do not run `secgen <path>` unless asked: it removes the original file.

## If you are changing the code

- All code is in `src/main.rs` and there are no external dependencies. Do not add any without a real need.
- The code must build with Rust 1.75 (`rust-version` in `Cargo.toml`). Keep `Cargo.lock` at version 3.
- Before committing: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`.
- Test manually with a temporary `HOME` so the real `~/secrets` is not touched. `HOME` does not isolate the crontab: put a fake `crontab` first in `PATH`.
- User-facing messages and documentation are written in English.
- Do not weaken the protections: modes `0700` and `0600`, `nvim --clean`, disabled swap, backup, undo and shada, editing through a draft.
- Secret contents must never reach stdout, stderr or process arguments.
- If behavior changes, update `README.md` and this file.
