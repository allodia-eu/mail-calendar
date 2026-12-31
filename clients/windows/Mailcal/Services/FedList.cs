// The mail list as the core's list feed hands it over (docs/list-feed.md): the rows once, then only
// what to do to them. WinUI-free, so that Mailcal.Tests can hold it to the order the changes are
// given in; MailboxModel.ListFeed.cs is what draws from it.

using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>What an update did to the list on screen.</summary>
internal enum FedStep
{
    /// <summary>Its rows are untouched.</summary>
    Kept,

    /// <summary>Its rows were brought up to date. Selection and scroll position stay.</summary>
    Drawn,

    /// <summary>It is another list, which the person opened: it starts at its top.</summary>
    Opened,

    /// <summary>It is no longer fed: the snapshot's rows are to be drawn.</summary>
    Left,
}

/// <summary>
/// The rows held from the feed, under the name of the list they are, and the bound collection they
/// are drawn in while that list is the one on screen. The feed can be ahead of the snapshot, which
/// says what is on screen, and behind it (docs/list-feed.md, rule 11).
/// </summary>
/// <param name="shown">The bound collection.</param>
/// <param name="build">Makes the row that is drawn.</param>
/// <param name="key">A drawn row's identity.</param>
/// <param name="same">Whether two drawn rows look the same.</param>
/// <param name="update">Brings the first row up to date with the second.</param>
/// <param name="hidden">Whether a swipe that can still be undone keeps the row off the screen.</param>
internal sealed class FedList<T>(
    ObservableCollection<T> shown,
    Func<SnapshotRow, T> build,
    Func<T, string> key,
    Func<T, T, bool> same,
    Action<T, T> update,
    Func<string, bool> hidden)
{
    // The core's own rows beside what is drawn of them, to build again when only what they are
    // drawn with changed.
    private readonly List<(SnapshotRow Row, T Item)> _held = [];
    private ListName? _name;
    private ListName? _opening;
    private ulong? _list;
    private ulong? _pane;
    private bool _asked;
    private bool _drawn;
    private bool _fromTop;

    /// <summary>What the next call to the feed says is held.</summary>
    public ListFeedSeen Seen => new(_list, _pane);

    /// <summary>The list on screen, as the snapshot names it.</summary>
    public ListName? Screen { get; set; }

    /// <summary>Whether a list is held, on screen or not.</summary>
    public bool Holds { get; private set; }

    /// <summary>Whether the list on screen is drawn from the feed.</summary>
    public bool Draws => Holds && _name == Screen;

    /// <summary>Whether rows follow the last one.</summary>
    public bool More { get; private set; }

    /// <summary>Why the list held has no rows.</summary>
    public EmptyReason? Empty { get; private set; }

    /// <summary>How many rows are held, those a swipe hides among them.</summary>
    public int Count => _held.Count;

    /// <summary>Whether the folder pane has come from the feed.</summary>
    public bool HoldsPane => _pane is not null;

    /// <summary>Takes one update in, and draws it when it is about the list on screen. The pane's
    /// content is the caller's to draw.</summary>
    public FedStep Take(ListFeedUpdate next)
    {
        _pane = next.Pane?.Revision ?? _pane;
        switch (next.List)
        {
            case null:
                break;
            case ListUpdate.Window window:
                _held.Clear();
                _held.AddRange(window.Rows.Select(row => (row, build(row))));
                _fromTop = next.Name == _opening || (_fromTop && next.Name == _name);
                Holds = true;
                _list = window.Revision;
                break;
            case ListUpdate.Changes changes when Holds && changes.Base == _list:
                Apply(changes.Ops);
                _list = changes.Revision;
                break;
            case ListUpdate.Elsewhere elsewhere:
                _held.Clear();
                Holds = _fromTop = false;
                _list = elsewhere.Revision;
                break;
            default:
                // Changes to rows that are not these: ask for all of them.
                _list = null;
                return FedStep.Kept;
        }
        _name = next.Name;
        More = next.More;
        Empty = next.EmptyReason;
        if (next.List is null)
        {
            return FedStep.Kept;
        }
        _asked = false;
        if (next.List is not ListUpdate.Changes && next.Name == _opening)
        {
            _opening = null;
        }
        if (Draws)
        {
            return Draw();
        }
        // One that left the feed while another list is on screen waits for its own snapshot.
        var left = _drawn && !Holds && _name == Screen;
        _drawn = false;
        return left ? FedStep.Left : FedStep.Kept;
    }

    /// <summary>Draws the rows held if they are not drawn yet, for a snapshot that has just named
    /// the list on screen.</summary>
    public FedStep Follow()
    {
        _drawn &= Draws;
        return Draws && !_drawn ? Draw() : FedStep.Kept;
    }

    /// <summary>Whether to ask the core for the next page now: rows follow, and no request is
    /// out. A yes counts as the request.</summary>
    public bool AskForMore()
    {
        if (!Draws || !More || _asked)
        {
            return false;
        }
        _asked = true;
        return true;
    }

    /// <summary>The person opened a list or regrouped this one: the window of that name starts at
    /// its top, and a request for more of the old one is no longer waited for.</summary>
    /// <param name="named">Makes its name of the list that was on its way or on screen.</param>
    public void Opened(Func<ListName, ListName> named)
    {
        _asked = false;
        _opening = (_opening ?? Screen) is { } from ? named(from) : null;
    }

    /// <summary>Builds every row again from what is held, and draws them.</summary>
    public FedStep Rebuild()
    {
        for (var at = 0; at < _held.Count; at++)
        {
            _held[at] = (_held[at].Row, build(_held[at].Row));
        }
        return Draws ? Draw() : FedStep.Kept;
    }

    /// <summary>Draws what is held of the list on screen, in place: a row already there stays the
    /// same object, which is what the selection and an open conversation hang on.</summary>
    public FedStep Draw()
    {
        var places = Enumerable.Range(0, _held.Count).Where(at => !hidden(key(_held[at].Item))).ToList();
        InPlace.Reconcile(shown, places.ConvertAll(at => _held[at].Item), key, same, update);
        for (var i = 0; i < places.Count; i++)
        {
            _held[places[i]] = (_held[places[i]].Row, shown[i]);
        }
        _drawn = true;
        var step = _fromTop ? FedStep.Opened : FedStep.Drawn;
        _fromTop = false;
        return step;
    }

    // Strictly in the order given: each position counts in the list as the one before left it.
    private void Apply(ListOp[] ops)
    {
        foreach (var op in ops)
        {
            switch (op)
            {
                case ListOp.Remove(var at):
                    _held.RemoveAt((int)at);
                    break;
                case ListOp.Insert(var at, var row):
                    _held.Insert((int)at, (row, build(row)));
                    break;
                case ListOp.Replace(var at, var row):
                    _held[(int)at] = (row, build(row));
                    break;
                default:
                    throw new InvalidOperationException("unknown list change");
            }
        }
    }
}
