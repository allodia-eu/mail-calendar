// The automatic reply's message, written in the app's composer hosted as Settings → Signatures hosts
// it (docs/automatic-replies.md rule 8): the shared bundle through the same EditorWebViewHost, under
// the same gates (docs/composer-security.md), its labels and page named, and the page's own
// placeholder. Unlike the signature editor it takes no picture: the bundle is told so and drops a
// pasted one, and no picker is offered.
//
// It loads the core's message once the bundle is ready and again whenever the message's seed moves;
// never as the person types. The bundle has no channel back to this host, so its change count is
// read while the editor is up, and once it moves the HTML is sent as SetMessage with the seed it
// loaded. What must not run before what was typed reaches the form (Save, choosing another account,
// leaving the page, closing the window) waits for one more read and every read before it.

using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

/// <summary>The message's editor on Settings → Automatic replies, from the bundle's load to its
/// last read.</summary>
internal sealed class AutomaticReplyEditor
{
    /// <summary>How often the change count is read while the editor is up.</summary>
    private static readonly TimeSpan Sample = TimeSpan.FromMilliseconds(300);

    private readonly EditorWebViewHost _host;
    private readonly AutomaticReplyEditorSync _sync = new();
    private readonly Action<AutomaticReplyChange> _send;
    private readonly DispatcherQueueTimer _sampler;
    private readonly WebView2 _view;

    // The message as last read.
    private AutomaticReplyMessage _latest;

    // The bundle has loaded and been given its labels.
    private bool _ready;

    private Task? _closing;

    // The WebView2 has been released: nothing may be asked of it.
    private bool _closed;

    // The message is in the editor, so what is typed lands on it.
    private bool _loaded;

    // The message's hold as last drawn.
    private ControlState _held = new(false, false);

    /// <summary>The editor in its frame, as the page places it.</summary>
    internal Border View { get; }

    internal AutomaticReplyEditor(
        MailboxModel model, AutomaticReplyMessage message, DispatcherQueue queue, Brush stroke,
        Action<AutomaticReplyChange> send)
    {
        _latest = message;
        _send = send;
        // Transparent until the editor paints, so the page shows rather than WebView2's own white.
        // Unusable until the message is in (what was typed before the load would be replaced by it)
        // and while the message is held (Hold).
        var view = new WebView2 { DefaultBackgroundColor = Microsoft.UI.Colors.Transparent };
        _view = view;
        AutomationProperties.SetName(view, L10n.AutomaticRepliesMessage());
        AutomationProperties.SetAutomationId(view, "AutomaticRepliesEditor");
        // An explicit height: the detail is a ScrollViewer, which offers infinite height during
        // measure, and a WebView2 given that lays out at zero.
        View = new Border { BorderBrush = stroke, BorderThickness = new Thickness(1), Height = 230, Child = view };
        // The message is written on the page a reading view would draw it on
        // (docs/reading-dark-mode.md, "Writing in a dark app").
        _host = new EditorWebViewHost(view) { Model = model, PageReady = ReadyAsync };
        _sampler = queue.CreateTimer();
        _sampler.Interval = SampleInterval();
        _sampler.IsRepeating = true;
        _sampler.Tick += (_, _) =>
        {
            if (!_sync.Reading)
            {
                _ = ReadAsync(null);
            }
        };
        _ = LoadBundleAsync();
    }

    /// <summary>Follows a read of the message: a load where its seed moved.</summary>
    internal void Follow(AutomaticReplyMessage message)
    {
        _latest = message;
        if (_ready && _closing is null && _sync.Reloads(message.Seed))
        {
            _ = LoadAsync();
        }
    }

    /// <summary>How often the change count is read. A debug build reads it as
    /// <c>MAILCAL_REPLY_EDITOR_SAMPLE_MS</c> says, where that is set: a case that proves what is
    /// typed is sent on leaving the page slows the reads, so only that send can carry it.</summary>
    private static TimeSpan SampleInterval()
    {
#if DEBUG
        if (int.TryParse(Environment.GetEnvironmentVariable("MAILCAL_REPLY_EDITOR_SAMPLE_MS"), out var ms) && ms > 0)
        {
            return TimeSpan.FromMilliseconds(ms);
        }
#endif
        return Sample;
    }

    /// <summary>Sends what was written since the last read of the editor, then runs
    /// <paramref name="then"/> once this read and every one before it have ended.</summary>
    internal void FlushThen(Action then) => _ = ReadAsync(then);

    /// <summary>Sends what was written; done once it and every read before it have ended.</summary>
    internal Task FlushAsync()
    {
        var done = new TaskCompletionSource();
        _ = ReadAsync(() => done.TrySetResult());
        return done.Task;
    }

    /// <summary>Sends what was written, then releases the WebView2: the page was left or Settings
    /// closed. A WebView2 dropped from the tree is not released by dropping it.</summary>
    internal Task CloseAsync()
    {
        if (_closing is { } closing)
        {
            return closing;
        }
        _sampler.Stop();
        var done = new TaskCompletionSource();
        _ = ReadAsync(() =>
        {
            _closed = true;
            _host.Close();
            done.TrySetResult();
        });
        _closing = done.Task;
        return _closing;
    }

    private async Task LoadBundleAsync()
    {
        try
        {
            await _host.LoadAsync();
        }
        catch (Exception ex)
        {
            Log.Warn($"automatic replies: couldn't load the WebView2 editor ({ex.GetType().Name})");
        }
    }

    /// <summary>The labels, the no-pictures rule and the message, then the reads begin. The caret
    /// stays where the person has it: the editor is one field of the page.</summary>
    private async Task ReadyAsync()
    {
        // The toolbar's strings first: setSignatureBody carries this surface's own placeholder and
        // must win over the composer wording setComposerLabels sends.
        await _host.RunAsync(ComposerLabels.Script());
        // Only the page's colours and the toolbar's sun or moon: a link dialog cannot open over this
        // page, so the editor keeps its own link panel.
        await _host.RunAsync(MailcalBindingsMethods.ComposerPageRequestsScript());
        await _host.RunAsync("window.setComposerPicturesAllowed(false)");
        if (_closing is not null)
        {
            return;
        }
        _ready = true;
        _loaded = await LoadAsync();
        if (_closing is not null)
        {
            return;
        }
        Hold(_held, null);
        _sampler.Start();
    }

    /// <summary>Holds the editor as <paramref name="state"/> says: it takes no typing while the
    /// message is held, and looks held once <paramref name="quiet"/> says the work has run long
    /// enough to show it. Nothing is typed into it before the message is in.</summary>
    internal void Hold(ControlState state, QuietHold? quiet)
    {
        _held = state;
        // Said to assistive technology until the message is in, which is also what a test waits for.
        AutomationProperties.SetHelpText(_view, _loaded ? string.Empty : L10n.AutomaticRepliesLoading());
        ControlComponents.HoldEditor(View, _view, state with { Enabled = state.Enabled && _loaded }, quiet, "AutomaticRepliesEditor");
    }

    /// <summary>Loads the message as last read, and notes the change count it leaves as the
    /// baseline.</summary>
    private async Task<bool> LoadAsync()
    {
        var load = _sync.Load(_latest.Seed);
        try
        {
            await _host.RunAsync(AutomaticRepliesPageRules.LoadScript(_latest.Body, L10n.AutomaticRepliesMessagePlaceholder()));
            _sync.Seeded(load, await _host.ReadNumberAsync("window.composerRevision()"));
            return true;
        }
        catch (Exception ex)
        {
            Log.Warn($"automatic replies: couldn't load the message into the editor ({ex.GetType().Name})");
            return false;
        }
    }

    /// <summary>Reads the change count and, where it moved, the HTML, and sends it with the seed it
    /// was written over; then runs what waits once no read is left. Held, nothing is counted: what
    /// is typed meanwhile stays an edit, sent once the message is free again.</summary>
    private async Task ReadAsync(Action? then)
    {
        var read = _sync.Begin(then);
        try
        {
            if (_ready && !_closed && _latest.Control.Enabled
                && _sync.Counted(read, await _host.ReadNumberAsync("window.composerRevision()")))
            {
                var html = AutomaticRepliesPageRules.WrittenHtml(await _host.ReadStringAsync("window.signatureBody()"));
                if (html is not null && _sync.Written(read) is { } seed)
                {
                    _send(new AutomaticReplyChange.SetMessage(html, seed));
                }
            }
        }
        catch (Exception ex)
        {
            Log.Warn($"automatic replies: couldn't read the editor ({ex.GetType().Name})");
        }
        foreach (var next in _sync.End())
        {
            next();
        }
    }
}
