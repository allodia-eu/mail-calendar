//! Message files the desktop hands this app to open: a saved `.eml` double-clicked or opened with
//! "Open With" (`docs/os-integration.md`, "Opening a message file").
//!
//! The desktop entry lists `message/rfc822` beside the types a share attaches, and both arrive
//! through `Exec=mailcal %U`. An open is a file and a share is an attachment, so a file named on
//! the command line that the desktop's content database types as a message is taken here and
//! opens read-only, while `--attach` always attaches, whatever it names. The type only routes:
//! whether the bytes are a message is the core's to say when it reads them.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use crate::share;

/// The media type a message file carries.
const MESSAGE_MEDIA_TYPE: &str = "message/rfc822";

/// Splits a command line into the message files it opens and what is left for the share parser,
/// which then sees the same argv less those files, the program name included.
///
/// `--attach` and the argument after it are always left: a local process naming a `.eml` to
/// attach wants it attached. Every other flag is left as it stands, for the reason
/// [`share::prefill_arguments`] gives.
pub(crate) fn take_arguments(arguments: &[OsString]) -> (Vec<PathBuf>, Vec<OsString>) {
    let mut files = Vec::new();
    let mut rest = Vec::with_capacity(arguments.len());
    let mut arguments = arguments.iter();
    rest.extend(arguments.next().cloned());
    while let Some(argument) = arguments.next() {
        if argument == OsStr::new(share::ATTACH_FLAG) {
            rest.push(argument.clone());
            rest.extend(arguments.next().cloned());
            continue;
        }
        if !argument.as_encoded_bytes().starts_with(b"-")
            && let Some(path) = share::argument_path(argument)
            && is_message(&path)
        {
            files.push(path);
            continue;
        }
        rest.push(argument.clone());
    }
    (files, rest)
}

/// Whether the desktop types `path` as a message, by its name as the share path types a file.
fn is_message(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| share::media_type_for(&name.to_string_lossy()) == MESSAGE_MEDIA_TYPE)
}

/// The reading window a message file opens in: its full path, symbolic links resolved where the
/// file can be reached, so the same file opened twice reaches the window already up. The prefix
/// keeps it apart from a mailbox message's `account/key`.
pub(crate) fn window_id(path: &Path) -> String {
    let full = std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf());
    format!("file:{}", full.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use std::{ffi::OsString, path::Path};

    use super::{take_arguments, window_id};

    fn seed(dir: &tempfile::TempDir, name: &str) -> OsString {
        let path = dir.path().join(name);
        std::fs::write(&path, b"bytes").expect("seed a file");
        path.into_os_string()
    }

    fn argv(rest: &[OsString]) -> Vec<OsString> {
        let mut arguments = vec![OsString::from("mailcal")];
        arguments.extend_from_slice(rest);
        arguments
    }

    #[test]
    fn an_opened_message_file_is_opened_and_not_shared() {
        let dir = tempfile::tempdir().expect("a scratch directory");
        let message = seed(&dir, "saved.eml");
        let (files, rest) = take_arguments(&argv(std::slice::from_ref(&message)));
        assert_eq!(files, vec![Path::new(&message).to_path_buf()]);
        assert_eq!(rest, argv(&[]), "nothing is left to attach");
        assert!(crate::share::prefill_arguments(&rest).is_none());
    }

    #[test]
    fn a_file_uri_opens_as_a_path_does() {
        // What `Exec=mailcal %U` delivers for a double-click.
        let dir = tempfile::tempdir().expect("a scratch directory");
        let message = seed(&dir, "uri.eml");
        let uri = OsString::from(format!("file://{}", message.to_string_lossy()));
        let (files, _) = take_arguments(&argv(&[uri]));
        assert_eq!(files, vec![Path::new(&message).to_path_buf()]);
    }

    #[test]
    fn the_attach_flag_still_attaches_a_message_file() {
        let dir = tempfile::tempdir().expect("a scratch directory");
        let message = seed(&dir, "attach-me.eml");
        let arguments = argv(&[OsString::from("--attach"), message.clone()]);
        let (files, rest) = take_arguments(&arguments);
        assert_eq!(
            files,
            Vec::<std::path::PathBuf>::new(),
            "an attach is never an open"
        );
        assert_eq!(rest, arguments);
        let prefill = crate::share::prefill_arguments(&rest).expect("a share");
        assert_eq!(prefill.attachments.len(), 1);
        assert_eq!(prefill.attachments[0].path, message.to_string_lossy());
    }

    #[test]
    fn other_files_opened_beside_a_message_are_shared_as_before() {
        let dir = tempfile::tempdir().expect("a scratch directory");
        let message = seed(&dir, "saved.eml");
        let report = seed(&dir, "report.pdf");
        let (files, rest) = take_arguments(&argv(&[report.clone(), message.clone()]));
        assert_eq!(files, vec![Path::new(&message).to_path_buf()]);
        let prefill = crate::share::prefill_arguments(&rest).expect("a share");
        assert_eq!(prefill.attachments.len(), 1);
        assert_eq!(prefill.attachments[0].path, report.to_string_lossy());
    }

    #[test]
    fn a_message_file_that_is_not_a_message_is_still_the_cores_to_refuse() {
        // The name routes; the bytes are read by the core, which refuses a picture renamed `.eml`.
        let dir = tempfile::tempdir().expect("a scratch directory");
        let picture = dir.path().join("picture.eml");
        std::fs::write(&picture, b"\x89PNG\r\n\x1a\n").expect("seed a picture");
        let (files, _) = take_arguments(&argv(&[picture.clone().into_os_string()]));
        assert_eq!(files, vec![picture]);
    }

    #[test]
    fn a_launch_naming_nothing_opens_nothing() {
        let (files, rest) = take_arguments(&argv(&[OsString::from("--calendar")]));
        assert_eq!(files, Vec::<std::path::PathBuf>::new());
        assert_eq!(rest, argv(&[OsString::from("--calendar")]));
    }

    #[test]
    fn the_same_file_reached_two_ways_is_one_window() {
        let dir = tempfile::tempdir().expect("a scratch directory");
        let message = seed(&dir, "twice.eml");
        let link = dir.path().join("link.eml");
        std::os::unix::fs::symlink(&message, &link).expect("link the file");
        let dotted = dir.path().join(".").join("twice.eml");
        let id = window_id(Path::new(&message));
        assert!(id.starts_with("file:/"));
        assert_eq!(window_id(&link), id);
        assert_eq!(window_id(&dotted), id);
        assert_ne!(window_id(&dir.path().join("other.eml")), id);
    }
}
