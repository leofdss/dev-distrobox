use crate::{containers::Backend, vscode::Editor};
use std::ffi::{OsStr, OsString};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Operation<'a> {
    Enter(Option<&'a [OsString]>),
    Init,
    Status,
    Stop,
    Remove,
    Rebuild { dry_run: bool },
    Preflight(&'a [OsString]),
    Snapshot,
    SnapshotList,
    SnapshotRemove(&'a OsStr),
    Rollback(&'a OsStr),
    Code(Option<Editor>),
}

pub(super) fn parse_backend(args: &[OsString]) -> Option<(Option<Backend>, &[OsString])> {
    match args {
        [flag, backend, rest @ ..] if flag == "--backend" => {
            Some((Some(Backend::from_name(backend.to_str()?)?), rest))
        }
        [init, flag, backend] if init == "init" && flag == "--backend" => {
            Some((Some(Backend::from_name(backend.to_str()?)?), &args[..1]))
        }
        [flag] if flag == "--backend" => None,
        _ => Some((None, args)),
    }
}

pub(super) fn parse_operation(args: &[OsString]) -> Option<Operation<'_>> {
    match args {
        [] => Some(Operation::Enter(None)),
        [separator, _, ..] if separator == "--" => Some(Operation::Enter(Some(&args[1..]))),
        [arg] if arg == "init" => Some(Operation::Init),
        [arg] if arg == "status" => Some(Operation::Status),
        [arg] if arg == "stop" => Some(Operation::Stop),
        [arg] if arg == "rm" => Some(Operation::Remove),
        [arg] if arg == "rebuild" => Some(Operation::Rebuild { dry_run: false }),
        [arg, option] if arg == "rebuild" && option == "--dry-run" => {
            Some(Operation::Rebuild { dry_run: true })
        }
        [arg, rest @ ..] if arg == "preflight" => Some(Operation::Preflight(rest)),
        [arg] if arg == "snapshot" => Some(Operation::Snapshot),
        [arg, subcommand] if arg == "snapshot" && subcommand == "list" => {
            Some(Operation::SnapshotList)
        }
        [arg, subcommand, key] if arg == "snapshot" && subcommand == "rm" => {
            Some(Operation::SnapshotRemove(key))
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
    fn parses_toolbx_before_the_command() {
        let args = ["--backend".into(), "toolbx".into(), "status".into()];
        assert_eq!(
            parse_backend(&args),
            Some((Some(Backend::Toolbx), &args[2..]))
        );
    }

    #[test]
    fn parses_backend_after_init() {
        let args = ["init".into(), "--backend".into(), "toolbx".into()];
        assert_eq!(
            parse_backend(&args),
            Some((Some(Backend::Toolbx), &args[..1]))
        );
    }

    #[test]
    fn leaves_backend_options_in_forwarded_command() {
        let args = [
            "--".into(),
            "echo".into(),
            "--backend".into(),
            "other".into(),
        ];
        assert_eq!(parse_backend(&args), Some((None, args.as_slice())));
    }

    #[test]
    fn parses_init() {
        assert_eq!(parse_operation(&["init".into()]), Some(Operation::Init));
    }

    #[test]
    fn rejects_removed_edit_command() {
        assert_eq!(parse_operation(&["edit".into(), "vim".into()]), None);
    }

    #[test]
    fn parses_preflight_device_paths() {
        let args = [
            "preflight".into(),
            "/dev/dri/renderD128".into(),
            "/dev/accel/accel0".into(),
        ];
        assert_eq!(
            parse_operation(&args),
            Some(Operation::Preflight(&args[1..]))
        );
        assert_eq!(
            parse_operation(&["preflight".into()]),
            Some(Operation::Preflight(&[]))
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
