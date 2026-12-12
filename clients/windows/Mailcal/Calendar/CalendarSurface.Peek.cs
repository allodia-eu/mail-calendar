// A peek opened without a tap: the showcase's meeting screen asks for one on an event, and the grid
// hands back the event's block, as drawn, once a week on the glass draws it at rest.
using System;
using System.Linq;
using Windows.Foundation;

namespace Allodia.Mailcal.Calendar;

internal sealed partial class CalendarSurface
{
    private (string Account, string Event)? _peekWhenDrawn;

    /// <summary>The block asked for by <see cref="PeekWhenDrawn"/>: the occurrence it draws, and
    /// the part of it on the glass, in this surface's coordinates.</summary>
    internal Action<EventOpen, Rect>? PeekBeside { get; set; }

    /// <summary>Calls <see cref="PeekBeside"/> with the block the event begins in, once the grid has
    /// drawn it and come to rest.</summary>
    internal void PeekWhenDrawn(string account, string ev)
    {
        _peekWhenDrawn = (account, ev);
        Invalidate();
    }

    // Each frame at rest. The block is looked up again every time, so a page that arrives later, or
    // a scroll that settles, is what finds it.
    private void PeekIfDrawn(SurfaceMetrics m)
    {
        if (_pendingRecentre || _peekWhenDrawn is not var (account, ev))
        {
            return;
        }
        var weeks = _state.SecondWeekVisible(m)
            ? new[] { _state.Week, _state.Week + 1 }
            : new[] { _state.Week };
        foreach (var week in weeks)
        {
            var blocks = Page(week).Blocks;
            var i = CalendarHitTest.BlockOf(blocks.Select(b => (b.Span, b.Account, b.Event)).ToList(), account, ev);
            if (i < 0
                || CalendarHitTest.ShownRect(blocks[i].Span, m, m.Gutter + LeftOf(week, m), _state.ScrollY)
                    is not { } shown)
            {
                continue;
            }
            _peekWhenDrawn = null;
            var open = new EventOpen(blocks[i].Account, blocks[i].Event, blocks[i].OccurrenceStart);
            var rect = new Rect(shown.Left, shown.Top, shown.Width, shown.Height);
            // Off the frame callback, as a tap's own handler is.
            DispatcherQueue.TryEnqueue(() => PeekBeside?.Invoke(open, rect));
            return;
        }
    }
}
