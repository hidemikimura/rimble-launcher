//! Display text helpers for result rows.

use std::path::Path;

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 60 * SECONDS_PER_MINUTE;
const SECONDS_PER_DAY: u64 = 24 * SECONDS_PER_HOUR;
const ELLIPSIS: char = '…';

/// First non-blank line of `text`, trimmed and cut to `max_chars`.
pub fn preview_line(text: &str, max_chars: usize) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    truncate(line, max_chars)
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let kept: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{kept}{ELLIPSIS}")
}

/// Japanese relative time, e.g. `たった今`, `5分前`, `3時間前`, `2日前`.
pub fn relative_time(copied_at: u64, now: u64) -> String {
    let elapsed = now.saturating_sub(copied_at);
    match elapsed {
        e if e < SECONDS_PER_MINUTE => "たった今".to_string(),
        e if e < SECONDS_PER_HOUR => format!("{}分前", e / SECONDS_PER_MINUTE),
        e if e < SECONDS_PER_DAY => format!("{}時間前", e / SECONDS_PER_HOUR),
        e => format!("{}日前", e / SECONDS_PER_DAY),
    }
}

/// Subtitle for a clipboard entry: character count, line count and age.
pub fn clip_details(text: &str, copied_at: u64, now: u64) -> String {
    format!("{} · {}", clip_stats(text), relative_time(copied_at, now))
}

/// Character count, plus the line count when there is more than one line.
pub fn clip_stats(text: &str) -> String {
    let chars = text.chars().count();
    let lines = text.lines().count().max(1);
    if lines > 1 { format!("{chars}文字 · {lines}行") } else { format!("{chars}文字") }
}

/// The start of `text` for the preview pane: at most `max_chars` characters and
/// `max_lines` lines, ending in `…` when anything was left out.
pub fn preview_body(text: &str, max_chars: usize, max_lines: usize) -> String {
    let mut kept = String::new();
    let mut chars = 0;
    for (index, line) in text.split('\n').enumerate() {
        if index == max_lines {
            kept.push('\n');
            kept.push(ELLIPSIS);
            return kept;
        }
        if index > 0 {
            kept.push('\n');
        }
        for c in line.chars() {
            if chars == max_chars {
                kept.push(ELLIPSIS);
                return kept;
            }
            kept.push(c);
            chars += 1;
        }
    }
    kept
}

/// Path with the home directory shown as `~`.
pub fn tilde_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_uses_first_non_blank_line() {
        assert_eq!(preview_line("\n   \n  hello  \nworld", 80), "hello");
        assert_eq!(preview_line("", 80), "");
    }

    #[test]
    fn preview_truncates_by_characters_not_bytes() {
        assert_eq!(preview_line("あいうえお", 3), "あい…");
        assert_eq!(preview_line("abc", 3), "abc");
    }

    #[test]
    fn relative_time_buckets() {
        assert_eq!(relative_time(100, 159), "たった今");
        assert_eq!(relative_time(0, 5 * 60), "5分前");
        assert_eq!(relative_time(0, 3 * 3600), "3時間前");
        assert_eq!(relative_time(0, 2 * 86_400), "2日前");
        assert_eq!(relative_time(200, 100), "たった今");
    }

    #[test]
    fn clip_details_mentions_lines_only_when_multiline() {
        assert_eq!(clip_details("abc", 0, 0), "3文字 · たった今");
        assert_eq!(clip_details("a\nb", 0, 120), "3文字 · 2行 · 2分前");
    }

    #[test]
    fn preview_body_keeps_short_text_unchanged() {
        assert_eq!(preview_body("line 1\n  line 2", 100, 10), "line 1\n  line 2");
    }

    #[test]
    fn preview_body_cuts_by_characters() {
        assert_eq!(preview_body("あいうえお", 3, 10), "あいう…");
    }

    #[test]
    fn preview_body_cuts_by_lines() {
        assert_eq!(preview_body("a\nb\nc\nd", 100, 2), "a\nb\n…");
    }

    #[test]
    fn clip_stats_counts_characters_and_lines() {
        assert_eq!(clip_stats("abc"), "3文字");
        assert_eq!(clip_stats("ab\nc"), "4文字 · 2行");
    }

    #[test]
    fn tilde_path_abbreviates_home() {
        let home = Path::new("/Users/me");
        assert_eq!(tilde_path(Path::new("/Users/me/Applications/X.app"), home), "~/Applications/X.app");
        assert_eq!(tilde_path(Path::new("/Applications/X.app"), home), "/Applications/X.app");
    }
}
