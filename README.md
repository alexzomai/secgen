# secgen

A tiny tool for handing passwords and other secrets to agents as a file instead of pasting them into the chat.

`secgen <name>` opens Neovim. Write anything in free form, save, and you get a file path to give to the agent.

```console
$ secgen db-prod
/home/user/secrets/db-prod.txt
```

## Installation

### With an agent

Copy this prompt and give it to an agent on the machine where you need `secgen`:

```text
Install secgen from https://github.com/alexzomai/secgen on this machine.
1. Check that cargo and nvim are available. If something is missing, tell me how to install it and ask for permission before installing system packages.
2. Run: cargo install --git https://github.com/alexzomai/secgen --root ~/.local
3. Check that ~/.local/bin is in PATH (if not, suggest what to add) and that secgen --help works.
4. Read AGENTS.md from the repository and follow its rules for handling secrets. Do not read any files in ~/secrets now.
```

### Manually

You need Linux or another Unix, Rust and Neovim.

```bash
cargo install --git https://github.com/alexzomai/secgen --root ~/.local
```

`~/.local/bin` must be in your `PATH`.

## Usage

- `secgen db-prod` creates `~/secrets/db-prod.txt`, or opens it if it already exists.
- `:wq` saves.
- `:q!` quits without saving, `:cq` cancels changes even after `:w`.
- An empty file is not saved.

To put a secret on a server, SSH into it and run `secgen` there.

## Security

- `~/secrets` gets mode `0700`, files get `0600`.
- Neovim runs with `--clean`, without your config and plugins. Swap, backup, undo and shada are disabled.
- Files are stored in plain text, with no encryption. Any process running as your user, as well as root, can read them.
- If an agent prints a file's contents, the secret ends up in its context and logs.
- If the connection drops while you are editing, a draft named `.<name>.<number>.txt` may remain in `~/secrets`.
- Delete files you no longer need yourself.
