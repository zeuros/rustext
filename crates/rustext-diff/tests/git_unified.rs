//! Reads the real `git diff` of text pairs with `unified_diff`, with several context sizes and
//! `-w`, and checks the hunks rebuild the new text from the old one, and that picked lines are
//! numbered as Git prints them. Skipped when `git` is not installed.

use std::path::PathBuf;
use std::process::Command;

use rustext_core::Text;
use rustext_diff::line_diff::raw_line;
use rustext_diff::{DiffOptions, LineDiff, LineSelection, git_hunk_picks, unified_diff};

const TEXT_PAIRS: &[(&str, &str)] = &[
    ("a\nb\nc\n", "a\nx\ny\nc\n"),
    ("a\nb\nc\nd\n", "a\nb2\nc\nd2\ne\n"),
    ("one\ntwo\nthree\n", "zero\none\nthree\nfour\n"),
    ("keep\nold1\nold2\nold3\nkeep\n", "keep\nnew1\nkeep\n"),
    ("1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n", "1\n2x\n3\n4\n5\n6\n7\n8\n9x\n10\n"),
    ("a\nb\n", "a\nb"),
    ("a\nb", "a\nb\nc\n"),
    ("crlf\r\nline\r\n", "crlf\nline\r\n"),
    ("", "new\nfile\n"),
    ("whole\nfile\n", ""),
    ("    indented\nsame\nchanged\n", "  indented\nsame\nchanged!\n"),
    ("héllo\nwörld\n", "héllo\nwörld 🌍\n"),
];

fn git_available() -> bool {
    Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success())
}

/// `git diff --no-index` of the two texts written to files, with `arguments` added. Line endings
/// are compared as written: `core.autocrlf` (on by default on Windows) would hide CRLF ↔ LF changes.
fn git_diff(name: &str, old: &str, new: &str, arguments: &[&str]) -> String {
    let directory: PathBuf = std::env::temp_dir().join(format!("rustext-git-unified-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("old"), old).unwrap();
    std::fs::write(directory.join("new"), new).unwrap();
    let output = Command::new("git")
        .args(["-c", "core.autocrlf=false", "diff", "--no-index", "--no-color"])
        .args(arguments)
        .args(["old", "new"])
        .current_dir(&directory)
        .output()
        .expect("git runs");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(output.status.code().is_some_and(|code| code <= 1), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// The old text with each hunk's old lines replaced by its new lines.
fn rebuilt_new_text(diff: &LineDiff, old: &Text, new: &Text) -> String {
    let mut rebuilt = String::new();
    let mut old_line = 0;
    for hunk in &diff.hunks {
        rebuilt.extend((old_line..hunk.old.start).map(|line| raw_line(old, line)));
        rebuilt.extend(hunk.new.iter().map(|line| raw_line(new, line)));
        old_line = hunk.old.end;
    }
    rebuilt.extend((old_line..diff.old_line_count).map(|line| raw_line(old, line)));
    rebuilt
}

#[test]
fn git_hunks_rebuild_the_new_text() {
    if !git_available() {
        return;
    }
    for (index, &(old, new)) in TEXT_PAIRS.iter().enumerate() {
        for context in ["-U0", "-U1", "-U3"] {
            let patch = git_diff(&format!("{index}{context}"), old, new, &[context]);
            let (old_text, new_text) = (Text::from(old), Text::from(new));

            let diff = unified_diff(&patch, &old_text, &new_text, &DiffOptions::default())
                .unwrap_or_else(|error| panic!("{error} in {context}\n{patch}"));

            assert_eq!(rebuilt_new_text(&diff, &old_text, &new_text), new, "{context}\n{patch}");
        }
    }
}

#[test]
fn git_hunks_ignoring_whitespace_are_read() {
    if !git_available() {
        return;
    }
    for (index, &(old, new)) in TEXT_PAIRS.iter().enumerate() {
        let patch = git_diff(&format!("{index}-w"), old, new, &["-w", "-U3"]);

        let diff = unified_diff(&patch, &old.into(), &new.into(), &DiffOptions::default());

        assert!(diff.is_ok(), "{diff:?}\n{patch}");
    }
}

#[test]
fn git_hunks_ignoring_line_endings_say_the_endings_differ() {
    if !git_available() {
        return;
    }
    let (old, new) = ("a\r\nb\r\nc\r\n", "a\nB\nc\n");
    let patch = git_diff("ignore-cr-at-eol", old, new, &["--ignore-cr-at-eol", "-U0"]);

    let diff = unified_diff(&patch, &old.into(), &new.into(), &DiffOptions::default()).unwrap();

    assert_eq!(diff.hunks.len(), 1, "{patch}");
    assert_eq!(diff.line_ending_change.map(|change| change.line_count), Some(2), "{patch}");
}

/// For each hunk of the patch, the indices of its removed and added lines in its body.
fn changed_body_lines(patch: &str) -> Vec<(usize, Vec<usize>)> {
    let mut hunks: Vec<Vec<&str>> = Vec::new();
    for line in patch.lines().skip_while(|line| !line.starts_with("@@")) {
        if line.starts_with("@@") {
            hunks.push(Vec::new());
        } else if let Some(body) = hunks.last_mut() {
            body.push(line);
        }
    }
    let changed = |body: &[&str]| -> Vec<usize> {
        body.iter().enumerate().filter(|(_, line)| line.starts_with(['-', '+'])).map(|(index, _)| index).collect()
    };
    hunks.iter().enumerate().map(|(index, body)| (index, changed(body))).collect()
}

#[test]
fn every_changed_line_picked_is_every_changed_line_of_git_hunks() {
    if !git_available() {
        return;
    }
    for (index, &(old, new)) in TEXT_PAIRS.iter().enumerate() {
        for context in ["-U0", "-U1", "-U3"] {
            let patch = git_diff(&format!("{index}{context}-picks"), old, new, &[context]);
            let diff = unified_diff(&patch, &old.into(), &new.into(), &DiffOptions::default()).unwrap();

            let picks = git_hunk_picks(&patch, &LineSelection::all(&diff)).unwrap();

            let picks: Vec<(usize, Vec<usize>)> =
                picks.into_iter().map(|pick| (pick.hunk_index, pick.body_lines)).collect();
            assert_eq!(picks, changed_body_lines(&patch), "{context}\n{patch}");
        }
    }
}
