// The confirmation beside ControlComponents.cs, part of the same set: a question asked before a
// change that deletes something or moves a charge, as a ContentDialog over the window that asked.
// WinUI allows one dialog per window, so a question in Settings is open beside one in the shell.

using System;
using Allodia.Mailcal.Dialogs;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Controls;

/// <summary>The question open in one window, if any, and where its dialogs open. A page draws
/// again while a question is open (the core changed something under it) and asks the same
/// question again in the new draw; <see cref="Redraw"/> tells which of them was not.</summary>
internal sealed class QuestionHost(Func<XamlRoot?> root)
{
    internal ConfirmDialog? Current { get; set; }

    /// <summary>A question asked while the last dialog was still closing, which opens once it has.</summary>
    internal ConfirmDialog? Waiting { get; set; }

    internal XamlRoot? Root => root();

    /// <summary>Runs <paramref name="draw"/>, which builds a page again; the open question is put
    /// away as dismissed unless the draw asked it again.</summary>
    internal void Redraw(Action draw)
    {
        var open = Current;
        Waiting = null;
        if (open is not null)
        {
            open.Asked = false;
        }
        draw();
        if (open is not null && Current == open && !open.Asked)
        {
            open.Dismiss();
        }
    }

    /// <summary>Puts the open question away: its page is gone, so it is answered as dismissed.</summary>
    internal void Dismiss()
    {
        Waiting = null;
        Current?.Dismiss();
    }
}

/// <summary>Asks before a change that deletes something or moves a charge: <c>answer</c> gets
/// true when the action was pressed, false for the dismiss button (Cancel unless given), Escape or
/// <see cref="Dismiss"/>. Nothing opens until <see cref="Show"/>.</summary>
internal sealed class ConfirmDialog
{
    private readonly QuestionHost _host;
    private readonly string _title;
    private readonly string _message;
    private readonly string _action;
    private readonly string _automationId;
    private readonly string? _dismiss;
    private Action<bool> _answer;
    private bool _enabled = true;
    private ContentDialog? _dialog;
    private bool _answered;
    private bool _closing;

    internal ConfirmDialog(
        QuestionHost host,
        string title,
        string message,
        string action,
        string automationId,
        Action<bool> answer,
        string? dismiss = null)
    {
        _host = host;
        _title = title;
        _message = message;
        _action = action;
        _automationId = automationId;
        _answer = answer;
        _dismiss = dismiss;
    }

    // Two draws of one question are the same question: the id and the subject in the title tell
    // it from the same question about another row.
    private string Key => _automationId + "\n" + _title;

    /// <summary>Whether the latest draw asked this question again (see <see cref="QuestionHost.Redraw"/>).</summary>
    internal bool Asked { get; set; }

    /// <summary>Whether the action can be pressed: held while another change runs, as the control
    /// it asks about is. The dismiss button always can.</summary>
    internal bool Enabled
    {
        set
        {
            _enabled = value;
            if (_host.Current is { } open && open.Key == Key)
            {
                open.Hold(value);
            }
        }
    }

    /// <summary>Asks the question. Asked again while it is open, as a page drawn again does, it
    /// takes over the open dialog's answer instead of opening a second.</summary>
    internal void Show()
    {
        if (_host.Current is { _closing: false } open)
        {
            if (open.Key == Key)
            {
                open.Take(this);
            }
            return;
        }
        if (_host.Root is not { } root)
        {
            return;
        }
        // A dialog answered a moment ago is still closing; a question pressed in that moment waits.
        if (DialogHelper.IsShowing(root))
        {
            _host.Waiting = this;
            _ = ShowWhenIdleAsync(root);
            return;
        }
        _answered = false;
        _closing = false;
        _dialog = DialogHelper.Confirm(root, _title, _message, _action, _dismiss, _automationId + "Dialog");
        // The message carries an id of its own, so a script can read what is asked.
        var text = new TextBlock { Text = _message, TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetAutomationId(text, _automationId + "Message");
        _dialog.Content = text;
        _dialog.IsPrimaryButtonEnabled = _enabled;
        // Answered as the dialog starts to close, not once its show has returned: the page can be
        // asked again in between, and an answer arriving after that would undo the new question.
        _dialog.Closing += (_, args) =>
        {
            _closing = true;
            Answer(args.Result == ContentDialogResult.Primary);
        };
        _host.Current = this;
        Asked = true;
        _ = AskAsync(_dialog);
    }

    /// <summary>Closes the open question as dismissed.</summary>
    internal void Dismiss()
    {
        if (_answered)
        {
            return;
        }
        _answered = true;
        if (_host.Current == this)
        {
            _host.Current = null;
        }
        _closing = true;
        _answer(false);
        _dialog?.Hide();
    }

    private void Answer(bool yes)
    {
        if (_answered)
        {
            return;
        }
        _answered = true;
        if (_host.Current == this)
        {
            _host.Current = null;
        }
        _answer(yes);
    }

    private async Task ShowWhenIdleAsync(XamlRoot root)
    {
        await DialogHelper.WhenIdleAsync(root);
        if (_host.Waiting == this)
        {
            _host.Waiting = null;
            Show();
        }
    }

    private async Task AskAsync(ContentDialog dialog)
    {
        var result = await DialogHelper.ShowAsync(dialog);
        // A dialog that was dropped or closed without Closing answers here.
        Answer(result == ContentDialogResult.Primary);
    }

    private void Hold(bool enabled)
    {
        _enabled = enabled;
        if (_dialog is not null)
        {
            _dialog.IsPrimaryButtonEnabled = enabled;
        }
    }

    private void Take(ConfirmDialog again)
    {
        _answer = again._answer;
        Asked = true;
        Hold(again._enabled);
    }
}
