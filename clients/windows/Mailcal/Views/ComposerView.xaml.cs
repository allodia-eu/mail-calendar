// The rich composer, hosted in the reading-pane slot (it used to be a ContentDialog, which
// blacked out the mailbox behind it). It hosts only the bundled editor asset in a
// dedicated WebView2, then asks Rust to validate/render/queue the composer document.
//
// THE WEBVIEW2 GATES THIS USES ARE A CROSS-PLATFORM CONTRACT, see docs/composer-security.md,
// "Layer 3, Native WebView host gates". They no longer live here: they are EditorWebViewHost
// (Services/EditorWebView.cs), which the Settings signature editor hosts the same bundle through,
// so there is one definition and the two cannot drift, the same collapse Android made into
// EditorWebView.kt. Do not relax one without updating that doc (rule AND matrix) and every other
// platform.

using Allodia.Mailcal.Dialogs;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;
using Microsoft.Windows.Storage.Pickers;
using Windows.Storage;

namespace Allodia.Mailcal.Views;

/// <summary>A rich HTML composer for a new message, reply, reply-all, or forward, rendered in the
/// detail column in place of the reading pane. Every kind exposes editable To/Cc/Bcc fields,
/// reply/reply-all open with To/Cc pre-filled from the core, new/forward open empty, and every
/// kind edits the Subject (a reply/forward opens with the core's derived Re:/Fwd:). Every kind
/// shares the one hardened editor host.</summary>
// WUI4002 looks for the WebView2's initialisation in this file only. It happens in EditorWebView,
// the host every composer and the signature editor share (Services/EditorWebView.cs).
#pragma warning disable WUI4002
public sealed partial class ComposerView : UserControl
#pragma warning restore WUI4002
{
    private MailboxModel? _model;
    private ComposeContext? _request;
    private Action? _onDone;

    // The hardened host of the shared editor bundle, the same one the Settings signature editor
    // uses. Built here rather than in Init so the field is never null.
    private readonly EditorWebViewHost _editor;

    /// <summary>The editor document as it stood once the bundle had loaded and the quoted original
    /// (if any) had been seeded, the "user hasn't typed anything yet" baseline the discard prompt
    /// compares against. Null until the editor is ready, at which point nothing can have been typed
    /// into it yet.</summary>
    private string? _seedDocument;

    /// <summary>Whether the user has edited a header field (To/Cc/Bcc/Subject) since the composer
    /// opened. Tracked eagerly because it needs no round-trip into the editor.</summary>
    private bool _headersDirty;

    /// <summary>Recognises the Subject's TextChanged for the value the composer opened with, which
    /// WinUI raises after the tracking is armed. Null until the composer is bound.</summary>
    private OpeningTextEcho? _subjectEcho;

    /// <summary>Whether the editor bundle has parsed, so its <c>window.*</c> hooks exist. Anything
    /// the user can trigger that talks to the editor gates on this.</summary>
    private bool _editorReady;

    /// <summary>Initialises the control.</summary>
    public ComposerView()
    {
        this.InitializeComponent();
        _editor = new EditorWebViewHost(Editor) { PageReady = OnEditorReadyAsync, HostRequested = OnHostRequested, Posted = OnEditorPosted, SendRequested = OnSendChord };
        ListenForWheel();
        HistoryKeys.RedoOnShiftChord(SubjectBox);
        var sendKey = L10n.ShortcutSendWindowsLinux();
        ToolTipService.SetToolTip(SendButton, $"{L10n.ActionSend()} ({sendKey})");
        AutomationProperties.SetAcceleratorKey(SendButton, sendKey);
    }

    /// <summary>Binds the composer to a request and starts loading the editor. <paramref name="onDone"/>
    /// is invoked once the composer is finished, after a successful send or a Discard, and the
    /// shell restores the reading pane.</summary>
    internal void Init(MailboxModel model, ComposeContext request, Action onDone)
    {
        _model = model;
        _request = request;
        // The message is written on the page a reading view would draw it on
        // (docs/reading-dark-mode.md, "Writing in a dark app").
        _editor.Model = model;
        // A forward, a stored draft and a share open the composer already holding files, and the
        // core holds them (ComposerView.Files.cs). Drawn here rather than in the loaded handler so
        // the tiles are there on the first render. Attach is drawn with them, so a composer the
        // core cannot answer for still has it.
        ShowFiles(model.ComposerFilesOf(request.Composition) ?? NoFiles);
        ShowImportance(model.ComposerImportanceOf(request.Composition));
        // A forward whose files could not be read opens saying so. Silence here would be a
        // message the user sends believing the original had nothing attached.
        if (request.AttachmentsFailed)
        {
            ShowError(L10n.ComposeForwardAttachmentsFailed());
        }
        else if (request.InitialError is { } error)
        {
            ShowError(error);
        }
        _onDone = onDone;

        TitleText.Text = request.Title;
        // The From dropdown opens on the account the core opened the composer on; the first is only
        // what a list that has not yet caught up with the core falls to, because a blank From field
        // would be the failure the picker exists to prevent. With one account there is
        // nothing to choose, so the read-only row shows in its place; the dropdown is still
        // populated and selected behind it, because OnSend reads the account off it either way.
        foreach (var account in model.Accounts)
        {
            FromBox.Items.Add(account);
        }
        FromBox.SelectedItem = model.Accounts.FirstOrDefault(a => a.Id == request.InitialFrom)
            ?? model.Accounts.FirstOrDefault();
        if (model.Accounts.Count <= 1)
        {
            FromBox.Visibility = Visibility.Collapsed;
            FromRow.Visibility = Visibility.Visible;
            FromAddress.Text = (FromBox.SelectedItem as AccountItem)?.SendLabel ?? string.Empty;
        }

        // The three recipient fields. Autosuggest is wired before the prefill so a reply's To is
        // rendered by a field that already knows how to complete the next one; the lookup itself
        // hops off the UI thread inside the model.
        foreach (var (field, label, automationId) in new[]
                 {
                     (ToField, L10n.ComposeTo(), "ToField"),
                     (CcField, L10n.ComposeCc(), "CcField"),
                     (BccField, L10n.ComposeBcc(), "BccField"),
                 })
        {
            field.Label = label;
            field.InputAutomationId = automationId;
            field.SuggestionsFor = model.RecipientSuggestionsAsync;
            field.RecipientsChanged += OnRecipientsChanged;
        }
        // Seeded, not assigned raw: every address the request carries is finished, so all of them
        // render as pills. The field's own rule reads whatever follows the last comma as the token
        // the user is typing, which is right for a keystroke and wrong for a pre-fill, it left a
        // reply-all's last recipient as loose text beside one pill (RecipientTokens.Seeded).
        ToField.Text = RecipientTokens.Seeded(request.InitialTo);
        CcField.Text = RecipientTokens.Seeded(request.InitialCc);
        // Set before the dirty tracking is armed below, so arriving prefilled is the request's
        // doing rather than the user's.
        BccField.Text = RecipientTokens.Seeded(request.InitialBcc);
        // Editable whatever the composer is for. A reply and a forward open with the core's
        // derived `Re:`/`Fwd:` already in it, and renaming a thread here is what the user means
        // by editing it: the field's value is what gets sent. Its TextChanged for this value
        // arrives after the tracking is armed, so the echo tells it apart (OpeningTextEcho).
        _subjectEcho = new OpeningTextEcho(request.InitialSubject);
        SubjectBox.Text = request.InitialSubject;
        // Cc and Bcc open collapsed, but never over a recipient the request put there. A reply-all
        // fills Cc, and a mail link may name a Bcc, and a recipient the sender cannot see is one
        // they cannot remove (docs/composer-security.md, Gate 12). Applied rather than left to the
        // Checked handler: assigning `false` to something already unchecked raises nothing.
        CcBccToggle.IsChecked = RecipientTokens.RevealsCcBcc(request.InitialCc, request.InitialBcc);
        ApplyCcBcc();
        // Send is gated on a non-empty To, exactly as the dialog's PrimaryButton was.
        SendButton.IsEnabled = !string.IsNullOrWhiteSpace(ToField.Text);

        // The style toggle shows only when there is a quoted original AND the user opted into
        // per-message styling in Settings, off by default, so an ordinary reply shows no picker
        // and just uses the app default. Its initial selection reflects that default; the editor
        // isn't ready yet, so the Checked handler below no-ops (it guards on a null CoreWebView2)
        // until the page has loaded.
        if (request.ShowsStylePicker)
        {
            QuoteStylePanel.Visibility = Visibility.Visible;
            if (request.QuoteStyle == QuoteStyleChoice.LineAndHeader)
            {
                QuoteLineHeaderRadio.IsChecked = true;
            }
            else
            {
                QuoteIndentedRadio.IsChecked = true;
            }
        }

        // The Signature control and the library behind it (ComposerView.Signature.cs). Built before
        // the editor loads, because the page-ready seeding reads the resolved signature off it.
        InitSignatures();

        // Pre-filled recipients are the request's doing, not the user's, arm the dirty tracking
        // only once they are in place, so a reply doesn't open already "dirty".
        _headersDirty = false;
        // Likewise the draft half, so the pre-fill does not read as an edit and start the interval
        // (ComposerView.Drafts.cs).
        InitDrafts(model, request);
        _ = LoadEditorAsync();
    }

    /// <summary>
    /// Whether the user has changed anything since the composer opened, or in the composer it was
    /// moved from, the question both leaving
    /// (save or only close) and Discard (ask or not) turn on. True as soon as a header field is edited; otherwise the
    /// editor document is compared against the seed it opened with, so a reply that merely carries
    /// its quoted original does NOT count as dirty until something is actually written above it
    /// (and flipping the quote-style toggle, which rewrites the document, does).
    /// <para>Whether the files changed is the core's answer (docs/composer-layout.md, rule 8): a
    /// forward's originals and a stored draft's own are not the user's writing, a file they picked,
    /// dropped or shared is, and so is taking one off.</para>
    /// </summary>
    internal async Task<bool> IsDirtyAsync()
    {
        // A composer moved from another view was written in there, whatever it opened holding here.
        if (_request?.Moved?.Written == true || _headersDirty || _files?.Changed == true
            || _importance?.Changed == true)
        {
            return true;
        }
        // No seed yet means the editor bundle hasn't finished loading, so nothing can have been
        // typed into it. Treat that as clean: there is nothing to save and nothing to ask about.
        if (_seedDocument is null || _editor.Core is null)
        {
            return false;
        }
        try
        {
            return await ReadDocumentAsync() != _seedDocument;
        }
        catch (Exception ex)
        {
            // Can't tell, so err toward keeping the draft: save on leaving, ask before discarding.
            Log.Warn($"composer: couldn't read the document to check for edits ({ex.GetType().Name})");
            return true;
        }
    }

    /// <summary>Tears the editor down. The composer is built fresh per draft rather than reused, so
    /// nothing, a document, a quote, an attachment list, can leak from one message into the next;
    /// this releases the WebView2 that backed it.</summary>
    internal void Teardown()
    {
        // Before the editor goes: a composition nothing else finished is forgotten here, and leaves
        // the stored draft in Drafts (docs/drafts.md).
        TeardownDrafts();
        TeardownSignatures();
        _editor.Close();
        ReleaseProbe.Watch(this, "composer");
    }

    // The chord out of the body. Send's own enablement is the gate (the same one that greys the
    // button), and OnSend greys the button before it awaits, so a second press while a send is under
    // way finds it disabled.
    private void OnSendChord()
    {
        if (SendButton.IsEnabled)
        {
            OnSend(SendButton, new RoutedEventArgs());
        }
    }

    private async void OnSend(object sender, RoutedEventArgs e)
    {
        if (_model is null || _request is null)
        {
            return;
        }
        SendButton.IsEnabled = false;
        try
        {
            if (!await SendQuestionAllowsAsync())
            {
                SendButton.IsEnabled = !string.IsNullOrWhiteSpace(ToField.Text);
                return;
            }
            var documentJson = await ReadDocumentAsync();
            // The pills are a rendering of these strings, never a second source of truth, so what
            // is submitted is exactly what the user can see in the fields.
            var recipients = new Recipients(ToField.Text, CcField.Text, BccField.Text);
            var from = (FromBox.SelectedItem as AccountItem)?.Id;
            if (string.IsNullOrEmpty(documentJson) || !Submit(recipients, documentJson, from))
            {
                ShowError(L10n.ComposePrepareError());
                SendButton.IsEnabled = !string.IsNullOrWhiteSpace(ToField.Text);
                return;
            }
            PrepareError.Visibility = Visibility.Collapsed;
            _finished = true;
            _onDone?.Invoke();
        }
        catch (Exception ex)
        {
            Log.Warn($"composer: couldn't prepare document ({ex.GetType().Name})");
            ShowError(L10n.ComposePrepareError());
            SendButton.IsEnabled = !string.IsNullOrWhiteSpace(ToField.Text);
        }
    }

    /// <summary>The one error line under the composer, which more than one failure writes to: a
    /// send that couldn't be prepared, a dropped picture that couldn't be shown, a forward whose
    /// files couldn't be read. Each states which failure it is rather than leaving the previous
    /// message standing.</summary>
    internal void ShowError(string message)
    {
        PrepareError.Text = message;
        PrepareError.Visibility = Visibility.Visible;
    }

    // Every composer sends the same way, on the composition it opened on: the core joined it to the
    // message it answers or passes on when the composer opened, so a reply threads and a quoted
    // picture goes out as its part whichever way the composer was reached, and an accepted send
    // takes the stored draft away (docs/drafts.md). The Subject rides along because the field is
    // editable and what it holds is what goes out; the files are the composition's, in the core.
    private bool Submit(Recipients recipients, string documentJson, string? from) =>
        _model!.SubmitComposition(_composition, recipients, SubjectBox.Text, documentJson, from);
    private void OnToggleCcBcc(object sender, RoutedEventArgs e) => ApplyCcBcc();

    // Cc/Bcc follow the toggle, and the chevron points the way it would move them.
    private void ApplyCcBcc()
    {
        var revealed = CcBccToggle.IsChecked == true;
        CcBccPanel.Visibility = revealed ? Visibility.Visible : Visibility.Collapsed;
        CcBccChevron.Glyph = revealed ? "\uE70E" : "\uE70D";   // ChevronUp / ChevronDown
    }

    private void OnHeaderChanged(object sender, TextChangedEventArgs e)
    {
        if (_subjectEcho?.IsEdit(SubjectBox.Text) != true)
        {
            return;
        }
        _headersDirty = true;
        NoteDraftChange();
        SendButton.IsEnabled = !string.IsNullOrWhiteSpace(ToField.Text);
    }

    // A recipient changed, typed, completed from a suggestion, or removed with its pill. The same
    // two consequences as any other header edit: the draft is dirty, and Send follows To.
    private void OnRecipientsChanged(object? sender, EventArgs e)
    {
        _headersDirty = true;
        NoteDraftChange();
        SendButton.IsEnabled = !string.IsNullOrWhiteSpace(ToField.Text);
    }

    // The user flipped the per-message style toggle: re-style the quoted original in place. Until
    // the editor's WebView2 has loaded (including the programmatic check during Init), CoreWebView2
    // is null and this is a no-op.
    private async void OnQuoteStyleChanged(object sender, RoutedEventArgs e)
    {
        // Closing refuses script calls, and ReflectQuoteStyle can raise this mid-seed.
        if (_editor.Core is null || _editor.IsClosing)
        {
            return;
        }
        var token = ComposerQuote.Token(
            QuoteLineHeaderRadio.IsChecked == true
                ? QuoteStyleChoice.LineAndHeader
                : QuoteStyleChoice.Indented);
        await _editor.RunAsync($"window.setComposerQuoteStyle({EditorWebViewHost.Arg(token)})");
    }

    // A reopened quote keeps the style it was saved in, so the picker shows that one rather than the
    // app default. Selecting the radio re-styles the quote to the style it already has, which
    // changes nothing in the document.
    private void ReflectQuoteStyle(string? document)
    {
        if (QuoteStylePanel.Visibility != Visibility.Visible)
        {
            return;
        }
        switch (ComposeOpeningSeed.QuoteStyleOf(document))
        {
            case "LineAndHeader":
                QuoteLineHeaderRadio.IsChecked = true;
                break;
            case "Indented":
                QuoteIndentedRadio.IsChecked = true;
                break;
        }
    }

    private Task<string?> ReadDocumentAsync() => _editor.ReadStringAsync("composerDocument()");

    private async Task LoadEditorAsync()
    {
        try
        {
            await _editor.LoadAsync();
        }
        catch (Exception ex)
        {
            Log.Warn($"composer: couldn't load WebView2 editor ({ex.GetType().Name})");
            ShowError(L10n.ComposePrepareError());
        }
    }

    // The editor bundle has finished loading, so its window.* hooks now exist. Doing this here,
    // not right after the load, is what guarantees that; a hook called any earlier lands on an
    // undefined function and fails silently.
    //
    // The order is the contract. The signature goes LAST, after the quote: the editor decides where
    // to place it on first insert, above the quoted original when there is one, so seeding it
    // before the quote exists would put a reply's signature at the bottom, under the message it is
    // replying to. And the baseline snapshot goes after both, or a composer that merely opened with
    // what the account gave it would already count as edited.
    private async Task OnEditorReadyAsync()
    {
        // From here on the bundle's hooks are defined, which is what makes a live signature swap on
        // a From change safe to attempt (ComposerView.Signature.cs). Set before the seeding rather
        // than after it, so a seed that throws does not leave the sender silently unable to swap.
        _editorReady = true;
        try
        {
            // The chrome's own strings, before any content seed. They are independent of the seeds,
            // the placeholder lives on the editor element's dataset, which replacing the document
            // does not touch, but sending them first matches the other clients' open-time order.
            await _editor.RunAsync(ComposerLabels.Script());
            // The message scrolls in its own box under its toolbar (docs/composer-layout.md,
            // rule 5), switched on before the announce, which sends the page's first reports.
            await _editor.RunAsync("window.useFramedComposer()");
            await _editor.RunAsync(MailcalBindingsMethods.ComposerHostRequestsScript());
            // A composer moved here keeps where its column was scrolled to.
            _wheelDownHeld = null;
            HoldWheelDown();
            // One body seed, whichever way the composer was reached: a fresh reply's or forward's
            // quote, a stored message's own HTML, or the text a link, a share or an assistant
            // brought. Each assigns the WHOLE body, so it goes ahead of the signature. Nothing about
            // it is logged (docs/logging.md).
            // A moved composer's document is the whole message as it was left, its signature
            // included, so nothing else is seeded over it.
            if (_request?.Moved is { } moved)
            {
                await _editor.RunAsync($"window.setComposerDocument({EditorWebViewHost.Arg(moved.DocumentJson)})");
            }
            else if (_request?.Quote is { } quote)
            {
                await _editor.RunAsync($"window.setComposerQuote({EditorWebViewHost.Arg(quote)})");
            }
            else if (ComposerBodySeed.Script(_request?.StoredHtml, _request?.InitialBody) is { } body)
            {
                await _editor.RunAsync(body);
            }
            if (_request?.Moved is null)
            {
                await ApplySignatureAsync();
            }
            // A reopened quote shows one style's attribution; the other is completed from its
            // original, so the style picker switches it to a full one (docs/drafts.md).
            if (_request?.QuoteAttribution is { } attribution)
            {
                await _editor.RunAsync(
                    $"window.completeComposerQuoteAttribution({EditorWebViewHost.Arg(attribution)})");
            }
            _seedDocument = await ReadDocumentAsync();
            ReflectQuoteStyle(_seedDocument);
            // The core decides where the caret opens (ComposeOpening.OpensInBody). It is placed
            // here rather than earlier: after the seed snapshot, never before, moving it must not
            // be mistaken for the user having typed, or the composer opens already dirty and
            // prompts to discard on close.
            if (_request?.Opening.OpensInBody == true)
            {
                // The WebView2 has to take focus itself as well as the DOM element, or the caret
                // sits in the editor while keystrokes go to the shell.
                Editor.Focus(FocusState.Programmatic);
                await _editor.RunAsync("window.focusComposerBody()");
            }
            else
            {
                // Nothing addresses it yet (a new message or a forward): To is where the user has
                // to begin.
                ToField.FocusInput();
            }
            // Last, so neither the seeds nor the caret count as an edit (ComposerView.Drafts.cs).
            await BaselineEditorRevisionAsync();
            // A draft already made for this composition reaches this editor now, which in a composer
            // moved here only follows what its body holds.
            RefreshReplyDraft();
        }
        catch (OperationCanceledException) when (_editor.IsClosing)
        {
            // The composer was closed while its editor was being seeded: nothing more to do, and
            // nothing to tell the UI suites.
            Log.Debug("composer: closed before the editor was seeded");
            return;
        }
        catch (Exception ex)
        {
            // Leaves _seedDocument null: IsDirtyAsync then falls back to the header fields alone.
            Log.Warn($"composer: couldn't seed the editor ({ex.GetType().Name})");
        }
        // The UI suites click and type into the editor only from here: before it, a keystroke can
        // land in a page that is still being seeded, or be taken for the seed itself.
        TestAgent.Signal(Editor, "seeded");
    }
}
