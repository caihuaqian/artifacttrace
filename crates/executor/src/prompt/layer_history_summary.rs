//! Layer 2: History Summary (from Compact operation).
//!
//! This layer contains a compressed summary of early conversation history.

/// Build Layer 2: History Summary (optional).
///
/// Returns None if no history summary is available.
pub fn build_history_summary_layer(history_summary: &Option<String>) -> Option<String> {
    history_summary.as_ref().map(|summary| {
        format!(
            "# History Summary\n\n{}\n\n---\n\n*Note: Earlier conversation has been summarized.*",
            summary
        )
    })
}