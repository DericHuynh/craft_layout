//! Filesystem and source navigation. All project paths are relative to a canonical root.
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    process::Command,
};

pub type Result<T> = std::result::Result<T, String>;
pub fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
pub fn relative(p: &Path) -> Result<()> {
    if p.as_os_str().is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("Enter a file path inside this project".into());
    }
    Ok(())
}
fn local(root: &Path, p: &Path) -> Result<PathBuf> {
    relative(p)?;
    let mut target = root.to_path_buf();
    for part in p.components() {
        target.push(part);
        match target.symlink_metadata() {
            Ok(m) if m.is_symlink() => {
                return Err(format!("Refusing symlink {}", target.display()));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => (),
        }
    }
    Ok(target)
}
pub fn read(root: &Path, p: &Path) -> Result<String> {
    let file = local(root, p)?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return Err("Expected a regular text file up to 32 MiB".into());
    }
    let body = fs::read_to_string(file).map_err(|e| e.to_string())?;
    if body.contains('\0') {
        return Err("Cannot edit binary data".into());
    }
    Ok(body)
}
pub fn save(root: &Path, p: &Path, original: Option<&str>, body: &str) -> Result<()> {
    let path = local(root, p)?;
    let parent = path.parent().unwrap();
    if original.is_none() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    if let Some(original) = original {
        if read(root, p)? != original {
            return Err(format!(
                "{} changed on disk. Save a copy or reload.",
                name(p)
            ));
        }
        file.as_file()
            .set_permissions(path.metadata().map_err(|e| e.to_string())?.permissions())
            .map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.to_string())?;
    } else {
        file.persist_noclobber(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub dir: bool,
}
pub fn children(root: &Path, dir: &Path) -> Vec<Entry> {
    let mut v = vec![];
    if !dir.as_os_str().is_empty() && local(root, dir).is_err() {
        return v;
    }
    for file in fs::read_dir(root.join(dir)).into_iter().flatten().flatten() {
        let Ok(t) = file.file_type() else { continue };
        if file.file_name() == ".git" || !(t.is_dir() || t.is_file()) {
            continue;
        }
        v.push(Entry {
            path: dir.join(file.file_name()),
            dir: t.is_dir(),
        });
    }
    v.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.path.cmp(&b.path)));
    v
}
#[cfg(test)]
pub fn files(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    walk_files(root, || false)
}
pub(super) fn walk_files<'a>(
    root: &'a Path,
    cancelled: impl Fn() -> bool + 'a,
) -> impl Iterator<Item = PathBuf> + 'a {
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| {
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some(".git" | "node_modules" | "target" | "dist" | ".venv")
                )
        })
        .build()
        .take_while(move |_| !cancelled())
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter_map(move |e| e.path().strip_prefix(root).ok().map(Path::to_owned))
}
/// Keep the same score/path ordering as a full sort while bounding work
/// and memory, including when a query is superseded near the end of a walk.
pub fn matching_files(root: &Path, query: &str, cancelled: impl Fn() -> bool) -> Vec<PathBuf> {
    let mut best = std::collections::BinaryHeap::new();
    if cancelled() {
        return vec![];
    }
    for path in walk_files(root, &cancelled) {
        if let Some(score) = fuzzy(&path.to_string_lossy(), query) {
            best.push((score, path));
            if best.len() > 150 {
                best.pop();
            }
        }
    }
    if cancelled() {
        return vec![];
    }
    best.into_sorted_vec().into_iter().map(|(_, p)| p).collect()
}

pub fn fuzzy(text: &str, q: &str) -> Option<usize> {
    let mut skip = 0;
    let mut letters = text.chars();
    for c in q.chars() {
        skip += letters.position(|x| x.eq_ignore_ascii_case(&c))?
    }
    Some(skip + text.len() / 4)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub label: String,
}
pub fn offset(text: &str, line: usize, col: usize) -> usize {
    let start = if line == 0 {
        0
    } else {
        text.match_indices('\n')
            .nth(line - 1)
            .map_or(text.len(), |(at, _)| at + 1)
    };
    let s = text[start..].split('\n').next().unwrap();
    start + s.char_indices().nth(col).map_or(s.len(), |(at, _)| at)
}
pub fn location(text: &str, at: usize) -> (usize, usize) {
    let prefix = &text[..text.floor_char_boundary(at.min(text.len()))];
    (
        prefix.matches('\n').count(),
        prefix.rsplit('\n').next().unwrap().chars().count(),
    )
}
pub fn outline(text: &str, p: &Path) -> Vec<Hit> {
    text.lines()
        .enumerate()
        .filter_map(|(line, s)| {
            let trimmed = s.trim_start();
            let decl = trimmed
                .trim_start_matches("pub ")
                .trim_start_matches("pub(crate) ")
                .trim_start_matches("async ")
                .trim_start_matches("export ");
            [
                "fn ",
                "struct ",
                "enum ",
                "impl ",
                "trait ",
                "mod ",
                "const ",
                "type ",
                "def ",
                "class ",
                "function ",
                "interface ",
                "func ",
                "# ",
                "## ",
            ]
            .iter()
            .any(|k| decl.starts_with(k))
            .then(|| Hit {
                path: p.to_owned(),
                line,
                column: s.len() - trimmed.len(),
                label: trimmed.trim_end_matches(" {").chars().take(90).collect(),
            })
        })
        .collect()
}
pub fn search(
    root: &Path,
    q: &str,
    open: impl AsRef<[(PathBuf, String)]>,
    cancelled: impl Fn() -> bool,
) -> Vec<Hit> {
    let open = open.as_ref();
    let mut hits = vec![];
    let mut visit = |path: &Path, text: &str| {
        for (line, s) in text.lines().enumerate() {
            if line % 1024 == 0 && cancelled() {
                return true;
            }
            if let Some(col) = s.find(q) {
                hits.push(Hit {
                    path: path.to_owned(),
                    line,
                    column: s[..col].chars().count(),
                    label: s.trim().chars().take(96).collect(),
                });
                if hits.len() == 300 {
                    return true;
                }
            }
        }
        false
    };
    for (p, s) in open {
        if visit(p, s) {
            return if cancelled() { vec![] } else { hits };
        }
    }
    for p in walk_files(root, &cancelled) {
        if cancelled() {
            break;
        }
        if !open.iter().any(|(f, _)| f == &p)
            && let Ok(body) = read(root, &p)
            && visit(&p, &body)
        {
            break;
        }
    }
    if cancelled() { vec![] } else { hits }
}

pub fn git(root: &Path, args: &[&str], file: Option<&Path>) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root).arg("--literal-pathspecs").args(args);
    if let Some(file) = file {
        relative(file)?;
        cmd.arg("--").arg(file);
    }
    let r = cmd.output().map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(String::from_utf8_lossy(&r.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&r.stdout).into_owned())
}
#[derive(Clone, Default, PartialEq)]
pub struct Repo {
    pub branch: String,
    pub changes: Vec<(String, PathBuf)>,
}
// Git searches parent directories and accepts a .git file for a linked
// worktree. Let Git decide on errors, bare repositories or explicit overrides.
fn may_have_repository(root: &Path) -> bool {
    if std::env::var_os("GIT_DIR").is_some() || !root.is_absolute() {
        return true;
    }
    root.ancestors().any(|dir| {
        let git = dir.join(".git");
        let marker = match git.metadata() {
            Ok(meta) if meta.is_dir() => git.join("HEAD"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => dir.join("HEAD"),
            _ => return true,
        };
        marker.try_exists().unwrap_or(true)
    })
}

pub fn status(root: &Path) -> Result<Repo> {
    if !may_have_repository(root) {
        return Err("Not a Git repository".into());
    }
    let data = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-bz",
            "--no-renames",
            "--untracked-files=all",
        ],
        None,
    )?;
    let prefix = git(root, &["rev-parse", "--show-prefix"], None)?;
    let mut rows = data.split_terminator('\0');
    let branch = rows
        .next()
        .unwrap_or("")
        .trim_start_matches("## ")
        .split("...")
        .next()
        .unwrap_or("")
        .to_string();
    let changes = rows
        .filter_map(|s| {
            let file = Path::new(s.get(3..)?)
                .strip_prefix(prefix.trim_end())
                .ok()?;
            Some((s.get(..2)?.into(), file.into()))
        })
        .collect();
    Ok(Repo { branch, changes })
}

#[test]
fn detect_git_metadata_in_ancestor_directories_and_linked_worktrees() {
    let tmp = tempfile::tempdir().unwrap();
    let nested = tmp.path().join("src");
    fs::create_dir(&nested).unwrap();
    let dot_git = tmp.path().join(".git");
    fs::write(&dot_git, "gitdir: ../repo/.git/worktrees/test\n").unwrap();
    assert!(may_have_repository(&nested));
    fs::remove_file(&dot_git).unwrap();
    fs::create_dir(&dot_git).unwrap();
    fs::write(dot_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    assert!(may_have_repository(&nested));
    assert!(may_have_repository(tmp.path()));
}
