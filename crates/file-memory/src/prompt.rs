pub(crate) const SUMMARY_SCHEMA_VERSION: &str = "prism-prompts-v7-full-content";
pub const FACET_EXTRACTOR_SCHEMA: &str = "artifacttrace.prism.path_aware_extractor.v4";
pub const EXTRACTOR_PROMPT_VERSION: &str = "extractor-prompt-v8-path-aware-owner-safe";
pub const OBSERVATION_POLICY_VERSION: &str = "full-observation-v1";
pub const DEPENDENCY_ALLOWLIST_POLICY_VERSION: &str = "workspace-relative-path-allowlist-v2";

/// Inputs for reconstructing the historical v3 per-file prompt in audit tooling.
pub struct LegacyPrimaryFile<'a> {
    pub path: &'a str,
    pub summary: &'a str,
    pub facets: &'a [String],
}

pub(crate) fn summary(profile: &str, path: &str, content: &str) -> String {
    let objective = match profile {
        "literature" => {
            "Summarize the document's research question, method, data or experimental setting, main \
             results, and limitations. Preserve concrete claims, quantitative findings, definitions, \
             conditions, and relationships to other documents, with clear attribution to this primary \
             document. Do not require source-code identifiers or infer a profile from the file name."
        }
        _ => {
            "Provide a concise summary of what this source code file does, its purpose, key symbols \
             (functions, classes, exports) with brief descriptions, notable defaults or edge cases, and \
             anything an editor should know. Focus on durable information that helps a future agent \
             decide whether the full file is needed."
        }
    };
    format!(
        "PROFILE: {profile}\nYou are building persistent file memory.\n\n\
         File: {path}\n\nContent:\n{content}\n\n{objective}\n\nSummary:"
    )
}

pub fn legacy_per_file_facets(
    profile: &str,
    observation: &str,
    primary: LegacyPrimaryFile<'_>,
    supporting_paths: &[String],
) -> String {
    let prior = if primary.facets.is_empty() {
        "(none)".to_string()
    } else {
        primary
            .facets
            .iter()
            .map(|value| format!("- {value}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let supporting = if supporting_paths.is_empty() {
        "(none)".to_string()
    } else {
        supporting_paths
            .iter()
            .map(|path| format!("- {path}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let target = if profile == "literature" {
        "durable document-owned observations such as findings, conditions, definitions, limitations, and cross-document relationships"
    } else {
        "durable code behavior, contracts, identifiers, defaults, and edge cases"
    };
    format!(
        "SCHEMA: artifacttrace.prism.per_file_extractor.v3\nPROFILE: {profile}\nExtract new {target} owned by the PRIMARY FILE only. Apply a strict primary-ownership test: the observation must establish that the PRIMARY FILE itself is the subject or authoritative source of the claim. If primary ownership cannot be proved from the observation and supplied file memory, emit no facets. The agent's current answer may introduce a new synthesis, experimental proposal, decision, memo, or taxonomy; such agent-authored material does not automatically belong to any input file. A manifest or index owns only the entries, ordering, metadata, and other indexing content it actually contains, not the substantive contents of files it points to. The observation may discuss several files; that does not require this call to emit anything. A cross-file synthesis may be recorded only when the PRIMARY FILE is genuinely the main subject or owner of the claim, and every supporting file needed for that claim must be declared in dependency_paths. Emit a facet only when the observation adds materially new, future-reusable information beyond both the BASE SUMMARY and EXISTING FACETS. Skip information already covered semantically, even if correct, important, or phrased differently. Do not restate or recombine existing memory. Facet text must be non-empty. If a claim depends on another recently read file, dependency_paths must declare its exact path from the SUPPORTING DEPENDENCY PATH ALLOWLIST. The allowlist only proves a file was recently read; co-occurrence is not evidence, so do not add dependencies automatically. Never declare the primary path or a path absent from the allowlist. Return strict JSON only, with no unknown fields, markdown, or trailing text. Both an empty result and genuinely new non-empty facets are valid.\n\nPRIMARY FILE\nPATH: {}\nBASE SUMMARY:\n{}\nEXISTING FACETS:\n{}\n\nSUPPORTING DEPENDENCY PATH ALLOWLIST:\n{}\n\nOBSERVATION:\n{}\n\nReturn exactly one of these JSON shapes:\n{{\"schema\":\"artifacttrace.prism.per_file_extractor.v3\",\"facets\":[{{\"text\":\"A materially new, future-reusable observation.\",\"dependency_paths\":[\"supporting/path\"]}}]}}\n{{\"schema\":\"artifacttrace.prism.per_file_extractor.v3\",\"facets\":[]}}\nJSON:",
        primary.path, primary.summary, prior, supporting, observation
    )
}

pub fn facets(profile: &str, observation: &str, recent_paths: &[String]) -> String {
    let paths = recent_paths
        .iter()
        .map(|path| format!("- {path}"))
        .collect::<Vec<_>>()
        .join("\n");
    let target = if profile == "literature" {
        "durable document-owned observations such as findings, conditions, definitions, limitations, and cross-document relationships"
    } else {
        "durable code behavior, contracts, identifiers, defaults, and edge cases"
    };
    format!(
        "SCHEMA: {FACET_EXTRACTOR_SCHEMA}\nPROFILE: {profile}\nExtract zero or more {target} from the Agent's derived reasoning in the OBSERVATION and useful in future work. A facet should preserve a non-obvious inference, cross-file relationship, task-specific limitation, rejected interpretation, decision-relevant caveat, or other conclusion derived while working with the files. Do not extract direct document facts, methods, definitions, results, numbers, or limitations merely restated from one file; the persistent base summary already owns those. Do not turn each citation, paragraph, bullet, source fact, experimental component, control, metric, or method inventory into a facet. Emit only the smallest set of independently useful conclusions: prefer one facet that captures a shared evidence boundary or inference over separate per-file restatements of that same conclusion. Do not emit both a general conclusion and narrower facets that merely unpack it, and do not repeat a conclusion already expressed elsewhere in the same observation. If the observation only summarizes source documents and adds no derived reasoning, return an empty result. Each facet must choose exactly one primary_path: the file that is the claim's main subject or natural owner. primary_path and every dependency_path must exactly match a path in the RECENT FILE PATH ALLOWLIST. A cross-file claim may be stored under its genuine primary and must list every other necessary supporting file in dependency_paths. Do not list the primary as its own dependency, repeat dependencies, or infer a dependency merely because files were read together. Inferences, syntheses, and hypotheses are allowed only when the text clearly labels them as such rather than presenting them as a document's direct conclusion. Skip project-level or agent-authored protocols, proposals, decisions, deployment recommendations, memos, taxonomies, evaluation frameworks, or cross-corpus syntheses: these do not belong in per-file memory even when they cite or were inspired by the files. Do not attach such material to whichever cited file seems closest. A manifest, corpus list, or index is never a valid primary for a substantive facet and does not own either the content of files it indexes or a synthesis across them. A per-file facet may record a derived limitation or transfer boundary only when it is naturally stated as a claim about that primary document's evidence; phrase it narrowly and avoid converting it into a project action or general deployment recommendation. Every facet text must be non-empty and explicitly supported by the complete observation. Multiple facets and multiple different primaries are allowed. Return strict JSON only, with no unknown fields, markdown, or trailing text.\n\nRECENT FILE PATH ALLOWLIST:\n{paths}\n\nOBSERVATION:\n{observation}\n\nReturn exactly one of these JSON shapes:\n{{\"schema\":\"{FACET_EXTRACTOR_SCHEMA}\",\"facets\":[{{\"primary_path\":\"workspace/relative/path\",\"text\":\"A future-reusable observation.\",\"dependency_paths\":[\"other/workspace/relative/path\"]}}]}}\n{{\"schema\":\"{FACET_EXTRACTOR_SCHEMA}\",\"facets\":[]}}\nJSON:"
    )
}
