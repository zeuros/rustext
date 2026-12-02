//! Sublime Text's Find in Files over a trigram index: the index maps each three-byte sequence
//! (ASCII lowercased) to the files holding it, the literals a pattern needs narrow the files to
//! read, and the regex runs on those only. Files are read from disk; unsaved edits are not seen.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use regex_syntax::hir::literal::Extractor;

/// Files larger than this are left out of the index and of searches.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Matches reported at most, over all files.
pub const MAX_MATCHES: usize = 10_000;

type Trigram = [u8; 3];

/// Which files hold each trigram.
#[derive(Clone, Debug, Default)]
pub struct TrigramIndex {
    files: Vec<PathBuf>,
    /// File indexes, ascending, per trigram.
    postings: HashMap<Trigram, Vec<u32>>,
}

impl TrigramIndex {
    /// Reads `paths` and indexes their trigrams; binary, unreadable and huge files are left out.
    pub fn build<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>) -> Self {
        let mut index = Self::default();
        for path in paths {
            let Some(bytes) = read_text(path.as_ref()) else { continue };
            let file = u32::try_from(index.files.len()).unwrap_or(u32::MAX);
            index.files.push(path.as_ref().to_path_buf());
            for trigram in trigrams(&bytes) {
                index.postings.entry(trigram).or_default().push(file);
            }
        }
        index
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// The files that may match `regex`: all of them when it needs no literal of three bytes.
    fn candidates(&self, needed: &Needed) -> Vec<&Path> {
        let Needed::AnyOf(literals) = needed else { return self.files.iter().map(PathBuf::as_path).collect() };
        let mut files = BTreeSet::new();
        for literal in literals {
            files.extend(self.files_with_all(&trigrams(literal)));
        }
        files.into_iter().map(|file| self.files[file as usize].as_path()).collect()
    }

    /// The files holding every trigram of `wanted`.
    fn files_with_all(&self, wanted: &BTreeSet<Trigram>) -> Vec<u32> {
        let mut lists: Vec<&[u32]> = Vec::new();
        for trigram in wanted {
            match self.postings.get(trigram) {
                Some(files) => lists.push(files),
                None => return Vec::new(),
            }
        }
        lists.sort_by_key(|files| files.len());
        let Some((shortest, others)) = lists.split_first() else { return Vec::new() };
        shortest.iter().copied().filter(|file| others.iter().all(|files| files.binary_search(file).is_ok())).collect()
    }
}

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub pattern: String,
    pub is_regex: bool,
    pub matches_case: bool,
}

impl SearchQuery {
    /// The pattern as a regex: escaped unless it is one.
    fn regex_pattern(&self) -> String {
        if self.is_regex { self.pattern.clone() } else { regex::escape(&self.pattern) }
    }

    fn regex(&self) -> Result<Regex, regex::Error> {
        RegexBuilder::new(&self.regex_pattern()).case_insensitive(!self.matches_case).multi_line(true).build()
    }
}

/// A match on one line, in chars of that line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineMatch {
    /// 0-based.
    pub line: usize,
    pub start_column: usize,
    pub end_column: usize,
    /// The line without its line ending.
    pub line_text: String,
}

/// The matches in one file, in line order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatches {
    pub path: PathBuf,
    pub matches: Vec<LineMatch>,
}

/// Runs `query` over the files of `index` that may match, in the index's order.
pub fn search(index: &TrigramIndex, query: &SearchQuery) -> Result<Vec<FileMatches>, regex::Error> {
    let regex = query.regex()?;
    let mut found = Vec::new();
    let mut total = 0;
    for path in index.candidates(&needed_literals(query)) {
        let Some(bytes) = read_text(path) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let matches = matches_in(&regex, &text, MAX_MATCHES - total);
        total += matches.len();
        if !matches.is_empty() {
            found.push(FileMatches { path: path.to_path_buf(), matches });
        }
        if total >= MAX_MATCHES {
            break;
        }
    }
    Ok(found)
}

/// The matches of `regex` in `text`, at most `limit`; a match over several lines is shown on its first.
fn matches_in(regex: &Regex, text: &str, limit: usize) -> Vec<LineMatch> {
    let mut line_starts = vec![0];
    line_starts.extend(text.match_indices('\n').map(|(byte, _)| byte + 1));
    regex
        .find_iter(text)
        .filter(|found| !found.is_empty())
        .take(limit)
        .map(|found| {
            let line = line_starts.partition_point(|&start| start <= found.start()) - 1;
            let line_start = line_starts[line];
            let line_end = text[line_start..].find('\n').map_or(text.len(), |end| line_start + end);
            let line_text = text[line_start..line_end].trim_end_matches('\r');
            let start_column = text[line_start..found.start()].chars().count();
            let end_column = start_column + text[found.start()..found.end().min(line_end)].chars().count();
            LineMatch { line, start_column, end_column, line_text: line_text.to_string() }
        })
        .collect()
}

/// The literals a match of the query must hold one of, when each has a trigram. Cases come
/// from the regex parser, so a literal ignoring case covers non-ASCII letters too.
#[derive(Debug, PartialEq, Eq)]
enum Needed {
    Anything,
    AnyOf(Vec<Vec<u8>>),
}

fn needed_literals(query: &SearchQuery) -> Needed {
    let Ok(hir) =
        regex_syntax::ParserBuilder::new().case_insensitive(!query.matches_case).build().parse(&query.regex_pattern())
    else {
        return Needed::Anything;
    };
    let Some(literals) = Extractor::new().extract(&hir).literals().map(<[_]>::to_vec) else { return Needed::Anything };
    let mut lowered: Vec<Vec<u8>> = literals.iter().map(|literal| literal.as_bytes().to_ascii_lowercase()).collect();
    lowered.sort();
    lowered.dedup();
    if lowered.is_empty() || lowered.iter().any(|literal| literal.len() < 3) {
        return Needed::Anything;
    }
    Needed::AnyOf(lowered)
}

/// The trigrams of `bytes`, ASCII lowercased.
fn trigrams(bytes: &[u8]) -> BTreeSet<Trigram> {
    bytes.windows(3).map(|window| [window[0], window[1], window[2]].map(|byte| byte.to_ascii_lowercase())).collect()
}

/// The bytes of a text file: `None` for a binary (a NUL in its first 8 KiB), huge or unreadable one.
fn read_text(path: &Path) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    (!bytes[..bytes.len().min(8192)].contains(&0)).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>) {
        let root = tempfile::tempdir().unwrap();
        let paths = files
            .iter()
            .map(|(name, content)| {
                let path = root.path().join(name);
                std::fs::write(&path, content).unwrap();
                path
            })
            .collect();
        (root, paths)
    }

    fn query(pattern: &str) -> SearchQuery {
        SearchQuery { pattern: pattern.into(), ..SearchQuery::default() }
    }

    fn names(found: &[FileMatches]) -> Vec<String> {
        found.iter().map(|file| file.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn a_literal_reads_only_the_files_holding_its_trigrams() {
        let (_root, paths) = folder(&[("a.rs", "fn parse_line()"), ("b.rs", "fn other()")]);
        let index = TrigramIndex::build(&paths);

        let candidates = index.candidates(&needed_literals(&query("parse")));

        assert_eq!(candidates, [paths[0].as_path()]);
    }

    #[test]
    fn a_regex_alternation_reads_the_files_of_either_literal() {
        let (_root, paths) = folder(&[("a.rs", "alpha"), ("b.rs", "beta"), ("c.rs", "gamma")]);
        let index = TrigramIndex::build(&paths);
        let alternation = SearchQuery { pattern: "alpha|beta".into(), is_regex: true, matches_case: true };

        let found = search(&index, &alternation).unwrap();

        assert_eq!(names(&found), ["a.rs", "b.rs"]);
    }

    #[test]
    fn a_regex_without_literals_reads_every_file() {
        let pattern = SearchQuery { pattern: r"\d+".into(), is_regex: true, matches_case: false };

        assert_eq!(needed_literals(&pattern), Needed::Anything);
    }

    #[test]
    fn the_search_ignores_case_unless_asked() {
        let (_root, paths) = folder(&[("a.rs", "let Parser = 1;")]);
        let index = TrigramIndex::build(&paths);

        let ignoring = search(&index, &query("parser")).unwrap();
        let matching = search(&index, &SearchQuery { matches_case: true, ..query("parser") }).unwrap();

        assert_eq!((ignoring.len(), matching.len()), (1, 0));
    }

    #[test]
    fn a_match_gives_its_line_and_char_columns() {
        let (_root, paths) = folder(&[("a.rs", "first\r\nété needle here\n")]);
        let index = TrigramIndex::build(&paths);

        let found = search(&index, &query("needle")).unwrap();

        let expected = LineMatch { line: 1, start_column: 4, end_column: 10, line_text: "été needle here".into() };
        assert_eq!(found[0].matches, [expected]);
    }

    #[test]
    fn a_literal_ignoring_case_finds_other_cases_of_non_ascii_letters() {
        let (_root, paths) = folder(&[("a.txt", "ÉTÉ")]);
        let index = TrigramIndex::build(&paths);

        let found = search(&index, &query("été")).unwrap();

        assert_eq!(names(&found), ["a.txt"]);
    }

    #[test]
    fn binary_files_are_left_out() {
        let (_root, paths) = folder(&[("a.bin", "needle\0")]);

        let index = TrigramIndex::build(&paths);

        assert_eq!(index.file_count(), 0);
    }

    #[test]
    fn an_invalid_regex_is_an_error() {
        let index = TrigramIndex::default();

        assert!(search(&index, &SearchQuery { pattern: "(".into(), is_regex: true, matches_case: false }).is_err());
    }
}
