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
/// The rows held from the feed and the bound collection they are drawn in. While
/// <see cref="Draws"/>, the two hold the same rows in the same places, so nothing else may add,
/// hide or move one.
/// </summary>
internal sealed class FedList<T>(
    ObservableCollection<T> shown,
    Func<SnapshotRow, T> build,
    Func<T, string> key,
    Func<T, T, bool> same,
    Action<T, T> update)
{
    // The core's own rows, to draw again when only what they are drawn with changed.
    private readonly List<SnapshotRow> _held = [];
    private ulong? _list;
    private ulong? _pane;
    private bool _asked;
    private bool _opening;

    /// <summary>What the next call to the feed says is held.</summary>
    public ListFeedSeen Seen => new(_list, _pane);

    /// <summary>Whether the list on screen is drawn from the feed.</summary>
    public bool Draws { get; private set; }

    /// <summary>Whether rows follow the last one.</summary>
    public bool More { get; private set; }

    /// <summary>Whether the folder pane has come from the feed.</summary>
    public bool HoldsPane => _pane is not null;

    /// <summary>Takes one update in. The pane's content is the caller's to draw.</summary>
    public FedStep Take(ListFeedUpdate next)
    {
        More = next.More;
        _pane = next.Pane?.Revision ?? _pane;
        if (next.List is null)
        {
            return FedStep.Kept;
        }
        _asked = false;
        switch (next.List)
        {
            case ListUpdate.Window window:
                _held.Clear();
                _held.AddRange(window.Rows);
                Redraw();
                Draws = true;
                _list = window.Revision;
                var opened = _opening;
                _opening = false;
                return opened ? FedStep.Opened : FedStep.Drawn;
            case ListUpdate.Changes changes when Draws && changes.Base == _list:
                Apply(changes.Ops);
                _list = changes.Revision;
                return FedStep.Drawn;
            case ListUpdate.Elsewhere elsewhere:
                var left = Draws;
                Draws = false;
                _held.Clear();
                _opening = false;
                _list = elsewhere.Revision;
                return left ? FedStep.Left : FedStep.Kept;
            default:
                // Changes to rows that are not these: ask for all of them.
                _list = null;
                return FedStep.Kept;
        }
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

    /// <summary>The person opened a list or regrouped this one: the window that answers starts at
    /// its top, and a request for more of the old one is no longer waited for.</summary>
    public void Opened()
    {
        _asked = false;
        _opening = true;
    }

    /// <summary>Builds every row again from what is held, in place.</summary>
    public void Redraw() => InPlace.Reconcile(shown, [.. _held.Select(build)], key, same, update);

    // Strictly in the order given: each position counts in the list as the one before left it.
    private void Apply(ListOp[] ops)
    {
        // A row that moves is taken away and put back. It stays the same object, which is what the
        // list's selection and an open conversation hang on.
        var away = new Dictionary<string, T>();
        foreach (var op in ops)
        {
            switch (op)
            {
                case ListOp.Remove(var at):
                    away[key(shown[(int)at])] = shown[(int)at];
                    _held.RemoveAt((int)at);
                    shown.RemoveAt((int)at);
                    break;
                case ListOp.Insert(var at, var row):
                    var added = build(row);
                    if (away.Remove(key(added), out var moved))
                    {
                        update(moved, added);
                        added = moved;
                    }
                    _held.Insert((int)at, row);
                    shown.Insert((int)at, added);
                    break;
                case ListOp.Replace(var at, var row):
                    var wanted = build(row);
                    _held[(int)at] = row;
                    if (key(shown[(int)at]) == key(wanted))
                    {
                        update(shown[(int)at], wanted);
                    }
                    else
                    {
                        shown[(int)at] = wanted;
                    }
                    break;
                default:
                    throw new InvalidOperationException("unknown list change");
            }
        }
    }
}
