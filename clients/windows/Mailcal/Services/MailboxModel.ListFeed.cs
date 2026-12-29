// Drawing the mail list and the folder pane from the core's list feed (docs/list-feed.md), when the
// core offers one. One that does not leaves _fed null, and every list is the snapshot's
// (MailboxModel.Projection.cs).
//
// While the feed draws, the snapshot still gives the title, the selection, the menus and the
// notices, but not its rows or its total.

using System.Threading.Tasks;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    private ListFeed? _listFeed;
    private FedList<MailRow>? _fed;

    // The zone, clock and day the fed rows' dates were written with: no change arrives for those.
    private (string Zone, bool Use24Hour, DateTime Day) _fedDates;

    /// <summary>
    /// Runs a change to the fed rows with the list's selection held over it, and puts the list at
    /// its top when the change says so. Set by the view that owns the selection.
    /// </summary>
    internal Func<Func<FedStep>, FedStep>? HoldingSelection { get; set; }

    private bool ListIsFed => _fed is { Draws: true };

    /// <summary>Starts following the feed, once per core.</summary>
    private void StartListFeed()
    {
        if (_listFeed is not null || _app?.ListFeed() is not { } feed)
        {
            return;
        }
        Log.Info("mail list: drawn from changes");
        _listFeed = feed;
        _fed = new FedList<MailRow>(
            Rows, row => DrawnRow(row, ActiveZone, Use24Hour), row => row.Id, SameRow, (row, next) => row.CopyFrom(next));
        _ = Task.Run(() => FollowListFeedAsync(feed));
    }

    /// <summary>Ends the feed, as the mailbox closes.</summary>
    internal void StopListFeed()
    {
        var feed = _listFeed;
        _listFeed = null;
        feed?.Stop();
    }

    private async Task FollowListFeedAsync(ListFeed feed)
    {
        try
        {
            await ListFeedLoop.RunAsync(feed, update => OnUiAsync(() => TakeListUpdate(feed, update))).ConfigureAwait(false);
        }
        catch (Exception ex)
        {
            Log.Error($"mail list: following changes failed: {ex.GetType().Name}");
        }
        // On the UI thread, where StopListFeed runs, so nothing stops a feed that is disposed.
        if (!_ui.TryEnqueue(() => LetGoOfListFeed(feed)))
        {
            feed.Dispose();
        }
    }

    // A feed that ended without being stopped leaves the list to the snapshot.
    private void LetGoOfListFeed(ListFeed feed)
    {
        var ended = ReferenceEquals(_listFeed, feed);
        feed.Dispose();
        if (ended)
        {
            _listFeed = null;
            _fed = null;
            Reload(Surface.MailboxList);
        }
    }

    private Task<ListFeedSeen> OnUiAsync(Func<ListFeedSeen> apply)
    {
        var done = new TaskCompletionSource<ListFeedSeen>(TaskCreationOptions.RunContinuationsAsynchronously);
        var queued = _ui.TryEnqueue(() =>
        {
            try
            {
                done.SetResult(apply());
            }
            catch (Exception ex)
            {
                done.SetException(ex);
            }
        });
        if (!queued)
        {
            // The window's thread has ended, and the app with it.
            done.SetCanceled();
        }
        return done.Task;
    }

    private ListFeedSeen TakeListUpdate(ListFeed feed, ListFeedUpdate update)
    {
        if (_fed is not { } fed || !ReferenceEquals(_listFeed, feed))
        {
            return new ListFeedSeen(null, null);
        }
        if (update.Pane is { } pane)
        {
            DrawPane(pane.Accounts, pane.AccountFolders, pane.UnifiedUnread, pane.UnifiedExpanded);
        }
        if (update.List is ListUpdate.Window)
        {
            _fedDates = FedDatesNow();
        }
        var step = update.List is not null && HoldingSelection is { } holding
            ? holding(() => fed.Take(update))
            : fed.Take(update);
        Log.Debug($"mail list: {step}, rows={Rows.Count}, more={fed.More}");
        if (step == FedStep.Left)
        {
            Reload(Surface.MailboxList);
            return fed.Seen;
        }
        RaiseHasMore();
        if (step != FedStep.Kept)
        {
            RefreshSelectionBar();
            // A message a notification named may be among the rows that just arrived.
            RetryNotificationOpen();
        }
        DrawListEnd();
        Raise(nameof(MailCountText));
        return fed.Seen;
    }

    private (string Zone, bool Use24Hour, DateTime Day) FedDatesNow() =>
        (ActiveZone, Use24Hour, TimeZones.WallClock(ActiveZone, DateTimeOffset.UtcNow).Date);

    /// <summary>Writes the fed rows' dates again when the day, the zone or the clock moved.</summary>
    private void RefreshFedDates()
    {
        var now = FedDatesNow();
        if (_fedDates != now)
        {
            _fedDates = now;
            _fed?.Redraw();
        }
    }
}
