//! Sublime Text's Goto Anything (Ctrl+P): file paths ranked by a fuzzy pattern (nucleo, as in
//! Helix), and a `:line` suffix that jumps to a line of the file picked.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// What was typed in the finder: the fuzzy pattern, and the line after a `:`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GotoQuery {
    pub pattern: String,
    /// 0-based; typed 1-based after the `:`.
    pub line: Option<usize>,
}

impl GotoQuery {
    /// Splits `typed` at its last `:` when a line number follows it.
    pub fn parse(typed: &str) -> Self {
        let split =
            typed.rsplit_once(':').and_then(|(pattern, line)| Some((pattern, line.trim().parse::<usize>().ok()?)));
        match split {
            Some((pattern, line)) => Self { pattern: pattern.trim().to_string(), line: Some(line.saturating_sub(1)) },
            None => Self { pattern: typed.trim().to_string(), line: None },
        }
    }
}

/// A candidate the pattern matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// Index of the candidate in the list ranked.
    pub index: usize,
    pub score: u32,
    /// Char indexes of the candidate's matched chars, ascending, to highlight them.
    pub char_indices: Vec<usize>,
}

/// The candidates `pattern` matches, best first, at most `limit` of them; an empty pattern
/// keeps them all in their order. Path separators count as word boundaries.
pub fn rank<S: AsRef<str>>(candidates: &[S], pattern: &str, limit: usize) -> Vec<FuzzyMatch> {
    let pattern = Pattern::parse(pattern, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let mut buffer = Vec::new();
    let mut indices = Vec::new();
    let mut matches: Vec<FuzzyMatch> = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            indices.clear();
            let score = pattern.indices(Utf32Str::new(candidate.as_ref(), &mut buffer), &mut matcher, &mut indices)?;
            indices.sort_unstable();
            indices.dedup();
            Some(FuzzyMatch { index, score, char_indices: indices.iter().map(|&i| i as usize).collect() })
        })
        .collect();
    matches.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
    matches.truncate(limit);
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: [&str; 4] = ["src/main.rs", "src/editor/mod.rs", "docs/PLAN.md", "crates/rustext-egui/src/lib.rs"];

    fn ranked(pattern: &str) -> Vec<&'static str> {
        rank(&FILES, pattern, 10).into_iter().map(|found| FILES[found.index]).collect()
    }

    #[test]
    fn a_pattern_matches_chars_in_order_with_gaps() {
        assert_eq!(ranked("plmd"), ["docs/PLAN.md"]);
    }

    #[test]
    fn a_closer_match_ranks_first() {
        assert_eq!(ranked("main")[0], "src/main.rs");
    }

    #[test]
    fn a_lowercase_pattern_ignores_case() {
        assert_eq!(ranked("plan"), ["docs/PLAN.md"]);
    }

    #[test]
    fn an_empty_pattern_keeps_every_candidate_in_order() {
        assert_eq!(ranked(""), FILES);
    }

    #[test]
    fn the_matched_chars_are_given_for_highlighting() {
        let found = rank(&["src/main.rs"], "main", 1);

        assert_eq!(found[0].char_indices, [4, 5, 6, 7]);
    }

    #[test]
    fn rank_keeps_at_most_limit_matches() {
        assert_eq!(rank(&FILES, "s", 2).len(), 2);
    }

    #[test]
    fn a_colon_and_a_number_give_a_line() {
        assert_eq!(GotoQuery::parse("main.rs:12"), GotoQuery { pattern: "main.rs".into(), line: Some(11) });
    }

    #[test]
    fn a_colon_without_a_number_stays_in_the_pattern() {
        assert_eq!(GotoQuery::parse("a:b").pattern, "a:b");
    }
}
