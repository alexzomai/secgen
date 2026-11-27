use std::env;
use std::error::Error;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{self, Command};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "\
secgen <name>

Opens Neovim and saves what you type to ~/secrets/<name>.txt.
An existing file is opened for editing.
Quit without saving: :q! (or :cq to cancel even after :w).";

fn main() {
    if let Err(e) = run(env::args().skip(1).collect()) {
        eprintln!("secgen: {e}");
        process::exit(1);
    }
}

fn run(args: Vec<String>) -> Result<()> {
    let name = match args.as_slice() {
        [a] if a == "-h" || a == "--help" => {
            println!("{USAGE}");
            return Ok(());
        }
        [name] => name.strip_suffix(".txt").unwrap_or(name),
        _ => return Err(USAGE.into()),
    };
    check_name(name)?;

    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    let dir = Path::new(&home).join("secrets");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    fs::set_permissions(&dir, Permissions::from_mode(0o700))?;

    let target = dir.join(format!("{name}.txt"));
    // Edit a draft: a cancelled edit neither leaves nor damages a file.
    let draft = dir.join(format!(".{name}.{}.txt", process::id()));
    let result = edit(&draft, &target);
    // After a successful save the draft no longer exists.
    let _ = fs::remove_file(&draft);
    result?;
    println!("{}", target.display());
    Ok(())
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

    if fs::read(draft)?.trim_ascii().is_empty() {
        return Err("empty, no file was created or changed".into());
    }
    fs::set_permissions(draft, Permissions::from_mode(0o600))?;
    fs::rename(draft, target)?;
    Ok(())
}

fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(data)
}
