use std::path::{Path, PathBuf};

use artifacttrace_workspace::fuzzy_match_path;

pub(crate) struct ResolvedFile {
    pub path: PathBuf,
    pub matched_path: String,
    pub fuzzy_matched: bool,
    pub fuzzy_hint: Option<String>,
}

pub(crate) fn resolve_file(base_dir: &Path, original_path: &str) -> Result<ResolvedFile, String> {
    let result = fuzzy_match_path(base_dir, original_path);
    let path = result
        .matched_path()
        .cloned()
        .ok_or_else(|| format!("File not found: {original_path}"))?;

    if !path.exists() {
        return Err(format!("File not found: {}", path.display()));
    }
    if !path.is_file() {
        return Err(format!("Path is not a file: {}", path.display()));
    }

    Ok(ResolvedFile {
        path,
        matched_path: result
            .matched_path_str()
            .unwrap_or(original_path)
            .to_string(),
        fuzzy_matched: result.is_fuzzy(),
        fuzzy_hint: result.hint(original_path),
    })
}
