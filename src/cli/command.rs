use crate::vscode::Editor;
use std::ffi::{OsStr, OsString};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Operation<'a> {
    Enter(Option<&'a [OsString]>),
    Stop,
    Remove,
    Rebuild,
    Snapshot,
    SnapshotList,
    Rollback(&'a OsStr),
    Code(Option<Editor>),
}

pub(super) fn parse_operation(args: &[OsString]) -> Option<Operation<'_>> {
    match args {
        [] => Some(Operation::Enter(None)),
        [separator, _, ..] if separator == "--" => Some(Operation::Enter(Some(&args[1..]))),
        [arg] if arg == "stop" => Some(Operation::Stop),
        [arg] if arg == "rm" => Some(Operation::Remove),
        [arg] if arg == "rebuild" => Some(Operation::Rebuild),
        [arg] if arg == "snapshot" => Some(Operation::Snapshot),
        [arg, subcommand] if arg == "snapshot" && subcommand == "list" => {
            Some(Operation::SnapshotList)
        }
        [arg, key] if arg == "rollback" => Some(Operation::Rollback(key)),
        [arg] if arg == "code" => Some(Operation::Code(None)),
        [arg, option] if arg == "code" && option == "--native" => {
            Some(Operation::Code(Some(Editor::Native)))
        }
        [arg, option] if arg == "code" && option == "--flatpak" => {
            Some(Operation::Code(Some(Editor::Flatpak)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_invocation_has_no_command() {
        assert_eq!(parse_operation(&[]), Some(Operation::Enter(None)));
    }

    #[test]
    fn parses_command_after_separator() {
        let args = ["--".into(), "printf".into(), "a b".into()];
        assert_eq!(
            parse_operation(&args),
            Some(Operation::Enter(Some(&args[1..])))
        );
    }

    #[test]
    fn parses_snapshot_list() {
        let args = ["snapshot".into(), "list".into()];
        assert_eq!(parse_operation(&args), Some(Operation::SnapshotList));
    }

    #[test]
    fn rejects_empty_command_separator() {
        assert_eq!(parse_operation(&["--".into()]), None);
    }
}
