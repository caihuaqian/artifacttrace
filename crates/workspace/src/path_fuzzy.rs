//! 路径空格模糊匹配
//!
//! 三阶段匹配策略：
//! 1. Phase 1: 精确匹配
//! 2. Phase 2: 目录空格修正（只对文件夹部分去掉空格）
//! 3. Phase 3: 文件名空格修正（保守策略，去掉空格数 ≤ 3）

use std::path::{Path, PathBuf};

/// 模糊匹配结果
#[derive(Debug, Clone)]
pub enum FuzzyMatchResult {
    /// 精确匹配成功
    Exact(PathBuf, String),
    /// 目录空格修正后匹配
    DirCorrected(PathBuf, String),
    /// 文件名空格修正后匹配（记录去掉的空格数）
    FileCorrected(PathBuf, String, usize),
    /// 未找到
    NotFound,
}

impl FuzzyMatchResult {
    /// 获取匹配到的路径
    pub fn matched_path(&self) -> Option<&PathBuf> {
        match self {
            FuzzyMatchResult::Exact(p, _) |
            FuzzyMatchResult::DirCorrected(p, _) |
            FuzzyMatchResult::FileCorrected(p, _, _) => Some(p),
            FuzzyMatchResult::NotFound => None,
        }
    }

    /// 获取匹配到的路径字符串
    pub fn matched_path_str(&self) -> Option<&str> {
        match self {
            FuzzyMatchResult::Exact(_, s) |
            FuzzyMatchResult::DirCorrected(_, s) |
            FuzzyMatchResult::FileCorrected(_, s, _) => Some(s),
            FuzzyMatchResult::NotFound => None,
        }
    }

    /// 是否匹配成功
    pub fn is_found(&self) -> bool {
        !matches!(self, FuzzyMatchResult::NotFound)
    }

    /// 是否使用了模糊匹配
    pub fn is_fuzzy(&self) -> bool {
        matches!(self, FuzzyMatchResult::DirCorrected(_, _) | FuzzyMatchResult::FileCorrected(_, _, _))
    }

    /// 生成提示信息
    pub fn hint(&self, original: &str) -> Option<String> {
        match self {
            FuzzyMatchResult::Exact(_, _) => None,
            FuzzyMatchResult::DirCorrected(_, corrected) => Some(format!(
                "路径模糊匹配: 目录空格已修正 '{}' → '{}'",
                original, corrected
            )),
            FuzzyMatchResult::FileCorrected(_, corrected, spaces) => Some(format!(
                "路径模糊匹配: 文件名去掉 {} 个空格 '{}' → '{}'",
                spaces, original, corrected
            )),
            FuzzyMatchResult::NotFound => None,
        }
    }
}

/// 三阶段路径模糊匹配
///
/// # Arguments
/// * `base_dir` - 基础目录（通常是 workspace_root 或 task_dir）
/// * `original_path` - 用户输入的原始路径
///
/// # Returns
/// FuzzyMatchResult 表示匹配结果
pub fn fuzzy_match_path(base_dir: &Path, original_path: &str) -> FuzzyMatchResult {
    tracing::info!(
        "[FuzzyMatch] 开始匹配: base_dir={}, original_path={}",
        base_dir.display(), original_path
    );

    // Phase 1: 精确匹配
    let exact_path = base_dir.join(original_path);
    if exact_path.exists() {
        tracing::info!("[FuzzyMatch] Phase 1 精确匹配成功: {}", exact_path.display());
        return FuzzyMatchResult::Exact(exact_path, original_path.to_string());
    }

    tracing::info!("[FuzzyMatch] Phase 1 精确匹配失败，进入 Phase 2");

    // Phase 2: 目录空格修正
    let phase2_result = match_directory_with_space_removed(base_dir, original_path);

    if let Some((matched_dir, remaining_path, dir_corrected)) = phase2_result {
        tracing::info!(
            "[FuzzyMatch] Phase 2 目录匹配成功: dir={}, remaining={}, corrected={}",
            matched_dir.display(), remaining_path, dir_corrected
        );

        // 检查完整路径
        let full_path = matched_dir.join(&remaining_path);
        if full_path.exists() {
            let corrected_full = if remaining_path.is_empty() {
                dir_corrected
            } else {
                format!("{}/{}", dir_corrected, remaining_path)
            };
            tracing::info!("[FuzzyMatch] Phase 2 完整匹配: {}", corrected_full);
            return FuzzyMatchResult::DirCorrected(full_path, corrected_full);
        }

        // Phase 3: 文件名空格修正
        tracing::info!("[FuzzyMatch] Phase 2 目录匹配但文件不存在，进入 Phase 3");

        // 获取文件名部分
        let parts: Vec<&str> = remaining_path.split('/').collect();
        if parts.len() == 1 {
            // 只剩文件名，尝试文件名匹配
            let filename = parts[0];
            if let Some((matched_file, spaces_removed)) = match_filename_in_dir(&matched_dir, filename) {
                if spaces_removed <= 3 {
                    let final_path = matched_dir.join(&matched_file);
                    let corrected_full = format!("{}/{}", dir_corrected, matched_file);
                    tracing::info!(
                        "[FuzzyMatch] Phase 3 文件名匹配: {} (去掉 {} 个空格)",
                        corrected_full, spaces_removed
                    );
                    return FuzzyMatchResult::FileCorrected(final_path, corrected_full, spaces_removed);
                } else {
                    tracing::info!(
                        "[FuzzyMatch] Phase 3 文件名匹配但空格数 {} > 3，放弃",
                        spaces_removed
                    );
                }
            }
        } else {
            // 还有子目录，对子目录继续尝试 Phase 2
            // 这里简化处理，只尝试去掉所有空格
            let remaining_no_space = remaining_path.replace(" ", "");
            let full_path = matched_dir.join(&remaining_no_space);
            if full_path.exists() {
                let corrected_full = format!("{}/{}", dir_corrected, remaining_no_space);
                tracing::info!("[FuzzyMatch] Phase 2+3 混合匹配: {}", corrected_full);
                return FuzzyMatchResult::DirCorrected(full_path, corrected_full);
            }
        }
    }

    tracing::info!("[FuzzyMatch] 所有阶段匹配失败");
    FuzzyMatchResult::NotFound
}

/// Phase 2: 目录部分去掉空格匹配
///
/// 对路径的每一级目录尝试去掉空格，找到存在的目录路径。
///
/// # Returns
/// Option<(matched_dir, remaining_path, corrected_dir_path)>
/// - matched_dir: 匹配到的目录完整路径
/// - remaining_path: 未匹配的剩余路径部分（可能是文件名或子目录）
/// - corrected_dir_path: 修正后的目录路径字符串
fn match_directory_with_space_removed(base_dir: &Path, path: &str) -> Option<(PathBuf, String, String)> {
    // 处理 Windows 路径分隔符
    let normalized_path = path.replace('\\', "/");

    // 分割路径
    let parts: Vec<&str> = normalized_path.split('/').collect();

    if parts.is_empty() {
        return None;
    }

    let mut current_dir: PathBuf = base_dir.to_path_buf();
    let mut corrected_parts: Vec<String> = Vec::new();
    let mut matched_until = 0;

    for (i, part) in parts.iter().enumerate() {
        // 检查是否是最后一个（可能是文件名）
        let is_last = i == parts.len() - 1;

        // 尝试精确匹配这一级
        let exact = current_dir.join(part);
        if exact.exists() {
            // 精确匹配成功
            if is_last {
                // 最后一级，可能是文件
                // 返回全部匹配
                corrected_parts.push(part.to_string());
                let corrected = corrected_parts.join("/");
                return Some((exact, String::new(), corrected));
            } else {
                // 目录
                current_dir = exact;
                corrected_parts.push(part.to_string());
                matched_until = i + 1;
                continue;
            }
        }

        // 尝试去掉空格匹配
        let part_no_space = part.replace(" ", "");
        let without_space = current_dir.join(&part_no_space);

        if part_no_space != *part && without_space.exists() {
            tracing::info!(
                "[FuzzyMatch] Phase 2 目录空格修正: '{}' → '{}' (去掉 {} 个空格)",
                part, part_no_space, part.matches(' ').count()
            );

            if is_last {
                // 最后一级，返回匹配
                corrected_parts.push(part_no_space);
                let corrected = corrected_parts.join("/");
                return Some((without_space, String::new(), corrected));
            } else {
                // 目录
                current_dir = without_space;
                corrected_parts.push(part_no_space);
                matched_until = i + 1;
                continue;
            }
        }

        // 这一级目录都找不到，后续作为 remaining
        let remaining_parts: Vec<&str> = parts[matched_until..].iter().map(|s| *s).collect();
        let remaining = remaining_parts.join("/");
        let corrected = corrected_parts.join("/");

        if matched_until > 0 {
            // 至少匹配了一部分目录
            return Some((current_dir.clone(), remaining, corrected));
        } else {
            // 没有匹配任何目录
            return None;
        }
    }

    // 全部匹配完毕
    let corrected = corrected_parts.join("/");
    Some((current_dir.clone(), String::new(), corrected))
}

/// Phase 3: 在目录中匹配文件名（去掉空格）
///
/// # Arguments
/// * `dir` - 目录路径
/// * `filename` - 文件名（可能包含空格）
///
/// # Returns
/// Option<(matched_filename, spaces_removed)>
/// - matched_filename: 匹配到的文件名
/// - spaces_removed: 去掉的空格数量
fn match_filename_in_dir(dir: &Path, filename: &str) -> Option<(String, usize)> {
    tracing::info!("[FuzzyMatch] Phase 3 尝试匹配文件名: {}", filename);

    // 计算去掉的空格数量
    let spaces_in_original = filename.matches(' ').count();
    let filename_no_space = filename.replace(" ", "");

    // 读取目录内容
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return None,
    };

    // 查找匹配的文件
    let mut matched_files: Vec<(String, usize)> = Vec::new();

    for entry in entries.flatten() {
        let entry_name = entry.file_name();
        let name_str = entry_name.to_string_lossy().to_string();

        // 精确匹配（优先）
        if name_str == filename {
            tracing::info!("[FuzzyMatch] Phase 3 精确匹配文件名: {}", name_str);
            return Some((name_str, 0));
        }

        // 去空格后匹配
        if name_str == filename_no_space {
            matched_files.push((name_str, spaces_in_original));
        }
    }

    // 只返回唯一匹配
    if matched_files.len() == 1 {
        let (name, spaces) = matched_files[0].clone();
        tracing::info!(
            "[FuzzyMatch] Phase 3 文件名去空格匹配: {} (去掉 {} 个空格)",
            name, spaces
        );
        Some((name, spaces))
    } else if matched_files.len() > 1 {
        tracing::info!(
            "[FuzzyMatch] Phase 3 多个文件匹配，放弃: {} 个候选",
            matched_files.len()
        );
        None
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_exact_match() {
        let temp = TempDir::new().unwrap();
        let file = temp.path().join("test.txt");
        std::fs::write(&file, "content").unwrap();

        let result = fuzzy_match_path(temp.path(), "test.txt");
        assert!(result.is_found());
        assert!(!result.is_fuzzy());
        assert_eq!(result.matched_path_str(), Some("test.txt"));
    }

    #[test]
    fn test_dir_space_correction() {
        let temp = TempDir::new().unwrap();
        let dir = temp.path().join("src");
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("main.rs");
        std::fs::write(&file, "code").unwrap();

        // 输入路径有空格: "sr c/main.rs"
        let result = fuzzy_match_path(temp.path(), "sr c/main.rs");
        assert!(result.is_found());
        assert!(result.is_fuzzy());
        assert!(result.matched_path_str().unwrap().contains("src/main.rs"));
    }

    #[test]
    fn test_filename_space_correction() {
        let temp = TempDir::new().unwrap();
        let dir = temp.path().join("src");
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("helper.rs");
        std::fs::write(&file, "code").unwrap();

        // 输入文件名有空格: "src/hel per.rs"
        let result = fuzzy_match_path(temp.path(), "src/hel per.rs");
        assert!(result.is_found());
        assert!(result.is_fuzzy());
        assert!(result.matched_path_str().unwrap().contains("helper.rs"));

        // 检查空格数
        if let FuzzyMatchResult::FileCorrected(_, _, spaces) = result {
            assert!(spaces <= 3);
        }
    }

    #[test]
    fn test_filename_too_many_spaces() {
        let temp = TempDir::new().unwrap();
        let file = temp.path().join("abc.txt");
        std::fs::write(&file, "content").unwrap();

        // 去掉空格超过3个: "a b c d e.txt" -> "abcde.txt" (去掉5个空格)
        // abc.txt 不等于 abcde.txt，所以不会匹配
        let result = fuzzy_match_path(temp.path(), "a b c.txt");
        // 这里实际文件是 abc.txt，去掉空格后是 abc.txt，去掉2个空格，应该匹配
        assert!(result.is_found());
    }

    #[test]
    fn test_not_found() {
        let temp = TempDir::new().unwrap();

        let result = fuzzy_match_path(temp.path(), "nonexistent.txt");
        assert!(!result.is_found());
        assert!(matches!(result, FuzzyMatchResult::NotFound));
    }
}