// The mail list and folder pane as the core's list feed hands them over (docs/list-feed.md): a
// window, then changes applied in the order given.

using System.Collections.ObjectModel;
using System.Linq;
using System.Threading.Tasks;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public sealed class FedListTests
{
    private sealed class Drawn(string id, string text)
    {
        public string Id { get; } = id;

        public string Text { get; set; } = text;
    }

    private readonly ObservableCollection<Drawn> _shown = [];
    private readonly HashSet<string> _swiped = [];
    private readonly FedList<Drawn> _fed;

    private static readonly ListName Inbox = new("a", "inbox", false, ViewMode.Flat);
    private static readonly ListName Sent = Inbox with { Selected = "sent" };

    public FedListTests() => _fed = new FedList<Drawn>(
        _shown,
        row => row is SnapshotRow.Flat { Row: var flat } ? new Drawn(flat.Key, flat.Subject) : throw new InvalidOperationException(),
        row => row.Id,
        (a, b) => a.Text == b.Text,
        (row, next) => row.Text = next.Text,
        _swiped.Contains) { Screen = Inbox };

    private static SnapshotRow Row(string key, string? subject = null) => new SnapshotRow.Flat(new FlatRow(
        Account: "a", Key: key, Subject: subject ?? key, From: "", Avatar: AvatarFixture.Core(), Date: "",
        Unread: false, Flagged: false, HasAttachment: false, Importance: MessageImportance.Normal, Preview: ""));

    private static ListFeedUpdate Window(ulong revision, bool more, params string[] keys) =>
        new(new ListUpdate.Window(revision, [.. keys.Select(key => Row(key))]), Inbox, more, null, null);

    private static ListFeedUpdate Changes(ulong from, ulong to, bool more, params ListOp[] ops) =>
        new(new ListUpdate.Changes(from, to, ops), Inbox, more, null, null);

    private static ListFeedUpdate Elsewhere(ulong revision) =>
        new(new ListUpdate.Elsewhere(revision), Inbox, false, null, null);

    private string Shown => string.Join(' ', _shown.Select(row => row.Text));

    [Fact]
    public void AWindowTakesThePlaceOfEveryRow()
    {
        _shown.Add(new Drawn("snapshot", "snapshot"));
        _fed.Take(Window(1, true, "a", "b"));
        _fed.Take(Window(2, false, "c"));

        Assert.Equal("c", Shown);
        Assert.Equal(new ListFeedSeen(2, null), _fed.Seen);
        Assert.False(_fed.More);
    }

    [Fact]
    public void ChangesAreAppliedOneAfterAnother()
    {
        _fed.Take(Window(1, false, "a", "b", "c", "d"));

        // Each position counts in the list as the one before left it: read against the first list
        // these take away the wrong rows and put the new ones in other places.
        var step = _fed.Take(Changes(
            1, 2, false,
            new ListOp.Remove(3),
            new ListOp.Remove(0),
            new ListOp.Insert(0, Row("x")),
            new ListOp.Insert(1, Row("y")),
            new ListOp.Replace(2, Row("b", "B"))));

        Assert.Equal(FedStep.Drawn, step);
        Assert.Equal("x y B c", Shown);
        Assert.Equal(new ListFeedSeen(2, null), _fed.Seen);
    }

    [Fact]
    public void AReplacedRowKeepsItsPlaceAndItsIdentity()
    {
        _fed.Take(Window(1, false, "a", "b"));
        var row = _shown[1];
        var raised = 0;
        _shown.CollectionChanged += (_, _) => raised++;

        _fed.Take(Changes(1, 2, false, new ListOp.Replace(1, Row("b", "read"))));

        Assert.Same(row, _shown[1]);
        Assert.Equal("read", row.Text);
        Assert.Equal(0, raised);
    }

    [Fact]
    public void ARowThatMovesIsStillTheSameRow()
    {
        _fed.Take(Window(1, false, "a", "b", "c"));
        var row = _shown[2];

        _fed.Take(Changes(1, 2, false, new ListOp.Remove(2), new ListOp.Insert(0, Row("c", "newer"))));

        Assert.Same(row, _shown[0]);
        Assert.Equal("newer a b", Shown);
    }

    [Fact]
    public void ChangesToAnotherRevisionAreNotAppliedAndEverythingIsAskedFor()
    {
        _fed.Take(Window(1, false, "a", "b"));

        var step = _fed.Take(Changes(7, 8, true, new ListOp.Remove(0)));

        Assert.Equal(FedStep.Kept, step);
        Assert.Equal("a b", Shown);
        Assert.Equal(new ListFeedSeen(null, null), _fed.Seen);
        Assert.False(_fed.More);

        _fed.Take(Window(8, false, "b"));
        Assert.Equal("b", Shown);
    }

    [Fact]
    public void ChangesWithNoOpsStillMoveTheRevision()
    {
        _fed.Take(Window(1, true, "a"));
        _fed.Take(Changes(1, 2, false));

        Assert.Equal("a", Shown);
        Assert.Equal(new ListFeedSeen(2, null), _fed.Seen);
        Assert.False(_fed.More);
    }

    [Fact]
    public void AnUpdateWithoutAListKeepsTheRowsAndTakesTheRest()
    {
        _fed.Take(Window(1, true, "a"));
        _fed.Take(new ListFeedUpdate(null, Inbox, false, null, new ListFeedPane(5, [], [], true, 0)));

        Assert.Equal("a", Shown);
        Assert.Equal(new ListFeedSeen(1, 5), _fed.Seen);
        Assert.False(_fed.More);
        Assert.True(_fed.HoldsPane);
    }

    [Fact]
    public void ElsewhereLetsGoOfTheRowsUntilTheNextWindow()
    {
        _fed.Take(Window(1, true, "a"));

        Assert.Equal(FedStep.Left, _fed.Take(Elsewhere(2)));
        Assert.False(_fed.Draws);
        Assert.Equal(new ListFeedSeen(2, null), _fed.Seen);
        Assert.False(_fed.AskForMore());

        // The snapshot's own rows stand in the collection meanwhile.
        _shown.Clear();
        _shown.Add(new Drawn("found", "found"));
        Assert.Equal(FedStep.Kept, _fed.Take(Elsewhere(3)));
        Assert.Equal("found", Shown);

        _fed.Take(Window(4, false, "a", "b"));
        Assert.True(_fed.Draws);
        Assert.Equal("a b", Shown);
    }

    [Fact]
    public void MoreIsAskedForOnceUntilAListAnswers()
    {
        _fed.Take(Window(1, true, "a"));

        Assert.True(_fed.AskForMore());
        Assert.False(_fed.AskForMore());
        // An update about the pane alone answers nothing.
        _fed.Take(new ListFeedUpdate(null, Inbox, true, null, null));
        Assert.False(_fed.AskForMore());

        _fed.Take(Changes(1, 2, true));
        Assert.True(_fed.AskForMore());
        _fed.Opened(_ => Inbox);
        Assert.True(_fed.AskForMore());

        _fed.Take(Changes(2, 3, false, new ListOp.Insert(1, Row("b"))));
        Assert.False(_fed.AskForMore());
    }

    [Fact]
    public void OnlyTheFirstWindowAfterAnOwnIntentStartsAtTheTop()
    {
        Assert.Equal(FedStep.Drawn, _fed.Take(Window(1, false, "a")));

        _fed.Opened(_ => Inbox);
        Assert.Equal(FedStep.Drawn, _fed.Take(Changes(1, 2, false)));
        Assert.Equal(FedStep.Opened, _fed.Take(Window(3, false, "b")));
        Assert.Equal(FedStep.Drawn, _fed.Take(Window(4, false, "c")));

        // The answer to opening a list that is not fed is Elsewhere, which uses the intent up.
        _fed.Opened(_ => Inbox);
        _fed.Take(Elsewhere(5));
        Assert.Equal(FedStep.Drawn, _fed.Take(Window(6, false, "d")));
    }

    [Fact]
    public void AWindowOfAnotherListIsTakenInAndNotShown()
    {
        _fed.Take(Window(1, true, "a", "b"));

        Assert.Equal(FedStep.Kept, _fed.Take(Window(2, true, "s") with { Name = Sent }));
        Assert.Equal("a b", Shown);
        Assert.False(_fed.Draws);
        Assert.False(_fed.AskForMore());
        Assert.Equal(new ListFeedSeen(2, null), _fed.Seen);

        // Its changes too, so that it is right by the time the snapshot names it.
        _fed.Take(Changes(2, 3, true, new ListOp.Insert(0, Row("t"))) with { Name = Sent });
        Assert.Equal("a b", Shown);
        Assert.Equal(new ListFeedSeen(3, null), _fed.Seen);

        _fed.Screen = Sent;
        Assert.Equal(FedStep.Drawn, _fed.Follow());
        Assert.Equal("t s", Shown);
        Assert.Equal(FedStep.Kept, _fed.Follow());
    }

    [Fact]
    public void OnlyTheListThatWasOpenedStartsAtItsTop()
    {
        _fed.Take(Window(1, true, "a"));
        _fed.Opened(list => list with { Selected = "sent" });

        // The list left behind, once more: what was opened is still to come.
        Assert.Equal(FedStep.Drawn, _fed.Take(Window(2, true, "a", "b")));
        // Ahead of the snapshot, and written again before that arrives.
        Assert.Equal(FedStep.Kept, _fed.Take(Window(3, true, "s") with { Name = Sent }));
        Assert.Equal(FedStep.Kept, _fed.Take(Window(4, true, "s") with { Name = Sent }));
        _fed.Screen = Sent;
        Assert.Equal(FedStep.Opened, _fed.Follow());
        Assert.Equal(FedStep.Drawn, _fed.Take(Window(5, true, "s", "t") with { Name = Sent }));

        // Behind the snapshot.
        _fed.Opened(_ => Inbox);
        _fed.Screen = Inbox;
        Assert.Equal(FedStep.Kept, _fed.Follow());
        Assert.Equal(FedStep.Opened, _fed.Take(Window(6, true, "a")));
    }

    [Fact]
    public void AListThatLeavesTheFeedAheadOfTheSnapshotKeepsWhatIsOnScreen()
    {
        _fed.Take(Window(1, true, "a"));

        Assert.Equal(FedStep.Kept, _fed.Take(Elsewhere(2) with { Name = Sent }));
        Assert.Equal("a", Shown);
        Assert.Equal(new ListFeedSeen(2, null), _fed.Seen);
    }

    [Fact]
    public void WhyAListIsEmptyComesWithTheListItIsAbout()
    {
        _fed.Take(Window(1, false, "a"));
        Assert.Null(_fed.Empty);

        _fed.Take(Changes(1, 2, false, new ListOp.Remove(0)) with { EmptyReason = new EmptyReason.NoMail() });
        Assert.Equal(new EmptyReason.NoMail(), _fed.Empty);

        _fed.Take(Changes(2, 3, false) with { EmptyReason = new EmptyReason.OutsideSyncDepth(3) });
        Assert.Equal(new EmptyReason.OutsideSyncDepth(3), _fed.Empty);

        _fed.Take(Changes(3, 4, false, new ListOp.Insert(0, Row("b"))));
        Assert.Null(_fed.Empty);
    }

    [Fact]
    public void ASwipedRowIsHiddenWhileThePositionsStillCountIt()
    {
        _fed.Take(Window(1, false, "a", "b", "c"));
        var c = _shown[2];
        _swiped.Add("b");
        _fed.Draw();
        Assert.Equal("a c", Shown);
        Assert.Equal(3, _fed.Count);

        _fed.Take(Changes(1, 2, false, new ListOp.Insert(0, Row("n")), new ListOp.Replace(3, Row("c", "C"))));
        Assert.Equal("n a C", Shown);
        Assert.Same(c, _shown[2]);

        // Undone, it stands where it stood.
        _swiped.Clear();
        _fed.Draw();
        Assert.Equal("n a b C", Shown);
    }

    [Fact]
    public void ARowTheSnapshotDrewStaysTheSameRowOnceItIsFed()
    {
        var snapshot = new Drawn("a", "old");
        _shown.Add(snapshot);

        _fed.Take(Window(1, false, "a"));
        _fed.Take(Changes(1, 2, false, new ListOp.Replace(0, Row("a", "read"))));

        Assert.Same(snapshot, _shown[0]);
        Assert.Equal("read", Shown);
    }

    [Fact]
    public void AResyncKeepsEveryRowStillListed()
    {
        _fed.Take(Window(1, false, "a", "b", "c"));
        var (b, c) = (_shown[1], _shown[2]);
        var removed = new List<string>();
        _shown.CollectionChanged += (_, e) =>
            removed.AddRange(e.OldItems?.Cast<Drawn>().Select(row => row.Id) ?? []);

        _fed.Take(Window(9, false, "new", "b", "c"));

        Assert.Equal("new b c", Shown);
        Assert.Same(b, _shown[1]);
        Assert.Same(c, _shown[2]);
        // The list control drops the selection and the scroll anchor of a row it sees leave.
        Assert.Equal(["a"], removed);
    }

    [Fact]
    public async Task TheLoopPassesWhatIsHeldAndEndsWhenStopped()
    {
        var feed = new ScriptedFeed(Window(1, true, "a"), Changes(7, 8, true), Window(8, false, "b"));

        var loop = ListFeedLoop.RunAsync(feed, update =>
        {
            _fed.Take(update);
            return Task.FromResult(_fed.Seen);
        });
        Assert.False(loop.IsCompleted);
        feed.Stop();
        await loop.WaitAsync(TimeSpan.FromSeconds(5), TestContext.Current.CancellationToken);

        Assert.Equal([null, 1, null, 8], feed.Asked.Select(seen => seen.List));
        Assert.Equal("b", Shown);
    }

    /// <summary>Gives its updates one a call, then waits until it is stopped, as the core's does.</summary>
    private sealed class ScriptedFeed(params ListFeedUpdate[] updates) : IListFeed
    {
        private readonly TaskCompletionSource<ListFeedUpdate?> _stopped = new();

        public List<ListFeedSeen> Asked { get; } = [];

        public Task<ListFeedUpdate?> Next(ListFeedSeen seen)
        {
            Asked.Add(seen);
            return Asked.Count <= updates.Length
                ? Task.FromResult<ListFeedUpdate?>(updates[Asked.Count - 1])
                : _stopped.Task;
        }

        public void Stop() => _stopped.TrySetResult(null);
    }
}
