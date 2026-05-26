//! Apply patch tool for precise file edits.
//!
//! Supports two matching modes:
//! - Exact match: old_string must match exactly (default)
//! - Fuzzy match: when exact match fails, try to find similar strings
//!
//! Fuzzy matching uses length heuristic (±20%) + edit distance similarity (threshold 85%).

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str};
use crate::tool_context::ToolContext;
use artifacttrace_workspace::find_available_path;

/// Tool for making precise edits to files using string replacement.
pub struct ApplyPatchTool;

impl ApplyPatchTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ApplyPatchTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ApplyPatchTool {
    fn name(&self) -> &str {
        "apply_patch"
    }

    fn description(&self) -> &str {
        "Make precise edits to a file by replacing exact string matches. Use this for targeted modifications instead of rewriting entire files."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to edit."
                },
                "old_string": {
                    "type": "string",
                    "description": "The exact text to find and replace. Must match exactly including whitespace."
                },
                "new_string": {
                    "type": "string",
                    "description": "The text to replace it with."
                },
                "replace_all": {
                    "type": "boolean",
                    "description": "Replace all occurrences if true, otherwise only the first (default: false)"
                }
            },
            "required": ["path", "old_string", "new_string"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        // Get parameters
        let path_str = match require_str(&params, "path") {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let mut path_str_owned = path_str.to_string();
        let old_string = match require_str(&params, "old_string") {
            Ok(s) => s,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let new_string = match require_str(&params, "new_string") {
            Ok(s) => s,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let replace_all = params
            .get("replace_all")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        tracing::info!(
            path = %path_str_owned,
            old_string_len = old_string.len(),
            new_string_len = new_string.len(),
            replace_all,
            "apply_patch: received request"
        );

        // Check if the target file is an artifact (protected)
        let mut redirected = false;
        let redirected_path;
        if let Some(_relative_path) = ctx.check_artifact(&path_str_owned) {
            // File is an artifact, need to redirect
            // First copy the original file to new path, then apply patch to the copy
            let original_path = ctx.resolve_path(&path_str_owned);

            // Get existing files in the directory
            let parent_dir = original_path.parent().unwrap_or(&ctx.workspace_root);
            let existing_files = get_existing_files_in_dir(parent_dir);

            redirected_path = find_available_path(&path_str_owned, &existing_files);
            tracing::info!(
                original = %path_str_owned,
                redirected = %redirected_path,
                "apply_patch: artifact protected, copying and redirecting"
            );

            // Copy original file to new path
            let new_path = ctx.resolve_path(&redirected_path);
            if original_path.exists() {
                if let Err(e) = tokio::fs::copy(&original_path, &new_path).await {
                    ctx.fail(format!("Failed to copy artifact file: {}", e));
                    return;
                }
            }

            path_str_owned = redirected_path;
            redirected = true;
        }

        let path = ctx.resolve_path(&path_str_owned);
        tracing::info!(
            resolved_path = %path.display(),
            "apply_patch: resolved path"
        );

        // Check if file exists
        if !path.exists() {
            tracing::error!(
                path = %path.display(),
                "apply_patch: file not found"
            );
            ctx.fail(format!("File not found: {}", path.display()));
            return;
        }

        // Check if it's a file
        if !path.is_file() {
            tracing::error!(
                path = %path.display(),
                "apply_patch: path is not a file"
            );
            ctx.fail(format!("Path is not a file: {}", path.display()));
            return;
        }

        // Read file content
        let content = match tokio::fs::read_to_string(&path).await {
            Ok(c) => c,
            Err(e) => {
                tracing::error!(
                    path = %path.display(),
                    error = %e,
                    "apply_patch: failed to read file"
                );
                ctx.fail(format!("Failed to read file: {}", e));
                return;
            }
        };

        tracing::info!(
            path = %path.display(),
            content_len = content.len(),
            "apply_patch: file content read"
        );

        // Check if old_string is empty
        if old_string.is_empty() {
            tracing::error!("apply_patch: old_string is empty");
            ctx.fail("old_string cannot be empty".to_string());
            return;
        }

        // Perform replacement with fuzzy matching fallback
        let (new_content, replacements, match_type) = if replace_all {
            let count = content.matches(old_string).count();
            if count == 0 {
                // Try fuzzy matching for replace_all mode (not recommended but supported)
                tracing::warn!(
                    path = %path.display(),
                    "apply_patch: exact match failed in replace_all mode, fuzzy matching not recommended"
                );
                ctx.fail(format!(
                    "String not found in file (replace_all mode): '{}'",
                    truncate_for_error(old_string, 50)
                ));
                return;
            }
            tracing::info!(
                path = %path.display(),
                count,
                "apply_patch: replacing all occurrences (exact match)"
            );
            (content.replace(old_string, &new_string), count, MatchType::Exact)
        } else {
            // Try exact match first
            if content.contains(old_string) {
                // Check for multiple occurrences (potential ambiguity)
                let occurrences = content.matches(old_string).count();
                if occurrences > 1 {
                    tracing::warn!(
                        path = %path.display(),
                        occurrences,
                        "apply_patch: old_string appears multiple times; consider using replace_all or a more specific string"
                    );
                }

                tracing::info!(
                    path = %path.display(),
                    occurrences,
                    "apply_patch: exact match found, replacing first occurrence"
                );

                let new_content = content.replacen(old_string, &new_string, 1);

                if new_content == content {
                    tracing::error!(
                        path = %path.display(),
                        "apply_patch: replacement produced identical content"
                    );
                    ctx.fail("Failed to apply patch".to_string());
                    return;
                }

                (new_content, 1, MatchType::Exact)
            } else {
                // Exact match failed, try fuzzy matching
                tracing::info!(
                    path = %path.display(),
                    old_string_len = old_string.chars().count(),
                    "apply_patch: exact match failed, attempting fuzzy matching"
                );

                let fuzzy_result = fuzzy_find(&content, old_string);

                if let Some(fuzzy_match) = fuzzy_result {
                    tracing::info!(
                        path = %path.display(),
                        similarity = fuzzy_match.similarity,
                        position = fuzzy_match.position,
                        actual_len = fuzzy_match.actual_string.chars().count(),
                        "apply_patch: fuzzy match found"
                    );

                    // Replace the fuzzy-matched string
                    let new_content = content.replacen(&fuzzy_match.actual_string, &new_string, 1);

                    if new_content == content {
                        tracing::error!(
                            path = %path.display(),
                            "apply_patch: fuzzy replacement produced identical content"
                        );
                        ctx.fail("Failed to apply patch (fuzzy match)".to_string());
                        return;
                    }

                    (new_content, 1, MatchType::Fuzzy(fuzzy_match.similarity))
                } else {
                    // Both exact and fuzzy matching failed
                    tracing::error!(
                        path = %path.display(),
                        old_string_preview = %truncate_for_error(old_string, 100),
                        content_preview = %truncate_for_error(&content, 200),
                        "apply_patch: string not found (exact and fuzzy matching both failed)"
                    );
                    ctx.fail(format!(
                        "String not found in file: '{}'",
                        truncate_for_error(old_string, 50)
                    ));
                    return;
                }
            }
        };

        // Write back
        if let Err(e) = tokio::fs::write(&path, &new_content).await {
            tracing::error!(
                path = %path.display(),
                error = %e,
                "apply_patch: failed to write file"
            );
            ctx.fail(format!("Failed to write file: {}", e));
            return;
        }

        tracing::info!(
            path = %path.display(),
            replacements,
            match_type = ?match_type,
            duration_ms = start.elapsed().as_millis(),
            "apply_patch: success"
        );

        let duration = start.elapsed();

        let mut result = serde_json::json!({
            "path": path_str_owned,
            "replacements": replacements,
            "success": true,
            "match_type": match_type_to_string(&match_type)
        });

        // Add similarity score for fuzzy matches
        if let MatchType::Fuzzy(similarity) = match_type {
            result["similarity"] = serde_json::json!(similarity);
            result["note"] = serde_json::json!(
                "Matched with fuzzy matching due to whitespace/formatting differences"
            );
        }

        if redirected {
            result["artifact_redirected"] = serde_json::json!(true);
            result["message"] = serde_json::json!("File was protected as artifact, created copy and applied patch");
        }

        ctx.complete(result);
    }
}

/// Convert MatchType to string for JSON output
fn match_type_to_string(match_type: &MatchType) -> String {
    match match_type {
        MatchType::Exact => "exact",
        MatchType::Fuzzy(_) => "fuzzy",
    }.to_string()
}

/// Get list of existing files in a directory
fn get_existing_files_in_dir(dir: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                files.push(name.to_string());
            }
        }
    }

    files
}

/// Truncate a string for error messages (char-safe, not byte-safe).
fn truncate_for_error(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len).collect();
        format!("{}...", truncated)
    }
}

/// Fuzzy matching threshold (95% similarity)
const FUZZY_THRESHOLD: f64 = 0.95;

/// Length tolerance for fuzzy matching (±20%)
const LENGTH_TOLERANCE_PERCENT: usize = 20;

/// Minimum length for fuzzy matching (skip short strings)
const MIN_FUZZY_LENGTH: usize = 10;

/// Result of fuzzy matching
#[derive(Debug)]
struct FuzzyMatchResult {
    /// The actual string found in content (may differ from old_string)
    actual_string: String,
    /// Similarity score (0.0 - 1.0)
    similarity: f64,
    /// Start position in content (byte offset)
    position: usize,
}

/// Calculate edit distance (Levenshtein) between two strings.
/// Uses optimized two-row DP for memory efficiency.
fn edit_distance(s1: &str, s2: &str) -> usize {
    let len1 = s1.chars().count();
    let len2 = s2.chars().count();

    if len1 == 0 {
        return len2;
    }
    if len2 == 0 {
        return len1;
    }

    // Use two-row DP to save memory
    let mut prev_row: Vec<usize> = (0..=len2).collect();
    let mut curr_row: Vec<usize> = vec![0; len2 + 1];

    for (i, c1) in s1.chars().enumerate() {
        curr_row[0] = i + 1;
        for (j, c2) in s2.chars().enumerate() {
            let cost = if c1 == c2 { 0 } else { 1 };
            curr_row[j + 1] = std::cmp::min(
                std::cmp::min(prev_row[j + 1] + 1, curr_row[j] + 1),
                prev_row[j] + cost,
            );
        }
        std::mem::swap(&mut prev_row, &mut curr_row);
    }

    prev_row[len2]
}

/// Calculate normalized similarity (0.0 - 1.0) based on edit distance.
fn similarity(s1: &str, s2: &str) -> f64 {
    let max_len = std::cmp::max(s1.chars().count(), s2.chars().count());
    if max_len == 0 {
        return 1.0;
    }
    let dist = edit_distance(s1, s2);
    1.0 - (dist as f64 / max_len as f64)
}

/// Find the best fuzzy match for old_string in content.
/// Uses 4-step algorithm:
/// 1. Skeleton extraction (remove whitespace from old_string)
/// 2. Anchor positioning (find skeleton in de-noised content)
/// 3. Region backtrack (map to original position, extract local block)
/// 4. Similarity calculation (edit distance between extracted block and old_string)
fn fuzzy_find(content: &str, old_string: &str) -> Option<FuzzyMatchResult> {
    let old_len_chars = old_string.chars().count();

    // Skip very short strings (fuzzy matching not reliable)
    if old_len_chars < MIN_FUZZY_LENGTH {
        return None;
    }

    // Step 1: Extract skeleton (remove all whitespace)
    let old_skeleton = extract_skeleton(old_string);
    if old_skeleton.len() < MIN_FUZZY_LENGTH / 2 {
        tracing::debug!(
            old_skeleton_len = old_skeleton.len(),
            "apply_patch: skeleton too short, skip fuzzy matching"
        );
        return None;
    }

    // Step 2: Find skeleton anchors in content
    let content_skeleton_positions = build_skeleton_positions(content);

    // Search for old_skeleton in content_skeleton_positions
    let anchors = find_skeleton_anchors(&content_skeleton_positions, &old_skeleton);

    if anchors.is_empty() {
        tracing::debug!(
            old_skeleton_preview = %truncate_for_error(&old_skeleton, 50),
            "apply_patch: skeleton not found in content"
        );
        return None;
    }

    tracing::debug!(
        anchor_count = anchors.len(),
        "apply_patch: found skeleton anchors"
    );

    // Step 3 & 4: For each anchor, backtrack to original position and calculate similarity
    let mut best_match: Option<FuzzyMatchResult> = None;

    for anchor in anchors {
        // Extract the original text block around this anchor
        let extracted = extract_original_block(content, &content_skeleton_positions, anchor, old_string);

        if let Some(block) = extracted {
            // Step 4: Calculate similarity
            let sim = similarity(&block, old_string);

            if sim >= FUZZY_THRESHOLD {
                if let Some(ref current) = best_match {
                    if sim > current.similarity {
                        best_match = Some(FuzzyMatchResult {
                            actual_string: block,
                            similarity: sim,
                            position: anchor.original_start,
                        });
                    }
                } else {
                    best_match = Some(FuzzyMatchResult {
                        actual_string: block,
                        similarity: sim,
                        position: anchor.original_start,
                    });
                }
            }
        }
    }

    best_match
}

/// Skeleton (non-whitespace characters only)
fn extract_skeleton(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Position mapping: skeleton_index -> (original_byte_offset, char)
struct SkeletonPosition {
    skeleton_index: usize,
    original_byte_offset: usize,
    char: char,
}

/// Build position mapping for content
fn build_skeleton_positions(content: &str) -> Vec<SkeletonPosition> {
    let mut positions = Vec::new();
    let mut skeleton_index = 0;
    let mut byte_offset = 0;

    for (char_index, c) in content.char_indices() {
        if !c.is_whitespace() {
            positions.push(SkeletonPosition {
                skeleton_index,
                original_byte_offset: char_index,
                char: c,
            });
            skeleton_index += 1;
        }
        byte_offset = char_index + c.len_utf8();
    }

    positions
}

/// Anchor: where skeleton matches in the skeleton position array
#[derive(Debug, Clone, Copy)]
struct SkeletonAnchor {
    skeleton_start: usize,
    skeleton_end: usize,
    original_start: usize,
    original_end: usize,
}

/// Find all positions where old_skeleton appears in content skeleton
fn find_skeleton_anchors(positions: &[SkeletonPosition], skeleton: &str) -> Vec<SkeletonAnchor> {
    if skeleton.is_empty() || positions.is_empty() {
        return Vec::new();
    }

    let skeleton_chars: Vec<char> = skeleton.chars().collect();
    let skeleton_len = skeleton_chars.len();

    // Simple substring search (can be optimized with KMP/Boyer-Moore)
    let mut anchors = Vec::new();

    for i in 0..=positions.len().saturating_sub(skeleton_len) {
        // Check if skeleton matches starting at position i
        let mut matches = true;
        for (j, sc) in skeleton_chars.iter().enumerate() {
            if positions[i + j].char != *sc {
                matches = false;
                break;
            }
        }

        if matches {
            anchors.push(SkeletonAnchor {
                skeleton_start: i,
                skeleton_end: i + skeleton_len,
                original_start: positions[i].original_byte_offset,
                original_end: positions[i + skeleton_len - 1].original_byte_offset + positions[i + skeleton_len - 1].char.len_utf8(),
            });
        }
    }

    anchors
}

/// Extract original text block from anchor position
/// The block should have similar length to old_string
fn extract_original_block(
    content: &str,
    positions: &[SkeletonPosition],
    anchor: SkeletonAnchor,
    old_string: &str,
) -> Option<String> {
    // Estimate the original block length based on old_string
    let old_len_chars = old_string.chars().count();
    let tolerance_chars = old_len_chars * LENGTH_TOLERANCE_PERCENT / 100;

    // The skeleton length is fixed, but whitespace can vary
    // We need to find a block that contains all skeleton chars plus some whitespace

    // Start from anchor.original_start, try to expand to match old_string length
    let start_byte = anchor.original_start;

    // Find the byte offset after the last skeleton char
    let last_pos = &positions[anchor.skeleton_end - 1];
    let end_byte_min = last_pos.original_byte_offset + last_pos.char.len_utf8();

    // Try to expand the end to include trailing whitespace
    // Look for the next non-whitespace char or end of content
    let content_bytes = content.as_bytes();
    let mut end_byte = end_byte_min;

    // Expand backward from end_byte_min to find a reasonable boundary
    // We want the block length to be close to old_string length
    let target_end_byte = start_byte + old_string.len(); // Approximate target

    // Find valid UTF-8 boundary near target_end_byte
    end_byte = find_boundary_near(content_bytes, target_end_byte, end_byte_min, content.len());

    // Extract the block
    if end_byte > content.len() {
        end_byte = content.len();
    }

    if start_byte >= end_byte {
        return None;
    }

    Some(content[start_byte..end_byte].to_string())
}

/// Find a valid UTF-8 boundary near target position
fn find_boundary_near(bytes: &[u8], target: usize, min_bound: usize, max_bound: usize) -> usize {
    // Try to find a boundary within ±20% of target
    let tolerance = bytes.len() * LENGTH_TOLERANCE_PERCENT / 100;
    let lower = std::cmp::max(min_bound, target.saturating_sub(tolerance));
    let upper = std::cmp::min(max_bound, target + tolerance);

    // Search from target position for valid boundary
    for offset in 0..=tolerance {
        // Try forward
        let pos_forward = std::cmp::min(upper, target + offset);
        if is_valid_utf8_boundary(bytes, pos_forward) {
            return pos_forward;
        }
        // Try backward
        let pos_backward = std::cmp::max(lower, target.saturating_sub(offset));
        if is_valid_utf8_boundary(bytes, pos_backward) {
            return pos_backward;
        }
    }

    // Fallback to min_bound
    min_bound
}

/// Check if position is a valid UTF-8 boundary
fn is_valid_utf8_boundary(bytes: &[u8], pos: usize) -> bool {
    if pos == 0 || pos == bytes.len() {
        return true;
    }
    // UTF-8 continuation bytes are 10xxxxxx (0x80-0xBF)
    // A valid boundary is not a continuation byte
    (bytes[pos] & 0xC0) != 0x80
}

/// Match type for result reporting
#[derive(Debug, Clone, PartialEq)]
enum MatchType {
    /// Exact string match
    Exact,
    /// Fuzzy match (similarity score included)
    Fuzzy(f64),
}

// Tests disabled - RunnerContext no longer exists, needs ToolContext
// #[cfg(test)]
// mod tests {
//     use super::*;
//     use tempfile::TempDir;
//
//     #[tokio::test]
//     async fn test_apply_patch_single_replacement() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello, World!").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "World",
//             "new_string": "Rust"
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert_eq!(result.result["replacements"], 1);
//
//         let content = tokio::fs::read_to_string(&file_path).await.unwrap();
//         assert_eq!(content, "Hello, Rust!");
//     }
//
//     #[tokio::test]
//     async fn test_apply_patch_replace_all() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "foo foo foo").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "foo",
//             "new_string": "bar",
//             "replace_all": true
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert_eq!(result.result["replacements"], 3);
//
//         let content = tokio::fs::read_to_string(&file_path).await.unwrap();
//         assert_eq!(content, "bar bar bar");
//     }
//
//     #[tokio::test]
//     async fn test_apply_patch_not_found() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello, World!").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "NotFound",
//             "new_string": "Replaced"
//         });
//
//         let result = tool.execute(params, &ctx).await;
//         assert!(matches!(result, Err(ToolError::ExecutionFailed(_))));
//     }
//
//     #[tokio::test]
//     async fn test_apply_patch_empty_old_string() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "",
//             "new_string": "Replaced"
//         });
//
//         let result = tool.execute(params, &ctx).await;
//         assert!(matches!(result, Err(ToolError::InvalidParameters(_))));
//     }
// }