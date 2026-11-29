use std::env;
use std::error::Error;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, BufRead, ErrorKind, IsTerminal, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const DEFAULT_DAYS: u32 = 30;
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
/// Marks our crontab line; to the shell that runs it, this is a comment.
const CRON_TAG: &str = "# secgen-prune";
/// Expiry files of moved non-.txt files: `.<file><suffix>`.
const FILE_MARKER: &str = ".file-expires";

const USAGE: &str = "\
secgen <name> [--days <n>]
secgen <path/to/file>... [--days <n>]
secgen --setup
secgen --prune

Opens Neovim and saves what you type to ~/secrets/<name>.txt.
An existing file is opened for editing.
Quit without saving: :q! (or :cq to cancel even after :w).

An argument containing / is a path: that file is moved to ~/secrets under its own
name, without opening the editor. For the current directory write ./<file>.
Several paths can be given at once.

The first run asks whether to delete secrets automatically; --setup asks again.
If enabled, a new file lives for 30 days and secgen adds a cleanup every 12 hours to
your crontab. --days <n> sets the lifetime either way. For an existing file it
restarts the countdown; without it the expiry date is kept.
Expired files are also deleted on every run (--prune only deletes).";

fn main() {
    if let Err(e) = run(env::args().skip(1).collect()) {
        eprintln!("secgen: {e}");
        process::exit(1);
    }
}

fn run(args: Vec<String>) -> Result<()> {
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["-h" | "--help"] => {
            println!("{USAGE}");
            return Ok(());
        }
        ["--setup"] => return setup(),
        ["--prune"] => return prune(&secrets_dir()?, now()?),
        _ => {}
    }
    let mut days = None;
    if let Some(at) = args.iter().position(|&arg| arg == "--days") {
        let value = args.get(at + 1).ok_or(USAGE)?;
        days = Some(parse_days(value)?);
        args.drain(at..=at + 1);
    }
    if args.is_empty() || args.iter().any(|arg| arg.starts_with('-')) {
        return Err(USAGE.into());
    }
    // Names cannot contain a slash, so such an argument can only be a path.
    if args.iter().all(|arg| arg.contains('/')) {
        return import_all(&args, days);
    }
    // Only paths can be given several at a time.
    let [name] = args[..] else {
        return Err(USAGE.into());
    };
    let name = name.strip_suffix(".txt").unwrap_or(name);
    check_name(name)?;

    let (dir, autodelete) = prepare()?;
    let target = dir.join(format!("{name}.txt"));
    let marker = marker_path(&dir, name);
    let existed = target.try_exists()?;
    // Read before editing: another run may prune the file in the meantime.
    let old_expiry = if existed { read_expiry(&marker)? } else { None };
    // Edit a draft: a cancelled edit neither leaves nor damages a file.
    let draft = dir.join(format!(".{name}.{}.txt", process::id()));
    let result = edit(&draft, &target);
    // After a successful save the draft no longer exists.
    let _ = fs::remove_file(&draft);
    result?;

    let default_days = (autodelete && !existed).then_some(DEFAULT_DAYS);
    let days = days.or(default_days);
    if finish(&marker, &target, days, old_expiry, autodelete)? {
        ensure_schedule(autodelete);
    }
    Ok(())
}

/// Moves the files one by one: a failed file does not stop the others.
fn import_all(sources: &[&str], days: Option<u32>) -> Result<()> {
    let (dir, autodelete) = prepare()?;
    let (mut failed, mut expiring) = (0, false);
    for source in sources {
        match import(&dir, Path::new(source), days, autodelete) {
            Ok(expires) => expiring |= expires,
            Err(e) => {
                eprintln!("secgen: {e}");
                failed += 1;
            }
        }
    }
    if expiring {
        ensure_schedule(autodelete);
    }
    match failed {
        0 => Ok(()),
        _ => Err(format!("{failed} of {} files failed", sources.len()).into()),
    }
}

/// Moves an existing file into the secrets directory. Returns whether it expires.
fn import(dir: &Path, source: &Path, days: Option<u32>, autodelete: bool) -> Result<bool> {
    let shown = source.display();
    // A moved symlink would leave the secret itself where it was.
    let metadata = fs::symlink_metadata(source).map_err(|e| format!("{shown}: {e}"))?;
    if !metadata.is_file() {
        return Err(format!("{shown}: not a regular file").into());
    }
    let name = source
        .file_name()
        .and_then(|file| file.to_str())
        .ok_or("the file name is not valid UTF-8")?;
    // Hidden files such as .env become visible secrets.
    let name = name.trim_start_matches('.');
    check_name(name)?;

    let resolved = fs::canonicalize(source)?;
    if resolved.starts_with(fs::canonicalize(dir)?) {
        return Err(format!("{shown}: already in {}", dir.display()).into());
    }
    let data = fs::read(source).map_err(|e| format!("{shown}: {e}"))?;
    if is_blank(&data) {
        return Err(format!("{shown}: empty, not moved").into());
    }
    let target = move_file(source, dir, name, &data)?;
    let file = target
        .file_name()
        .and_then(|file| file.to_str())
        .ok_or("the file name is not valid UTF-8")?;
    let marker = match file.strip_suffix(".txt") {
        Some(name) => marker_path(dir, name),
        None => dir.join(format!(".{file}{FILE_MARKER}")),
    };

    let days = days.or(autodelete.then_some(DEFAULT_DAYS));
    finish(&marker, &target, days, None, autodelete)
}

/// Copies and then removes, which also works across file systems.
/// Never overwrites a secret, and keeps the source unless the copy is complete.
fn move_file(source: &Path, dir: &Path, name: &str, data: &[u8]) -> Result<PathBuf> {
    let (mut file, target) = create_free(dir, name)?;
    let moved = file
        .write_all(data)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::remove_file(source));
    if let Err(e) = moved {
        let _ = fs::remove_file(&target);
        return Err(format!("failed to move {}: {e}", source.display()).into());
    }
    Ok(target)
}

/// Creates `name` in `dir`, or `name-2`, `name-3` and so on if it is taken.
/// Dropped files often share a name, for example after sanitizing.
fn create_free(dir: &Path, name: &str) -> Result<(File, PathBuf)> {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) => name.split_at(dot),
        None => (name, ""),
    };
    for number in 1..1000 {
        let target = match number {
            1 => dir.join(name),
            _ => dir.join(format!("{stem}-{number}{extension}")),
        };
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&target)
        {
            Ok(file) => return Ok((file, target)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", target.display()).into()),
        }
    }
    Err(format!("too many files named like {name}, nothing was moved").into())
}

/// Creates the directory, asks the first-run question and deletes expired files.
fn prepare() -> Result<(PathBuf, bool)> {
    let dir = create_secrets_dir()?;
    let autodelete = match read_autodelete(&dir)? {
        Some(choice) => choice,
        None => ask_autodelete(&dir)?,
    };
    // A failed cleanup must not prevent saving a new secret.
    if let Err(e) = prune(&dir, now()?) {
        eprintln!("secgen: cleanup failed: {e}");
    }
    Ok((dir, autodelete))
}

/// Sets the expiry date of a saved secret and prints its path.
/// Returns whether the secret has an expiry date.
fn finish(
    marker: &Path,
    target: &Path,
    days: Option<u32>,
    old_expiry: Option<u64>,
    autodelete: bool,
) -> Result<bool> {
    let expiry = match days {
        Some(days) => Some(now()? + u64::from(days) * SECONDS_PER_DAY),
        None => old_expiry,
    };
    match expiry {
        Some(expiry) => {
            write_expiry(marker, expiry).map_err(|e| {
                format!(
                    "saved to {}, but the expiry date was not set: {e}",
                    target.display()
                )
            })?;
            let left = expiry.saturating_sub(now()?).div_ceil(SECONDS_PER_DAY);
            eprintln!("expires in {left} days");
            if !autodelete {
                eprintln!(
                    "auto-delete is off: it is deleted on the first run of secgen after that"
                );
            }
        }
        None => eprintln!("no expiry date"),
    }
    println!("{}", target.display());
    Ok(expiry.is_some())
}

/// Adds the crontab entry if auto-delete is on. The secrets are already saved,
/// so a cron problem is only a warning.
fn ensure_schedule(autodelete: bool) {
    if autodelete {
        if let Err(e) = schedule_prune() {
            warn_no_schedule(&*e);
        }
    }
}

fn create_secrets_dir() -> Result<PathBuf> {
    let dir = secrets_dir()?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    fs::set_permissions(&dir, Permissions::from_mode(0o700))?;
    Ok(dir)
}

/// The saved answer to the auto-delete question, if it was ever given.
fn read_autodelete(dir: &Path) -> Result<Option<bool>> {
    let path = dir.join(".autodelete");
    match fs::read_to_string(&path) {
        Ok(text) => match text.trim() {
            "on" => Ok(Some(true)),
            "off" => Ok(Some(false)),
            _ => Err(format!("invalid {}, run secgen --setup", path.display()).into()),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn ask_autodelete(dir: &Path) -> Result<bool> {
    let stdin = io::stdin();
    if !stdin.is_terminal() {
        return Err("run secgen in a terminal to choose the auto-delete setting".into());
    }
    let choice = loop {
        eprint!("Delete secrets automatically after {DEFAULT_DAYS} days? [y/n]: ");
        let mut answer = String::new();
        if stdin.lock().read_line(&mut answer)? == 0 {
            return Err("no answer, nothing was changed".into());
        }
        // No default: deleting files needs an explicit yes.
        match answer.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => break true,
            "n" | "no" => break false,
            _ => {}
        }
    };
    let value: &[u8] = if choice { b"on" } else { b"off" };
    let path = dir.join(".autodelete");
    match fs::remove_file(&path) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        _ => write_private(&path, value)?,
    }
    eprintln!("saved, change it later with secgen --setup");
    Ok(choice)
}

fn setup() -> Result<()> {
    let enabled = ask_autodelete(&create_secrets_dir()?)?;
    // An explicit choice replaces our entry, even one that was commented out.
    let removed = update_crontab(without_entry);
    if enabled {
        if let Err(e) = removed.and_then(|_| schedule_prune()) {
            warn_no_schedule(&*e);
        }
    } else {
        eprintln!("files that already have an expiry date keep it");
        match removed {
            Ok(true) => eprintln!("removed the cleanup from your crontab"),
            Ok(false) => {}
            // Without cron there is no entry to remove.
            Err(e) => eprintln!("secgen: warning: crontab was not changed: {e}"),
        }
    }
    Ok(())
}

fn warn_no_schedule(error: &dyn Error) {
    eprintln!("secgen: warning: scheduled cleanup is not set up: {error}");
    eprintln!("secgen: expired files are deleted only when you run secgen");
}

fn parse_days(value: &str) -> Result<u32> {
    match value.parse() {
        Ok(days) if days > 0 => Ok(days),
        _ => Err("--days needs a whole number of days, 1 or more".into()),
    }
}

fn secrets_dir() -> Result<PathBuf> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(Path::new(&home).join("secrets"))
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

/// The expiry date of `<name>.txt` is kept next to it, as Unix seconds.
fn marker_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(".{name}.expires"))
}

fn read_expiry(marker: &Path) -> Result<Option<u64>> {
    match fs::read_to_string(marker) {
        Ok(text) => {
            Ok(Some(text.trim().parse().map_err(|_| {
                format!("invalid expiry file: {}", marker.display())
            })?))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn write_expiry(marker: &Path, expiry: u64) -> io::Result<()> {
    // Replaced atomically: a half-written number would read as a past date.
    let draft = marker.with_extension(format!("{}.tmp", process::id()));
    let result = write_private(&draft, expiry.to_string().as_bytes())
        .and_then(|()| fs::rename(&draft, marker));
    let _ = fs::remove_file(&draft);
    result
}

/// Deletes expired secrets. Files without an expiry date are never touched.
fn prune(dir: &Path, now: u64) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let file = entry?.file_name();
        let Some(hidden) = file.to_str().and_then(|f| f.strip_prefix('.')) else {
            continue;
        };
        let target = if let Some(name) = hidden.strip_suffix(FILE_MARKER) {
            dir.join(name)
        } else if let Some(name) = hidden.strip_suffix(".expires") {
            dir.join(format!("{name}.txt"))
        } else {
            continue;
        };
        let marker = dir.join(&file);
        if target.try_exists()? {
            match read_expiry(&marker) {
                Ok(Some(expiry)) if expiry <= now => {
                    fs::remove_file(&target)?;
                    eprintln!("deleted expired {}", target.display());
                }
                Ok(_) => continue,
                Err(e) => {
                    eprintln!("secgen: {e}");
                    continue;
                }
            }
        }
        // The secret is gone, so its expiry date must not outlive it.
        fs::remove_file(&marker)?;
    }
    Ok(())
}

/// Adds a `secgen --prune` that runs every 12 hours to the user's crontab.
fn schedule_prune() -> Result<()> {
    let exe = env::current_exe()?;
    let exe = exe
        .to_str()
        .filter(|path| !path.contains(['\'', '%', '\n']))
        .ok_or("the path to secgen cannot be written to a crontab")?;
    let line = format!("0 */12 * * * '{exe}' --prune >/dev/null 2>&1 {CRON_TAG}");
    if update_crontab(|current| with_entry(current, &line))? {
        eprintln!("added a cleanup every 12 hours to your crontab");
    }
    Ok(())
}

/// Applies `change` to the user's crontab. Returns whether it was rewritten.
fn update_crontab(change: impl Fn(&str) -> Option<String>) -> Result<bool> {
    let output = Command::new("crontab")
        .arg("-l")
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => "cron is not installed (crontab command not found)".to_string(),
            _ => format!("failed to run crontab: {e}"),
        })?;
    let current = if output.status.success() {
        // A lossy conversion would corrupt the user's other entries.
        String::from_utf8(output.stdout).map_err(|_| "the crontab is not valid UTF-8")?
    } else {
        let error = String::from_utf8_lossy(&output.stderr);
        // Writing after any other failure could wipe an existing crontab.
        if !error.contains("no crontab for") {
            return Err(format!("crontab -l failed: {}", error.trim()).into());
        }
        String::new()
    };

    let Some(updated) = change(&current) else {
        return Ok(false);
    };
    let mut child = Command::new("crontab")
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()?;
    // The pipe closes at the end of this statement, so crontab gets EOF.
    let sent = child
        .stdin
        .take()
        .ok_or("no stdin for crontab")?
        .write_all(updated.as_bytes());
    if !child.wait()?.success() {
        return Err("crontab rejected the changes".into());
    }
    sent?;
    Ok(true)
}

fn is_our_entry(line: &str) -> bool {
    line.trim_end().ends_with(CRON_TAG)
}

/// Returns the crontab without our entries, or `None` if it has none.
fn without_entry(current: &str) -> Option<String> {
    current.lines().any(is_our_entry).then(|| {
        current
            .split_inclusive('\n')
            .filter(|line| !is_our_entry(line))
            .collect()
    })
}

/// Returns the new crontab, or `None` if nothing has to change.
fn with_entry(current: &str, line: &str) -> Option<String> {
    // A commented out entry means the user turned the cleanup off.
    if current
        .lines()
        .any(|l| l == line || (is_our_entry(l) && l.trim_start().starts_with('#')))
    {
        return None;
    }
    // Any other entry of ours points to an old location of the binary.
    let mut updated = without_entry(current).unwrap_or_else(|| current.to_string());
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(line);
    updated.push('\n');
    Some(updated)
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name.starts_with(['.', '-']) || name.contains('/') {
        return Err("name cannot contain / or start with . or -".into());
    }
    Ok(())
}

fn edit(draft: &Path, target: &Path) -> Result<()> {
    let old = match fs::read(target) {
        Ok(data) => data,
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    write_private(draft, &old)?;

    // --clean: no user config or plugins, so the secret cannot leak into
    // completion or history. -n and -i NONE disable swap and shada.
    let status = Command::new("nvim")
        .args(["--clean", "-n", "-i", "NONE"])
        .args(["-c", "set nobackup nowritebackup noundofile"])
        .arg("--")
        .arg(draft)
        .status()
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => "Neovim is not installed (nvim command not found)".to_string(),
            _ => format!("failed to start nvim: {e}"),
        })?;
    if !status.success() {
        return Err("nvim exited with an error, changes were not saved".into());
    }

    if is_blank(&fs::read(draft)?) {
        return Err("empty, no file was created or changed".into());
    }
    fs::set_permissions(draft, Permissions::from_mode(0o600))?;
    fs::rename(draft, target)?;
    Ok(())
}

fn is_blank(data: &[u8]) -> bool {
    data.iter().all(u8::is_ascii_whitespace)
}

fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(data)
}
