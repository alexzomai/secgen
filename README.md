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
Install secgen on this machine by following
https://github.com/alexzomai/secgen/blob/main/AGENTS.md
```

### Manually

You need Linux or another Unix, Rust 1.75 or newer and Neovim. Cron is needed to delete expired secrets on schedule.

```bash
cargo install --git https://github.com/alexzomai/secgen --root ~/.local
```

`~/.local/bin` must be in your `PATH`.

## Updating

Run the install command again with `--force`:

```bash
cargo install --git https://github.com/alexzomai/secgen --root ~/.local --force
```

Your files in `~/secrets`, their expiry dates and your auto-delete choice are kept. Files saved without an expiry date still never expire.

## Usage

- `secgen db-prod` creates `~/secrets/db-prod.txt`, or opens it if it already exists.
- `:wq` saves.
- `:q!` quits without saving, `:cq` cancels changes even after `:w`.
- An empty file is not saved.

## Moving an existing file

Pass a path instead of a name:

```console
$ secgen ./report.pdf
expires in 30 days
/home/user/secrets/report.pdf
```

Several files can be moved at once, and `--days` applies to all of them:

```bash
secgen ./report.pdf ./screenshot.png --days 7
```

In terminals that paste a file's path on drag and drop, type `secgen `, drop one or more files and press Enter.

- Any argument containing `/` is treated as a path, so write `./key.pem` for a file in the current directory.
- The file is **moved**: the original is removed. It keeps its name and extension, except that leading dots are dropped (`.env` becomes `env`).
- An existing secret is never overwritten: the new file gets a number, such as `report-2.pdf`.
- Symlinks, directories and empty files are refused.
- If one file fails, the others are still moved and `secgen` exits with an error.
- Expiry works as for a new secret, including `--days`. With auto-delete on, the moved file is deleted when it expires.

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
- The date is stored in `~/secrets/.<name>.expires`, or in `.<file>.file-expires` for a moved file that is not `.txt`. Files without it, including those created by earlier versions, never expire. The answer to the first-run question is stored in `~/secrets/.autodelete`.

To put a secret on a server, SSH into it and run `secgen` there.

## Security

- `~/secrets` gets mode `0700`, files get `0600`.
- Neovim runs with `--clean`, without your config and plugins. Swap, backup, undo and shada are disabled.
- Files are stored in plain text, with no encryption. Any process running as your user, as well as root, can read them.
- If an agent prints a file's contents, the secret ends up in its context and logs.
- If the connection drops while you are editing, a draft named `.<name>.<number>.txt` may remain in `~/secrets`.
- To get rid of a secret before it expires, delete the file yourself.
