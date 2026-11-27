use std::env;
use std::error::Error;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{self, Command};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "\
secgen <название>

Открывает Neovim и сохраняет введённое в ~/secrets/<название>.txt.
Если файл уже есть, он открывается на редактирование.
Выйти без сохранения: :q! (или :cq, чтобы отменить даже после :w).";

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

    let home = env::var_os("HOME").ok_or("не задана переменная HOME")?;
    let dir = Path::new(&home).join("secrets");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    fs::set_permissions(&dir, Permissions::from_mode(0o700))?;

    let target = dir.join(format!("{name}.txt"));
    // Редактируется черновик: отменённая правка не оставляет и не портит файл.
    let draft = dir.join(format!(".{name}.{}.txt", process::id()));
    let result = edit(&draft, &target);
    // После успешного сохранения черновика уже нет.
    let _ = fs::remove_file(&draft);
    result?;
    println!("{}", target.display());
    Ok(())
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name.starts_with(['.', '-']) || name.contains('/') {
        return Err("название не может содержать / или начинаться с . и -".into());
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

    // --clean: без пользовательского конфига и плагинов, чтобы секрет не ушёл
    // в автодополнение или историю. -n и -i NONE отключают swap и shada.
    let status = Command::new("nvim")
        .args(["--clean", "-n", "-i", "NONE"])
        .args(["-c", "set nobackup nowritebackup noundofile"])
        .arg("--")
        .arg(draft)
        .status()
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => "Neovim не установлен (команда nvim не найдена)".to_string(),
            _ => format!("не удалось запустить nvim: {e}"),
        })?;
    if !status.success() {
        return Err("nvim завершился с ошибкой, изменения не сохранены".into());
    }

    if fs::read(draft)?.trim_ascii().is_empty() {
        return Err("пусто, файл не создан и не изменён".into());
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
