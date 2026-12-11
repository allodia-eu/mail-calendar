// Serializes ContentDialogs and provides a confirm shortcut. WinUI throws
// InvalidOperationException ("Only a single ContentDialog can be open at any time") if a
// second dialog opens while one is showing in the same window, which a fast double-click on a
// Compose/Reply/destructive button would otherwise trigger inside an async void handler (an
// unhandled crash). Routing every dialog through here drops the second show instead. The limit is
// per XamlRoot, so each window (the shell, Settings) keeps its own: a question in one is never
// dropped for a dialog open in the other.
//
// It refuses an UNROOTED dialog on the same terms, and for the same reason. Several prompts are
// raised by a core signal rather than by a click, and those signals arrive while the window is
// still being constructed: `ShowAsync` on an element with no XamlRoot throws ArgumentException
// ("This element does not have a XamlRoot"), which inside an `async void` reaches no catch and
// takes the process down. A caller that must not lose its question waits for a root of its own
// accord; this is the floor under the ones that would otherwise crash.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Allodia.Mailcal.Dialogs;

/// <summary>Shows ContentDialogs one at a time and builds confirm dialogs.</summary>
internal static class DialogHelper
{
    // The roots with a dialog on screen. Touched on the UI thread only.
    private static readonly HashSet<XamlRoot> Open = [];

    /// <summary>Whether a dialog is on screen in <paramref name="root"/>'s window, so a second
    /// show there would be dropped. A root that is not there yet has none.</summary>
    /// <remarks>
    /// A dropped show returns <c>None</c>, which is the same answer the close button gives, so a
    /// caller whose question may be asked only once cannot tell the two apart afterwards. It asks
    /// this first instead, and comes back later.
    /// </remarks>
    public static bool IsShowing(XamlRoot? root) => root is not null && Open.Contains(root);

    /// <summary>
    /// Closes every dialog open in <paramref name="root"/>'s window, as None: a window put away to be
    /// shown again for something else must not bring back a question about what it showed before.
    /// </summary>
    public static void HideAll(XamlRoot? root)
    {
        if (root is null)
        {
            return;
        }
        foreach (var popup in VisualTreeHelper.GetOpenPopupsForXamlRoot(root))
        {
            if (popup.Child is ContentDialog dialog)
            {
                dialog.Hide();
            }
        }
    }

    /// <summary>
    /// Completes once no dialog is open in <paramref name="root"/>'s window, for a caller that must
    /// not lose its question.
    /// </summary>
    /// <remarks>
    /// <c>Hide()</c> does not close a dialog synchronously: <see cref="IsShowing(XamlRoot?)"/> stays true
    /// until the awaited show resumes, so a dialog raised in the same turn as another's close
    /// would be dropped.
    /// </remarks>
    public static async Task WhenIdleAsync(XamlRoot? root)
    {
        while (IsShowing(root))
        {
            await Task.Delay(50);
        }
    }

    /// <summary>
    /// Shows <paramref name="dialog"/>, or returns <c>None</c> if one is already open in its window
    /// or this one has nowhere to open.
    /// </summary>
    public static async Task<ContentDialogResult> ShowAsync(ContentDialog dialog)
    {
        if (IsShowing(dialog.XamlRoot))
        {
            return ContentDialogResult.None;
        }
        // No XamlRoot, no dialog. Showing anyway is a crash rather than a bad dialog (see the
        // header), and there is nothing to show it in either way, so this drops the prompt and
        // says so: a caller reaching here asked before its window had a tree, which is a bug in
        // the caller and leaves no other trace. The line names no copy, the dialog's own title
        // included, because a title can carry a subject or a name.
        if (dialog.XamlRoot is not { } root)
        {
            Log.Warn("dropped a dialog raised before its window had a visual tree to open it in");
            return ContentDialogResult.None;
        }
        Open.Add(root);
        FrameworkElement? themeRoot = null;
        void SyncTheme(FrameworkElement sender, object _) => dialog.RequestedTheme = sender.ActualTheme;
        try
        {
            // A ContentDialog opens in the XamlRoot's popup tree, not under the element that
            // created it. Mirror the content root while the popup is open, including an appearance
            // pick in this dialog and a host-theme change while following the system.
            if (dialog.RequestedTheme == ElementTheme.Default
                && root.Content is FrameworkElement content)
            {
                themeRoot = content;
                content.ActualThemeChanged += SyncTheme;
                dialog.RequestedTheme = content.ActualTheme;
            }
            return await dialog.ShowAsync();
        }
        finally
        {
            if (themeRoot is not null)
            {
                themeRoot.ActualThemeChanged -= SyncTheme;
            }
            Open.Remove(root);
        }
    }

    /// <summary>Shows a standard confirm dialog (destructive primary + a close button). The close
    /// button is "Cancel" unless <paramref name="closeText"/> names the specific way out, the
    /// discard-draft prompt, for one, offers "Keep editing", which says what staying actually
    /// does. <paramref name="automationId"/> names the dialog itself for UI Automation, for a
    /// prompt a script has to tell apart from the others without reading its copy.</summary>
    public static Task<ContentDialogResult> ConfirmAsync(
        XamlRoot root,
        string title,
        string content,
        string primaryText,
        string? closeText = null,
        string? automationId = null) =>
        ShowAsync(Confirm(root, title, content, primaryText, closeText, automationId));

    /// <summary>The dialog <see cref="ConfirmAsync"/> shows, for a caller that holds its action
    /// or closes it from outside before showing it.</summary>
    public static ContentDialog Confirm(
        XamlRoot root,
        string title,
        string content,
        string primaryText,
        string? closeText = null,
        string? automationId = null)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = root,
            Title = title,
            Content = content,
            PrimaryButtonText = primaryText,
            CloseButtonText = closeText ?? L10n.ActionCancel(),
            DefaultButton = ContentDialogButton.Close,
        };
        if (automationId is not null)
        {
            AutomationProperties.SetAutomationId(dialog, automationId);
        }
        return dialog;
    }

    /// <summary>Says something the user can only acknowledge: one button, because there is
    /// nothing to decide. <paramref name="content"/> may be empty, for a title that is already
    /// the whole sentence.</summary>
    public static Task<ContentDialogResult> TellAsync(
        XamlRoot root, string title, string content = "") =>
        ShowAsync(new ContentDialog
        {
            XamlRoot = root,
            Title = title,
            Content = string.IsNullOrEmpty(content) ? null : content,
            CloseButtonText = L10n.ActionClose(),
            DefaultButton = ContentDialogButton.Close,
        });

    /// <summary>Asks which occurrences a write on a repeating event meant: <c>Primary</c> is this
    /// event alone, <c>Secondary</c> is the whole series, and closing writes nothing. The core has
    /// no default here and neither does this, acting on one Tuesday and acting on the standup are
    /// different requests, and only the user knows which they meant.</summary>
    public static Task<ContentDialogResult> ScopeAsync(XamlRoot root, string title) =>
        ShowAsync(new ContentDialog
        {
            XamlRoot = root,
            Title = title,
            PrimaryButtonText = L10n.EventSeriesScopeThis(),
            SecondaryButtonText = L10n.EventSeriesScopeAll(),
            CloseButtonText = L10n.ActionCancel(),
            DefaultButton = ContentDialogButton.Close,
        });
}
