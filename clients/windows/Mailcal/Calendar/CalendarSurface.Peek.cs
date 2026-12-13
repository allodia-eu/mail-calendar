// A peek opened without a tap: the showcase's meeting screen asks for one on an event, and the grid
// opens it as a tap there would, once a week on the glass draws the block at rest.
using System.Linq;
using Windows.Foundation;

namespace Allodia.Mailcal.Calendar;

internal sealed partial class CalendarSurface
{
    private (string Account, string Event)? _peekWhenDrawn;

    /// <summary>Raises <see cref="OpenEvent"/> for the block the event begins in, as a tap on it
    /// would, once the grid has drawn it and come to rest.</summary>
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
            // Off the frame callback, as a tap's own handler is.
            DispatcherQueue.TryEnqueue(() => OpenEvent?.Invoke(open, ToRect(shown)));
            return;
        }
    }

    private static Rect ToRect(GridRect r) => new(r.Left, r.Top, r.Width, r.Height);
}
