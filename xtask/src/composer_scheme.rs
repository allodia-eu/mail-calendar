//! Fails when a host of the shared editor does not tell it the app's light or dark, or the page its
//! message is written on (`docs/reading-dark-mode.md`, "Writing in a dark app").
//!
//! The bundle draws its toolbar and panels in the scheme its host names through
//! `setComposerScheme` (`clients/composer/src/scheme.ts`; in the command table of `main.ts`, set
//! on the window and on a framing page's port), and falls back to the web view's
//! `prefers-color-scheme` until one does. That fallback is right on some engines and wrong on
//! others: WebView2, Android's WebView and WebKitGTK answer the system, so a Light or Dark chosen
//! in the app is missed. A host that stops naming the scheme still draws a toolbar, in the system's
//! colours inside the app's, and nothing throws, logs or fails a build.
//!
//! The page fails the same way: a host that stops naming it leaves the message on the light page in
//! a dark app. Each editor surface (the composer, the signature editor, and the automatic reply's
//! message where a client hosts it) is checked on every client, at the place that names the scheme
//! and the page on load and on change, plus the scripts the client builds.

use std::path::Path;

use crate::git;

/// One thing a client has to say, and where.
struct Site {
    client: &'static str,
    file: &'static str,
    needle: &'static str,
    /// What is lost when it goes, for the report.
    what: &'static str,
}

const SITES: &[Site] = &[
    Site {
        client: "bundle",
        file: "clients/composer/src/main.ts",
        needle: "  setComposerScheme: (",
        what: "the hook every host calls",
    },
    Site {
        client: "bundle",
        file: "clients/composer/src/main.ts",
        needle: "  setComposerPage: (",
        what: "the hook a host puts the message on its page through",
    },
    Site {
        client: "bundle",
        file: "clients/composer/src/main.ts",
        needle: "preset.composerPage",
        what: "the page a host hands over before the document runs",
    },
    Site {
        client: "android",
        file: "clients/android/app/src/main/java/eu/allodia/mailcal/EditorWebView.kt",
        needle: "window.setComposerScheme(",
        what: "the script both editors send",
    },
    Site {
        client: "android",
        file: "clients/android/app/src/main/java/eu/allodia/mailcal/ComposerEditorHost.kt",
        needle: "composerSchemeScript(",
        what: "the composer's scheme",
    },
    Site {
        client: "android",
        file: "clients/android/app/src/main/java/eu/allodia/mailcal/BodyEditorWindow.kt",
        needle: "composerAppearanceScript(",
        what: "the body editor's scheme (signatures, automatic replies)",
    },
    Site {
        client: "android",
        file: "clients/android/app/src/main/java/eu/allodia/mailcal/ComposerPage.kt",
        needle: "composerSchemeScript(",
        what: "the scheme beside the page, which both editors send on a change",
    },
    Site {
        client: "android",
        file: "clients/android/app/src/main/java/eu/allodia/mailcal/ComposerPage.kt",
        needle: "composerPagePreloadScript(",
        what: "the page both editors hand over before the document runs",
    },
    Site {
        client: "apple",
        file: "clients/apple/Packages/MailcalKit/Sources/MailcalUI/EditorHost.swift",
        needle: "window.setComposerScheme(",
        what: "the script both editors send",
    },
    Site {
        client: "apple",
        file: "clients/apple/Packages/MailcalKit/Sources/MailcalUI/EditorHost.swift",
        needle: "composerPagePreloadScript(",
        what: "the page both editors hand over before the document runs",
    },
    Site {
        client: "apple",
        file: "clients/apple/Packages/MailcalKit/Sources/MailcalUI/RichComposerView.swift",
        needle: "host.follow(",
        what: "the composer's scheme",
    },
    Site {
        client: "apple",
        file: "clients/apple/Packages/MailcalKit/Sources/MailcalUI/SignatureEditorView.swift",
        needle: "host.follow(",
        what: "the signature editor's scheme",
    },
    Site {
        client: "apple",
        file: "clients/apple/Packages/MailcalKit/Sources/MailcalUI/AutomaticReplyEditor.swift",
        needle: "host.follow(",
        what: "the automatic reply editor's scheme",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/composer_scheme.rs",
        needle: "window.setComposerScheme(",
        what: "the script both editors send",
    },
    // The page the message is written on (`docs/reading-dark-mode.md`, rule 10): named in the same
    // script, and moved by the dark-messages preference as well as by the app's scheme.
    Site {
        client: "linux",
        file: "clients/linux/src/ui/composer_scheme.rs",
        needle: "composer_page_script(",
        what: "the page both editors are put on",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/composer_scheme.rs",
        needle: "composer_page_preload_script(",
        what: "the page both editors open on, before the first frame",
    },
    // A load replaces every script the view had, so the preload travels with the load itself.
    Site {
        client: "linux",
        file: "clients/linux/src/ui/composer.rs",
        needle: "load_editor(EDITOR_HTML, &super::composer_scheme::preload())",
        what: "the composer's page before its first frame",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/settings/signature_editor.rs",
        needle: "load_editor(EDITOR_HTML, &super::super::composer_scheme::preload())",
        what: "the signature editor's page before its first frame",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/update_pull.rs",
        needle: "composer_scheme::follow_dark_messages(",
        what: "the page following the dark-messages preference",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/composer_seed.rs",
        needle: "composer_scheme::current_script()",
        what: "the composer's scheme at load",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/composer.rs",
        needle: "composer_scheme::follow(",
        what: "the composer's scheme on change",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/settings/signature_editor.rs",
        needle: "composer_scheme::current_script()",
        what: "the signature editor's scheme at load",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/settings/signature_editor.rs",
        needle: "composer_scheme::follow(",
        what: "the signature editor's scheme on change",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/settings/automatic_replies_host.rs",
        needle: "load_editor(EDITOR_HTML, &composer_scheme::preload())",
        what: "the automatic reply editor's page before its first frame",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/settings/automatic_replies_message.rs",
        needle: "composer_scheme::current_script()",
        what: "the automatic reply editor's scheme at load",
    },
    Site {
        client: "linux",
        file: "clients/linux/src/ui/settings/automatic_replies_host.rs",
        needle: "composer_scheme::follow(",
        what: "the automatic reply editor's scheme on change",
    },
    // One host serves both editors on Windows.
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Services/EditorWebView.cs",
        needle: "window.setComposerScheme(",
        what: "the script both editors send",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Services/EditorWebView.cs",
        needle: "ActualThemeChanged += (_, _) => _ = SyncSchemeAsync();",
        what: "both editors' scheme on change",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Services/EditorWebView.cs",
        needle: "await SyncSchemeAsync();",
        what: "both editors' scheme at load",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Services/EditorWebView.cs",
        needle: "MailcalBindingsMethods.ComposerPagePreloadScript",
        what: "the page both editors hand over before the document runs",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Services/EditorWebView.cs",
        needle: "MailcalBindingsMethods.ComposerPageScript(",
        what: "the page both editors name on load and on change",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Views/ComposerView.xaml.cs",
        needle: "_editor.Model = model;",
        what: "the composer's page",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Settings/SettingsView.SignatureEditor.cs",
        needle: "{ Model = _model }",
        what: "the signature editor's page",
    },
    Site {
        client: "windows",
        file: "clients/windows/Mailcal/Settings/AutomaticReplyEditor.cs",
        needle: "{ Model = model, PageReady = ReadyAsync }",
        what: "the automatic reply editor's page",
    },
];

/// Runs the check. `Ok(true)` means every host names the app's scheme.
///
/// # Errors
///
/// Fails when git cannot list the tree. A file it does not list is reported as a failure instead,
/// since a moved host is exactly the change this exists to notice.
pub(crate) fn run(root: &Path) -> Result<bool, String> {
    let files: Vec<&str> = SITES.iter().map(|site| site.file).collect();
    let listed = git::listed(root, &files)?;
    let failures = failures(SITES, |file| {
        listed
            .iter()
            .any(|name| name == file)
            .then(|| git::read(root, file).ok())
            .flatten()
    });
    if failures.is_empty() {
        println!(
            "Editor scheme: named at {} sites across the bundle and 4 clients.",
            SITES.len()
        );
        return Ok(true);
    }
    eprintln!("A host of the shared editor no longer names the app's light or dark:\n");
    for failure in &failures {
        eprintln!("  {failure}");
    }
    eprintln!(
        "\nWithout it the toolbar follows the web view's own scheme, which on some platforms is \
         the system's.\nRestore the call, or move this check with it."
    );
    Ok(false)
}

fn failures(sites: &[Site], read: impl Fn(&str) -> Option<String>) -> Vec<String> {
    sites
        .iter()
        .filter_map(|site| match read(site.file) {
            None => Some(format!(
                "{}: {} is missing: did the host move? ({})",
                site.client, site.file, site.what
            )),
            Some(text) if !text.contains(site.needle) => Some(format!(
                "{}: {} no longer has `{}`: {} is lost",
                site.client, site.file, site.needle, site.what
            )),
            Some(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Site, failures};

    const SITE: Site = Site {
        client: "apple",
        file: "a.swift",
        needle: "host.setDark(",
        what: "the composer's scheme",
    };

    #[test]
    fn a_site_that_still_calls_passes() {
        let found = failures(&[SITE], |_| Some("editor.host.setDark(true)".to_owned()));
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn a_removed_call_and_a_moved_file_both_fail() {
        assert_eq!(failures(&[SITE], |_| Some(String::new())).len(), 1);
        assert_eq!(failures(&[SITE], |_| None).len(), 1);
    }
}
