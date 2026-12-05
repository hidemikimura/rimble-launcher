//! Fuzzy matching used to rank launcher candidates.
//!
//! Higher scores are better; `None` means the query does not match at all.
//! Exact > prefix > substring > subsequence, with subsequence matches
//! rewarded for hitting word starts and consecutive characters.

const EXACT_SCORE: i64 = 10_000;
const PREFIX_SCORE: i64 = 5_000;
const SUBSTRING_SCORE: i64 = 3_000;
const SUBSEQUENCE_SCORE: i64 = 1_000;
const MATCH_BONUS: i64 = 10;
const WORD_START_BONUS: i64 = 15;
const CONSECUTIVE_BONUS: i64 = 5;
const SUBSTRING_POSITION_PENALTY: i64 = 10;

/// Scores how well `query` matches `candidate` (case-insensitive,
/// whitespace in the query is ignored).
pub fn score(query: &str, candidate: &str) -> Option<i64> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).map(lower).collect();
    if query.is_empty() {
        return None;
    }
    let original: Vec<char> = candidate.chars().collect();
    let lowered: Vec<char> = original.iter().copied().map(lower).collect();
    let length_penalty = lowered.len() as i64;

    if lowered == query {
        return Some(EXACT_SCORE);
    }
    if lowered.starts_with(&query) {
        return Some(PREFIX_SCORE - length_penalty);
    }
    if let Some(pos) = find_subslice(&lowered, &query) {
        let boundary_bonus = if is_word_start(&original, pos) { WORD_START_BONUS * 10 } else { 0 };
        return Some(
            SUBSTRING_SCORE + boundary_bonus - pos as i64 * SUBSTRING_POSITION_PENALTY - length_penalty,
        );
    }
    subsequence_score(&query, &original, &lowered).map(|s| SUBSEQUENCE_SCORE + s - length_penalty)
}

/// Single-char lowercase mapping that keeps indices aligned with the original.
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find_subslice(haystack: &[char], needle: &[char]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn is_word_start(chars: &[char], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let prev = chars[index - 1];
    let current = chars[index];
    !prev.is_alphanumeric() || (prev.is_lowercase() && current.is_uppercase())
}

/// Greedy left-to-right subsequence match with bonuses.
fn subsequence_score(query: &[char], original: &[char], lowered: &[char]) -> Option<i64> {
    let mut total = 0;
    let mut query_index = 0;
    let mut last_match: Option<usize> = None;
    for (i, &c) in lowered.iter().enumerate() {
        if query_index == query.len() {
            break;
        }
        if c != query[query_index] {
            continue;
        }
        total += MATCH_BONUS;
        if is_word_start(original, i) {
            total += WORD_START_BONUS;
        }
        match last_match {
            Some(prev) if prev + 1 == i => total += CONSECUTIVE_BONUS,
            Some(prev) => total -= (i - prev - 1) as i64,
            None => total -= i as i64,
        }
        last_match = Some(i);
        query_index += 1;
    }
    (query_index == query.len()).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_beats_prefix_beats_substring_beats_subsequence() {
        let exact = score("safari", "Safari").unwrap();
        let prefix = score("saf", "Safari").unwrap();
        let substring = score("far", "Safari").unwrap();
        let subsequence = score("sfr", "Safari").unwrap();
        assert!(exact > prefix);
        assert!(prefix > substring);
        assert!(substring > subsequence);
    }

    #[test]
    fn returns_none_when_characters_are_missing() {
        assert_eq!(score("xyz", "Safari"), None);
        assert_eq!(score("ias", "Safari"), None);
    }

    #[test]
    fn empty_query_matches_nothing() {
        assert_eq!(score("", "Safari"), None);
        assert_eq!(score("   ", "Safari"), None);
    }

    #[test]
    fn initials_prefer_word_starts() {
        let initials = score("vsc", "Visual Studio Code").unwrap();
        let scattered = score("vsc", "Vivaldi Snapshot Recorder").unwrap_or(i64::MIN);
        assert!(initials > scattered);
    }

    #[test]
    fn query_whitespace_is_ignored() {
        assert!(score("visual code", "Visual Studio Code").is_some());
    }

    #[test]
    fn shorter_candidate_wins_on_equal_prefix() {
        let short = score("note", "Notes").unwrap();
        let long = score("note", "Notes Archive Tool").unwrap();
        assert!(short > long);
    }

    #[test]
    fn matches_japanese_names() {
        assert!(score("設定", "システム設定").is_some());
        assert_eq!(score("システム設定", "システム設定"), Some(EXACT_SCORE));
    }

    #[test]
    fn word_start_substring_beats_mid_word_substring() {
        let word_start = score("code", "Visual Studio Code").unwrap();
        let mid_word = score("code", "Xcodeproj Viewer").unwrap();
        assert!(word_start > mid_word);
    }
}
