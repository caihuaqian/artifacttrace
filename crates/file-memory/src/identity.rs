use crate::error::{FileMemoryError, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub repo: String,
    pub path: String,
    pub absolute_path: PathBuf,
    pub repo_root: PathBuf,
    pub workspace_relative_path: String,
}

pub fn identify(workspace: &Path, file: &Path) -> Result<FileIdentity> {
    let workspace = workspace.canonicalize()?;
    let absolute = file.canonicalize()?;
    if !absolute.starts_with(&workspace) {
        return Err(FileMemoryError::OutsideWorkspace(absolute));
    }

    let start = absolute
        .parent()
        .ok_or_else(|| FileMemoryError::InvalidPath(absolute.clone()))?;
    let git_root = nearest_git_root(start, &workspace).unwrap_or_else(|| workspace.clone());
    let git_root = git_root.canonicalize()?;
    let relative = absolute
        .strip_prefix(&git_root)
        .map_err(|_| FileMemoryError::OutsideWorkspace(absolute.clone()))?;
    let workspace_relative = absolute
        .strip_prefix(&workspace)
        .map_err(|_| FileMemoryError::OutsideWorkspace(absolute.clone()))?;
    let path = normalize_relative(relative)?;
    let workspace_relative_path = normalize_relative(workspace_relative)?;
    let repo = read_remote(&git_root)
        .as_deref()
        .and_then(|remote| normalize_remote_at(remote, &git_root))
        .unwrap_or_else(|| fallback_repo_id(&git_root));

    Ok(FileIdentity {
        repo,
        path,
        absolute_path: absolute,
        repo_root: git_root,
        workspace_relative_path,
    })
}

/// Resolve a persisted locator without scanning or guessing. Any missing path,
/// rename, symlink escape, or identity mismatch is invalid.
pub(crate) fn resolve_persisted(
    workspace: &Path,
    workspace_relative_path: &str,
    expected_repo: &str,
    expected_path: &str,
) -> Result<FileIdentity> {
    let relative = parse_relative(workspace_relative_path)?;
    let workspace = workspace.canonicalize()?;
    let candidate = workspace.join(relative);
    let absolute = candidate.canonicalize()?;
    if !absolute.starts_with(&workspace) {
        return Err(FileMemoryError::OutsideWorkspace(absolute));
    }
    let identity = identify(&workspace, &absolute)?;
    if identity.repo != expected_repo
        || identity.path != expected_path
        || identity.workspace_relative_path != workspace_relative_path
    {
        return Err(FileMemoryError::InvalidPath(absolute));
    }
    Ok(identity)
}

fn parse_relative(value: &str) -> Result<PathBuf> {
    if value.is_empty() {
        return Err(FileMemoryError::InvalidPath(PathBuf::from(value)));
    }
    let path = Path::new(value);
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(FileMemoryError::InvalidPath(path.to_path_buf()));
    }
    Ok(path.to_path_buf())
}

fn nearest_git_root(start: &Path, workspace: &Path) -> Option<PathBuf> {
    let mut current = Some(start);
    while let Some(dir) = current {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        if dir == workspace {
            break;
        }
        current = dir.parent().filter(|parent| parent.starts_with(workspace));
    }
    None
}

fn read_remote(root: &Path) -> Option<String> {
    let (gitdir, common) = git_dirs(root)?;
    let mut remote = read_origin(&common.join("config"));
    if let Some(worktree_remote) = read_origin(&gitdir.join("config.worktree")) {
        remote = Some(worktree_remote);
    }
    remote
}

fn git_dirs(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let dot_git = root.join(".git");
    let gitdir = if dot_git.is_dir() {
        dot_git
    } else {
        let pointer = fs::read_to_string(&dot_git).ok()?;
        let path = pointer.trim().strip_prefix("gitdir:")?.trim();
        if Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else {
            root.join(path)
        }
    };
    let common = fs::read_to_string(gitdir.join("commondir"))
        .ok()
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
        .map(|path| {
            if Path::new(&path).is_absolute() {
                PathBuf::from(path)
            } else {
                gitdir.join(path)
            }
        })
        .unwrap_or_else(|| gitdir.clone());
    Some((gitdir, common))
}

fn read_origin(config: &Path) -> Option<String> {
    let text = fs::read_to_string(config).ok()?;
    let mut in_origin = false;
    let mut remote = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
        } else if in_origin {
            if let Some(url) = line.strip_prefix("url") {
                remote = url
                    .split_once('=')
                    .map(|(_, value)| value.trim().to_string());
            }
        }
    }
    remote
}

pub fn normalize_remote(remote: &str) -> Option<String> {
    normalize_network_remote(remote)
}

fn normalize_remote_at(remote: &str, git_root: &Path) -> Option<String> {
    let value = remote.trim();
    if let Some(path) = value.strip_prefix("file://") {
        return Path::new(path)
            .canonicalize()
            .ok()
            .map(|path| fallback_repo_id(&path));
    }
    if is_local_remote(value) {
        let path = Path::new(value);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            git_root.join(path)
        };
        return resolved
            .canonicalize()
            .ok()
            .map(|path| fallback_repo_id(&path));
    }
    normalize_network_remote(value)
}

fn normalize_network_remote(remote: &str) -> Option<String> {
    let value = remote.trim().trim_end_matches('/');
    if value.is_empty() {
        return None;
    }
    let (host, path) = if let Some((scheme, rest)) = value.split_once("://") {
        if scheme.eq_ignore_ascii_case("file") {
            return None;
        }
        let rest = rest.rsplit_once('@').map_or(rest, |(_, tail)| tail);
        rest.split_once('/')?
    } else if let Some((authority, path)) = value.split_once(':') {
        if authority.contains('/') || path.starts_with('/') {
            return None;
        }
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        (host, path)
    } else {
        return None;
    };
    if host.is_empty() || path.is_empty() {
        return None;
    }
    let path = path
        .trim_end_matches('/')
        .strip_suffix(".git")
        .unwrap_or(path);
    Some(format!("{}/{path}", host.to_ascii_lowercase()))
}

fn is_local_remote(remote: &str) -> bool {
    let path = Path::new(remote);
    path.is_absolute()
        || remote.starts_with("./")
        || remote.starts_with("../")
        || (!remote.contains("://") && !remote.starts_with("git@") && !remote.contains(':'))
}

fn fallback_repo_id(root: &Path) -> String {
    let mut hasher = Sha256::new();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        hasher.update(root.as_os_str().as_bytes());
    }
    #[cfg(not(unix))]
    hasher.update(root.as_os_str().to_string_lossy().as_bytes());
    format!("local:{:x}", hasher.finalize())
}

fn normalize_relative(path: &Path) -> Result<String> {
    path.components()
        .map(|component| match component {
            Component::Normal(value) => value
                .to_str()
                .map(str::to_owned)
                .ok_or_else(|| FileMemoryError::NonUtf8Path(path.to_path_buf())),
            _ => Err(FileMemoryError::InvalidPath(path.to_path_buf())),
        })
        .collect::<Result<Vec<_>>>()
        .map(|parts| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::{identify, normalize_remote, resolve_persisted};
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn normalizes_only_hostname_case() {
        assert_eq!(
            normalize_remote("git@GitHub.com:Org/Repo.git"),
            Some("github.com/Org/Repo".into())
        );
        assert_eq!(
            normalize_remote("https://user@GitHub.com/Org/Repo.git/"),
            Some("github.com/Org/Repo".into())
        );
    }

    #[test]
    fn linked_worktree_reads_origin_from_common_config() {
        let temp = TempDir::new().unwrap();
        let main = temp.path().join("main");
        let worktree = temp.path().join("linked");
        let common = main.join(".git");
        let gitdir = common.join("worktrees/linked");
        fs::create_dir_all(&gitdir).unwrap();
        fs::create_dir_all(&worktree).unwrap();
        fs::write(
            common.join("config"),
            "[remote \"origin\"]\n url = git@github.com:org/repo.git\n",
        )
        .unwrap();
        fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", gitdir.display()),
        )
        .unwrap();
        fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        let main_file = main.join("same.rs");
        let worktree_file = worktree.join("same.rs");
        fs::write(&main_file, "same bytes").unwrap();
        fs::write(&worktree_file, "same bytes").unwrap();

        let main_identity = identify(&main, &main_file).unwrap();
        let worktree_identity = identify(&worktree, &worktree_file).unwrap();
        assert_eq!(main_identity.repo, "github.com/org/repo");
        assert_eq!(worktree_identity.repo, main_identity.repo);
        assert_eq!(worktree_identity.path, main_identity.path);
        assert_eq!(worktree_identity.workspace_relative_path, "same.rs");
    }

    #[test]
    fn persisted_locator_reidentifies_strictly() {
        let temp = TempDir::new().unwrap();
        let workspace = temp.path().join("repo");
        fs::create_dir_all(workspace.join("src")).unwrap();
        let file = workspace.join("src/lib.rs");
        fs::write(&file, "x").unwrap();
        let identity = identify(&workspace, &file).unwrap();
        assert!(resolve_persisted(&workspace, "src/lib.rs", &identity.repo, "src/lib.rs").is_ok());
        assert!(resolve_persisted(&workspace, "../escape", &identity.repo, "src/lib.rs").is_err());
    }
}
