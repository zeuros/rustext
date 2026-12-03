//! Sublime Text's build systems: the command that builds a folder or a file, and the problems
//! read from its output (rustc and cargo, gcc and clang, tsc, Python tracebacks).

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use rustext_core::services::Severity;

/// A problem a build reported, at a zero-based line and column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub message: String,
}

/// A program and its arguments, run in `directory`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildCommand {
    pub program: String,
    pub arguments: Vec<String>,
    pub directory: PathBuf,
}

/// What a build printed, stdout then stderr, and the problems read from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildOutput {
    pub command_line: String,
    pub output: String,
    pub succeeded: bool,
    pub problems: Vec<Problem>,
}

/// The command building `folder` from its project file (Cargo.toml, tsconfig.json, Makefile),
/// else the command checking `file` from its extension; `None` when neither is known.
pub fn build_command(folder: Option<&Path>, file: Option<&Path>) -> Option<BuildCommand> {
    let project_folders = folder.into_iter().chain(file.and_then(Path::parent));
    for directory in project_folders {
        let project = [
            ("Cargo.toml", "cargo", &["build"][..]),
            ("tsconfig.json", "npx", &["tsc", "--noEmit", "--pretty", "false"][..]),
            ("Makefile", "make", &[][..]),
        ]
        .into_iter()
        .find(|(project_file, _, _)| directory.join(project_file).is_file());
        if let Some((_, program, arguments)) = project {
            return Some(command(program, arguments, directory));
        }
    }

    let file = file?;
    let directory = file.parent()?;
    let name = file.file_name()?.to_str()?;
    let (program, arguments): (&str, &[&str]) = match file.extension()?.to_str()? {
        "py" => ("python3", &[]),
        "c" => ("cc", &["-fsyntax-only"]),
        "cc" | "cpp" | "cxx" => ("c++", &["-fsyntax-only"]),
        "ts" => ("npx", &["tsc", "--noEmit", "--pretty", "false"]),
        "rs" => ("rustc", &["--edition", "2024", "--emit", "metadata", "-o", null_output()]),
        _ => return None,
    };
    let mut command = command(program, arguments, directory);
    command.arguments.push(name.to_string());
    Some(command)
}

fn command(program: &str, arguments: &[&str], directory: &Path) -> BuildCommand {
    BuildCommand {
        program: program.to_string(),
        arguments: arguments.iter().map(|argument| (*argument).to_string()).collect(),
        directory: directory.to_path_buf(),
    }
}

fn null_output() -> &'static str {
    if cfg!(windows) { "NUL" } else { "/dev/null" }
}

/// Runs `command` to its end; the problems' paths are made absolute from its directory.
pub fn run(command: &BuildCommand) -> std::io::Result<BuildOutput> {
    let output = std::process::Command::new(&command.program)
        .args(&command.arguments)
        .current_dir(&command.directory)
        .output()?;

    let printed = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let mut problems = parse_problems(&printed, &command.directory);
    for problem in &mut problems {
        if let Ok(path) = problem.path.canonicalize() {
            problem.path = path;
        }
    }
    Ok(BuildOutput {
        command_line: std::iter::once(&command.program)
            .chain(&command.arguments)
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        output: printed,
        succeeded: output.status.success(),
        problems,
    })
}

static RUSTC_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(error|warning)(?:\[\w+\])?: (.+)$").expect("valid pattern"));
static RUSTC_LOCATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*--> (.+?):(\d+):(\d+)$").expect("valid pattern"));
static GCC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):? (?:- )?(fatal error|error|warning)(?:\[[^\]]*\])?:? (.+)$")
        .expect("valid pattern")
});
static TSC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?)\((\d+),(\d+)\): (error|warning) (.+)$").expect("valid pattern"));
static PYTHON_FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*File "(.+)", line (\d+)"#).expect("valid pattern"));
static PYTHON_EXCEPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w.]*(?:Error|Exception|Warning|Interrupt|Exit)\b.*$").expect("valid pattern"));

/// The problems in a build's `output`; relative paths are joined to `directory`.
pub fn parse_problems(output: &str, directory: &Path) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut rustc_header: Option<(Severity, String)> = None;
    let mut python_frame: Option<(PathBuf, usize)> = None;
    let problem = |path: &str, line: &str, column: &str, severity: &str, message: &str| Problem {
        path: directory.join(path),
        line: line.parse::<usize>().unwrap_or(1).saturating_sub(1),
        column: column.parse::<usize>().unwrap_or(1).saturating_sub(1),
        severity: if severity == "warning" { Severity::Warning } else { Severity::Error },
        message: message.to_string(),
    };

    for line in output.lines() {
        if let Some(found) = RUSTC_HEADER.captures(line) {
            rustc_header =
                Some((if &found[1] == "warning" { Severity::Warning } else { Severity::Error }, found[2].into()));
        } else if let Some(found) = RUSTC_LOCATION.captures(line) {
            if let Some((severity, message)) = rustc_header.take() {
                problems.push(Problem { severity, message, ..problem(&found[1], &found[2], &found[3], "", "") });
            }
        } else if let Some(found) = GCC.captures(line).or_else(|| TSC.captures(line)) {
            problems.push(problem(&found[1], &found[2], &found[3], &found[4], &found[5]));
        } else if let Some(found) = PYTHON_FRAME.captures(line) {
            python_frame = Some((directory.join(&found[1]), found[2].parse::<usize>().unwrap_or(1).saturating_sub(1)));
        } else if PYTHON_EXCEPTION.is_match(line)
            && let Some((path, line_index)) = python_frame.take()
        {
            problems.push(Problem {
                path,
                line: line_index,
                column: 0,
                severity: Severity::Error,
                message: line.into(),
            });
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(output: &str) -> Vec<Problem> {
        parse_problems(output, Path::new("/work"))
    }

    fn problem(path: &str, line: usize, column: usize, severity: Severity, message: &str) -> Problem {
        Problem { path: PathBuf::from(path), line, column, severity, message: message.into() }
    }

    #[test]
    fn rustc_errors_take_their_place_from_the_arrow_line() {
        let output =
            "error[E0308]: mismatched types\n --> src/main.rs:4:18\n  |\nnote: expected\n --> src/lib.rs:1:1\n";

        assert_eq!(parsed(output), [problem("/work/src/main.rs", 3, 17, Severity::Error, "mismatched types")]);
    }

    #[test]
    fn rustc_warnings_are_warnings() {
        let output = "warning: unused variable: `x`\n   --> src/main.rs:2:9\n";

        assert_eq!(parsed(output)[0].severity, Severity::Warning);
    }

    #[test]
    fn gcc_and_clang_lines_are_problems() {
        let output =
            "main.c: In function 'main':\nmain.c:3:5: error: 'y' undeclared\nmain.c:4:1: warning: unused [-Wunused]\n";

        assert_eq!(
            parsed(output),
            [
                problem("/work/main.c", 2, 4, Severity::Error, "'y' undeclared"),
                problem("/work/main.c", 3, 0, Severity::Warning, "unused [-Wunused]"),
            ]
        );
    }

    #[test]
    fn tsc_lines_are_problems_in_both_formats() {
        let output = "src/a.ts(3,7): error TS2322: Type 'string' is not assignable\nsrc/b.ts:1:2 - error TS1005: ';' expected.\n";

        assert_eq!(
            parsed(output),
            [
                problem("/work/src/a.ts", 2, 6, Severity::Error, "TS2322: Type 'string' is not assignable"),
                problem("/work/src/b.ts", 0, 1, Severity::Error, "TS1005: ';' expected."),
            ]
        );
    }

    #[test]
    fn a_python_traceback_points_at_its_last_frame() {
        let output = "Traceback (most recent call last):\n  File \"/work/run.py\", line 9, in <module>\n    main()\n  File \"/work/lib.py\", line 2, in main\n    print(name)\nNameError: name 'name' is not defined\n";

        assert_eq!(
            parsed(output),
            [problem("/work/lib.py", 1, 0, Severity::Error, "NameError: name 'name' is not defined")]
        );
    }

    #[test]
    fn a_cargo_folder_builds_with_cargo() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("Cargo.toml"), "").unwrap();

        let command = build_command(Some(folder.path()), None).unwrap();

        assert_eq!((command.program.as_str(), command.arguments.as_slice()), ("cargo", &["build".to_string()][..]));
    }

    #[test]
    fn a_python_file_outside_a_project_runs_with_python() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("run.py");

        let command = build_command(None, Some(&file)).unwrap();

        assert_eq!((command.program.as_str(), command.arguments.as_slice()), ("python3", &["run.py".to_string()][..]));
    }

    #[test]
    fn a_file_of_an_unknown_kind_has_no_build() {
        assert_eq!(build_command(None, Some(Path::new("/work/notes.txt"))), None);
    }
}
