// An event's notes in the editor window (docs/event-editor.md §2), written in the shared editor
// bundle hosted as Settings → Automatic replies hosts it: the same EditorWebViewHost and its gates
// (docs/composer-security.md). It runs in its plain-text mode, because an event's description is
// stored as text: no toolbar, no formatting chord, a paste of text only, no picture.
//
// The bundle has no channel back to this host, so the text is read when the window needs it: at
// Save, and at Discard to know whether anything would be lost.
using System;
using System.Threading.Tasks;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Dialogs;

/// <summary>The notes' editor in the window, from the bundle's load to its release.</summary>
internal sealed class EventNotesEditor
{
    private readonly EditorWebViewHost _host;

    // The notes the editor was given, which are the answer while it has not loaded.
    private readonly string _seed;

    // The bundle has loaded and holds the notes.
    private bool _ready;

    internal EventNotesEditor(MailboxModel model, string notes, Brush stroke)
    {
        _seed = notes;
        var view = new WebView2 { DefaultBackgroundColor = Microsoft.UI.Colors.Transparent };
        AutomationProperties.SetName(view, L10n.EventNotes());
        AutomationProperties.SetAutomationId(view, "EventNotesEditor");
        View = new Border { BorderBrush = stroke, BorderThickness = new Thickness(1), MinHeight = 200, Child = view };
        _host = new EditorWebViewHost(view) { Model = model, PageReady = ReadyAsync };
        _ = LoadAsync();
    }

    /// <summary>The editor in its frame, as the window places it.</summary>
    internal Border View { get; }

    /// <summary>The notes as written: the editor's text once it has loaded, the notes it was given
    /// before that.</summary>
    internal async Task<string> ReadAsync()
    {
        if (!_ready || _host.IsClosing)
        {
            return _seed;
        }
        try
        {
            return EventNotesRules.Written(await _host.ReadStringAsync("window.composerPlainText()"), _seed);
        }
        catch (Exception ex)
        {
            Log.Warn($"event notes: couldn't read the editor ({ex.GetType().Name})");
            return _seed;
        }
    }

    /// <summary>Releases the WebView2: the window closed. A WebView2 dropped from the tree is not
    /// released by dropping it.</summary>
    internal void Close() => _host.Close();

    private async Task LoadAsync()
    {
        try
        {
            await _host.LoadAsync();
        }
        catch (Exception ex)
        {
            Log.Warn($"event notes: couldn't load the WebView2 editor ({ex.GetType().Name})");
        }
    }

    // The toolbar's strings first: setSignatureBody carries the notes' own placeholder and must win
    // over the composer wording setComposerLabels sends.
    private async Task ReadyAsync()
    {
        await _host.RunAsync(ComposerLabels.Script());
        await _host.RunAsync(MailcalBindingsMethods.ComposerPageRequestsScript());
        await _host.RunAsync("window.setComposerPicturesAllowed(false)");
        await _host.RunAsync(EventNotesRules.LoadScript(_seed, L10n.EventNotesPlaceholder()));
        _ready = true;
    }
}
