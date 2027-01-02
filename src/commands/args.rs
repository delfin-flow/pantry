//! Shared option parsing for the CLI surface (AR-35): every command/action honours
//! `--`, rejects unknown options and extra positionals, and prints the one usage-error
//! grammar (`error:` / `hint:` / `usage:`).

use std::process::ExitCode;

/// The result of splitting and validating a command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedArgs {
    pub flags: Vec<String>,
    pub positionals: Vec<String>,
}

impl ParsedArgs {
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags.iter().any(|seen| seen == flag)
    }
}

/// Parse `args` against the allowed option flags and the maximum number of
/// positionals. Everything after the first `--` is a positional (never an option and
/// never a help flag).
pub fn parse_with(
    args: &[String],
    allowed_flags: &[&str],
    max_positionals: usize,
) -> Result<ParsedArgs, String> {
    let mut parsed = ParsedArgs::default();
    let mut positional_only = false;
    for arg in args {
        if positional_only {
            push_positional(&mut parsed, arg, max_positionals)?;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            if !allowed_flags.iter().any(|allowed| *allowed == arg) {
                return Err(format!("unknown option '{arg}'"));
            }
            parsed.flags.push(arg.clone());
        } else {
            push_positional(&mut parsed, arg, max_positionals)?;
        }
    }
    Ok(parsed)
}

fn push_positional(
    parsed: &mut ParsedArgs,
    value: &str,
    max_positionals: usize,
) -> Result<(), String> {
    if parsed.positionals.len() >= max_positionals {
        return Err(format!("unexpected argument '{value}'"));
    }
    parsed.positionals.push(value.to_string());
    Ok(())
}

/// Whether `-h`/`--help` appears as an option before the first `--`. The bare word
/// `help` is **not** a flag — it is only an alias in the command/action slot.
pub fn help_requested(args: &[String]) -> bool {
    for arg in args {
        if arg == "--" {
            break;
        }
        if arg == "--help" || arg == "-h" {
            return true;
        }
    }
    false
}

/// Split the command/action slot: when `args` starts with `--`, the next token is taken
/// literally (no help alias); otherwise the first token is the action and the rest are
/// its arguments.
pub fn split_action(args: &[String]) -> (Option<&str>, &[String], bool) {
    if args.first().map(String::as_str) == Some("--") {
        (
            args.get(1).map(String::as_str),
            args.get(2..).unwrap_or(&[]),
            true,
        )
    } else {
        (
            args.first().map(String::as_str),
            args.get(1..).unwrap_or(&[]),
            false,
        )
    }
}

/// Print the one usage-error grammar and return exit code 2.
pub fn usage_error(message: &str, hint: &str, usage: &str) -> ExitCode {
    eprintln!("error: {message}");
    eprintln!("hint: {hint}");
    eprintln!("usage: {usage}");
    ExitCode::from(2)
}

/// The nearest candidate within edit distance 2, for a "did you mean" hint.
pub fn closest<'a>(input: &str, candidates: &[&'a str]) -> Option<&'a str> {
    candidates
        .iter()
        .map(|candidate| (*candidate, edit_distance(input, candidate)))
        .filter(|(_, distance)| *distance <= 2)
        .min_by_key(|(_, distance)| *distance)
        .map(|(candidate, _)| candidate)
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_flags_positionals_and_double_dash() {
        let parsed = parse_with(
            &strings(&["--dry-run", "demo", "--allow-paid"]),
            &["--dry-run", "--allow-paid"],
            1,
        )
        .unwrap();
        assert!(parsed.has_flag("--dry-run"));
        assert!(parsed.has_flag("--allow-paid"));
        assert_eq!(parsed.positionals, vec!["demo"]);

        // `--` ends option parsing: a leading dash is a positional id
        let parsed = parse_with(
            &strings(&["--dry-run", "--", "--weird-id"]),
            &["--dry-run"],
            1,
        )
        .unwrap();
        assert_eq!(parsed.positionals, vec!["--weird-id"]);
        assert!(!parsed.has_flag("--weird-id"));

        // unknown options and extra positionals are rejected
        assert!(parse_with(&strings(&["--bogus"]), &["--dry-run"], 1).is_err());
        assert!(parse_with(&strings(&["a", "b"]), &[], 1).is_err());
        assert!(parse_with(&strings(&["--", "a", "b"]), &[], 1).is_err());
    }

    #[test]
    fn help_alias_is_positional_only_but_flags_work_before_double_dash() {
        assert!(help_requested(&strings(&["--help"])));
        assert!(help_requested(&strings(&["foo", "-h"])));
        assert!(!help_requested(&strings(&["help"])));
        assert!(!help_requested(&strings(&["--", "--help"])));

        let literal_args = strings(&["--", "list"]);
        let (action, rest, literal) = split_action(&literal_args);
        assert_eq!(action, Some("list"));
        assert!(rest.is_empty());
        assert!(literal);

        let apply_args = strings(&["apply", "demo", "--dry-run"]);
        let (action, rest, literal) = split_action(&apply_args);
        assert_eq!(action, Some("apply"));
        assert_eq!(rest, &strings(&["demo", "--dry-run"]));
        assert!(!literal);
    }

    #[test]
    fn closest_suggests_within_edit_distance_two() {
        assert_eq!(closest("statsu", &["status", "feeds"]), Some("status"));
        assert_eq!(closest("zzzzzz", &["status", "feeds"]), None);
    }
}
