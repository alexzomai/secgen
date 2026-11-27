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
3. Check that ~/.local/bin is in PATH (if not, suggest what to add) and that secgen --help works. Do not run secgen --setup: tell me that the first run will ask about auto-delete.
4. Read AGENTS.md from the repository and follow its rules for handling secrets. Do not read any files in ~/secrets now.
```

### Manually

You need Linux or another Unix, Rust and Neovim. Cron is needed to delete expired secrets on schedule.

```bash
cargo install --git https://github.com/alexzomai/secgen --root ~/.local
```

`~/.local/bin` must be in your `PATH`.

## Usage

- `secgen db-prod` creates `~/secrets/db-prod.txt`, or opens it if it already exists.
- `:wq` saves.
- `:q!` quits without saving, `:cq` cancels changes even after `:w`.
- An empty file is not saved.

## Auto-delete

The first run asks whether to delete secrets automatically:

```console
$ secgen db-prod
Delete secrets automatically after 30 days? [y/n]:
```

Change the answer at any time with `secgen --setup`.

| | `y` | `n` |
|---|---|---|
| Lifetime of a new file | 30 days | unlimited |
| Cleanup in your crontab every 12 hours | added | not added |

`--days` sets the lifetime of a particular file with either answer:

```bash
secgen db-prod --days 7
```

- Editing a file keeps its expiry date. `--days` restarts the countdown from now.
- Expired files are deleted every time you run `secgen`. `secgen --prune` only deletes them.
- With auto-delete on, `secgen` also adds a `secgen --prune` that runs every 12 hours to your crontab. Your other entries are kept. Turning it off removes the entry, but files that already have an expiry date keep it.
- Scheduled cleanup needs cron to be installed and running, for example `cronie` on Arch (`sudo systemctl enable --now cronie`). `secgen` warns you if the `crontab` command is missing, but does not check that the daemon is running.
- To stop only the scheduled cleanup, comment out the line ending in `# secgen-prune` (`crontab -e`). If you delete the line instead, the next save adds it again.
- The date is stored in `~/secrets/.<name>.expires`. Files without it, including those created by earlier versions, never expire. The answer to the first-run question is stored in `~/secrets/.autodelete`.

To put a secret on a server, SSH into it and run `secgen` there.

## Security

- `~/secrets` gets mode `0700`, files get `0600`.
- Neovim runs with `--clean`, without your config and plugins. Swap, backup, undo and shada are disabled.
- Files are stored in plain text, with no encryption. Any process running as your user, as well as root, can read them.
- If an agent prints a file's contents, the secret ends up in its context and logs.
- If the connection drops while you are editing, a draft named `.<name>.<number>.txt` may remain in `~/secrets`.
- To get rid of a secret before it expires, delete the file yourself.
