// Labels as the core gives them (docs/labels.md): Settings → Labels' page and the intents it sends,
// the picker over a selection, New label… on it, and a pressed label's search. Nothing is decided
// or cached here: each is read from the core when it is drawn, and every intent returns at once.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Raised when Settings → Labels may have changed (<c>Surface.Labels</c>, and
    /// <c>Surface.Settings</c>), which is also where New label… on the picker hears what its
    /// change came to.</summary>
    internal event Action? LabelsChanged;

    /// <summary>Raised once a mailbox snapshot is applied: the labels a selection carries may have
    /// moved, and an open picker asks the core again.</summary>
    internal event Action? RowLabelsMayHaveMoved;

    /// <summary>Raised with the query a pressed label's search runs, once the core has started it,
    /// for the search field to show (docs/search.md rule 15).</summary>
    internal event Action<string>? LabelSearchShown;

    // A label was pressed and its search not shown in the field yet.
    private bool _labelSearchOwed;

    /// <summary>The page, or <c>null</c> before the app has connected.</summary>
    internal LabelsPage? LabelsPage() => _app?.LabelsPage();

    /// <summary>A change on the page. Returns at once.</summary>
    internal void ChangeLabels(LabelsIntent intent) => _app?.Dispatch(new Intent.Labels(intent));

    /// <summary>The page came on screen: every account is asked again and the selected one's
    /// labels read again, in the background.</summary>
    internal void LabelsPageOpened() => _app?.LabelsPageOpened();

    /// <summary>The page was left or Settings closed: nothing is asked until it opens again.</summary>
    internal void LabelsPageClosed() => _app?.LabelsPageClosed();

    /// <summary>Whether <paramref name="name"/> may be given to a new label of
    /// <paramref name="account"/>, or to its label <paramref name="renaming"/>. Read from memory.</summary>
    internal LabelNameCheck LabelNameCheck(string account, string name, string? renaming) =>
        _app?.LabelNameCheck(account, name, renaming) ?? new LabelNameCheck.Refused(new LabelNameProblem.Blank());

    /// <summary>The picker over <paramref name="rows"/>, asked off the UI thread: the core reads
    /// the store for it (docs/waiting.md rule 4). <c>null</c> where no picker is offered.</summary>
    internal Task<LabelPicker?> LabelPickerAsync(SelectedRow[] rows)
    {
        var app = _app;
        return app is null ? Task.FromResult<LabelPicker?>(null) : Task.Run(() => app.LabelPicker(rows));
    }

    /// <summary>What a name typed into New label… means on <paramref name="account"/>, or
    /// <c>null</c> while the account's labels are drawn again. Read from memory.</summary>
    internal NewLabel? CheckNewLabel(string account, string name) => _app?.CheckNewLabel(account, name);

    /// <summary>Whether <paramref name="account"/> offers labels: whether the reading pane's
    /// overflow carries Labels….</summary>
    internal bool LabelsOffered(string account) => _app?.LabelsOffered(account) ?? false;

    /// <summary>Puts the labels in <paramref name="add"/> on every message of
    /// <paramref name="rows"/> and takes those in <paramref name="remove"/> off.</summary>
    internal void SetLabels(SelectedRow[] rows, string[] add, string[] remove) =>
        _app?.Dispatch(new Intent.MessageLabels(new MessageLabelsIntent.Set(rows, add, remove)));

    /// <summary>Makes a label called <paramref name="name"/> and puts it on <paramref name="rows"/>.</summary>
    internal void NewLabelOn(SelectedRow[] rows, string name) =>
        _app?.Dispatch(new Intent.MessageLabels(new MessageLabelsIntent.NewOn(rows, name)));

    /// <summary>Searches for the mail carrying <paramref name="label"/> within its account; the
    /// field shows the query once the core has started it.</summary>
    internal void SearchLabel(string account, string label)
    {
        if (_app is null)
        {
            return;
        }
        _labelSearchOwed = true;
        _app.Dispatch(new Intent.MessageLabels(new MessageLabelsIntent.Search(account, label)));
    }

    /// <summary>A snapshot was applied: a pressed label's search is shown once the core runs it,
    /// and an open picker asks again.</summary>
    private void FollowRowLabels()
    {
        if (_labelSearchOwed && _app?.SearchInForce() is { } query)
        {
            _labelSearchOwed = false;
            LabelSearchShown?.Invoke(query);
        }
        RowLabelsMayHaveMoved?.Invoke();
    }

    /// <summary>The labels a row of <paramref name="account"/> carries, as the core gives them.</summary>
    private static RowLabels RowLabelsOf(string account, LabelLook[] shown, uint more) =>
        shown.Length == 0 && more == 0 ? RowLabels.None : new RowLabels(account, shown, more);

    /// <summary>Every Settings page that follows a settings signal: an account added, removed or
    /// no longer used for mail moves their pickers.</summary>
    private void RaiseSettingsPages()
    {
        RaiseRulesChanged();
        RaiseAutomaticRepliesChanged();
        RaiseLabelsChanged();
    }

    private void RaiseLabelsChanged() => LabelsChanged?.Invoke();
}
