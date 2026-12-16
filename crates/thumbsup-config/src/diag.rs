//! Read the DLL's diagnostics log (the tab-delimited file the DLL writes
//! when logging is enabled) and present the latest entries in the GUI.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct DiagEntry {
    pub timestamp: String,
    pub file: String,
    pub outcome: String,
    pub detail: String,
    /// Stable strategy id from `strategy=` in detail, when present.
    pub strategy: Option<String>,
}

/// Default log path when the user hasn't specified one. Mirrors the DLL's
/// default exactly.
pub fn default_log_path() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    Some(
        PathBuf::from(local)
            .join("ThumbsUp")
            .join("diagnostics.log"),
    )
}

/// Read the last `max_entries` lines of the log. Returns most-recent first.
pub fn read_recent(path: &std::path::Path, max_entries: usize) -> std::io::Result<Vec<DiagEntry>> {
    let content = std::fs::read_to_string(path)?;
    let mut entries: Vec<DiagEntry> = content.lines().filter_map(parse_line).collect();
    if entries.len() > max_entries {
        let drop = entries.len() - max_entries;
        entries.drain(0..drop);
    }
    entries.reverse();
    Ok(entries)
}

/// Short human label for a stable strategy identifier.
///
/// Identifiers match `docs/ARCHITECTURE.md` / cover pipeline report tokens.
pub fn strategy_label(id: &str) -> &'static str {
    match id {
        "epub3-cover-image" => "EPUB 3 cover-image",
        "epub2-meta-cover" => "EPUB 2 meta cover",
        "conventional-id" => "Conventional id",
        "guide-thumb" => "Guide thumbimagestandard",
        "guide-cover-image" => "Guide cover (image)",
        "guide-cover-xhtml" => "Guide cover (XHTML)",
        "first-image-fallback" => "First image fallback",
        "no-cover" => "No cover",
        "size-limit" | "too-many-entries" => "Size / entry limit",
        "path-traversal" => "Path rejected",
        "cover-read" | "container-read" | "opf-read" => "Archive read",
        "container-missing" | "container-parse" | "opf-parse" => "Package parse",
        "image-decode" => "Image decode",
        s if s.starts_with("deadline-") => "Deadline exceeded",
        _ => "Other",
    }
}

/// Display text for the Strategy column: `id — label` or em dash if unknown.
pub fn strategy_display(strategy: &Option<String>) -> String {
    match strategy {
        Some(id) => format!("{id} — {}", strategy_label(id)),
        None => "—".into(),
    }
}

/// Extract `strategy=<token>` from a detail field. Token is non-whitespace.
pub fn extract_strategy(detail: &str) -> Option<String> {
    const KEY: &str = "strategy=";
    let start = detail.find(KEY)?;
    let rest = &detail[start + KEY.len()..];
    let token = rest.split_whitespace().next()?.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn parse_line(line: &str) -> Option<DiagEntry> {
    let mut parts = line.splitn(4, '\t');
    let ts = parts.next()?.to_string();
    let file = parts.next()?.to_string();
    let outcome = parts.next()?.to_string();
    let detail = parts.next().unwrap_or("").to_string();
    let strategy = extract_strategy(&detail);
    Some(DiagEntry {
        timestamp: ts,
        file,
        outcome,
        detail,
        strategy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_well_formed_line() {
        let entry =
            parse_line("2026-01-15T12:34:56Z\tbook.epub\tok\tv3 strategy=epub3-cover-image")
                .unwrap();
        assert_eq!(entry.timestamp, "2026-01-15T12:34:56Z");
        assert_eq!(entry.file, "book.epub");
        assert_eq!(entry.outcome, "ok");
        assert_eq!(entry.detail, "v3 strategy=epub3-cover-image");
        assert_eq!(entry.strategy.as_deref(), Some("epub3-cover-image"));
    }

    #[test]
    fn parses_strategy_first_detail() {
        let entry = parse_line(
            "2026-01-15T12:34:56Z\t<stream>\tok\tstrategy=guide-cover-xhtml v2 path=Some(\"OEBPS/cover.xhtml\")",
        )
        .unwrap();
        assert_eq!(entry.strategy.as_deref(), Some("guide-cover-xhtml"));
        assert_eq!(
            strategy_display(&entry.strategy),
            "guide-cover-xhtml — Guide cover (XHTML)"
        );
    }

    #[test]
    fn parses_short_line_with_empty_detail() {
        let entry = parse_line("2026-01-15T12:34:56Z\tx.epub\tno-cover").unwrap();
        assert_eq!(entry.detail, "");
        assert!(entry.strategy.is_none());
        assert_eq!(strategy_display(&entry.strategy), "—");
    }

    #[test]
    fn extract_strategy_from_error_line() {
        let d = "strategy=no-cover v3 err=no cover found";
        assert_eq!(extract_strategy(d).as_deref(), Some("no-cover"));
    }

    #[test]
    fn rejects_garbage_line() {
        assert!(parse_line("garbage").is_none());
    }

    #[test]
    fn strategy_label_covers_primary_ids() {
        assert_eq!(strategy_label("epub3-cover-image"), "EPUB 3 cover-image");
        assert_eq!(
            strategy_label("first-image-fallback"),
            "First image fallback"
        );
        assert_eq!(strategy_label("deadline-post-decode"), "Deadline exceeded");
    }
}
