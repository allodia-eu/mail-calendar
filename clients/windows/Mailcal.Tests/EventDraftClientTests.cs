// What the Windows editor adds to the core's draft: the wall clocks it reads off the draft and writes
// back, the duration an end's entry carries, and the notes it hands the editor bundle and reads back.
// The draft's own decisions are the core's (DraftStub stands in for them).
using System;
using Allodia.Mailcal.Calendar;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class EventDraftClientTests
{
    [Fact]
    public void A_moved_span_sets_both_days_and_both_times()
    {
        var editor = DraftStub.Editor(DraftStub.New(), DraftStub.Check);
        var changes = 0;
        editor.Changed += () => changes++;
        editor.SetSpan(
            new DateTime(2026, 8, 3, 23, 30, 0, DateTimeKind.Unspecified),
            new DateTime(2026, 8, 4, 0, 15, 0, DateTimeKind.Unspecified));
        var values = editor.Draft.Values;
        Assert.Equal(("2026-08-03", 1410u, "2026-08-04", 15u), (values.StartDate, values.StartMinutes, values.EndDate, values.EndMinutes));
        // The controls redraw once, from the span whole, never from half of it.
        Assert.Equal(1, changes);
    }

    [Fact]
    public void An_all_day_draft_reads_as_its_days_at_midnight()
    {
        var editor = DraftStub.Editor(DraftStub.Edit([], [], allDay: true), DraftStub.Check);
        Assert.Equal(new DateTime(2026, 8, 3), editor.Start);
        Assert.Null(editor.Opened);
    }

    [Fact]
    public void A_stored_timed_event_carries_the_time_it_opened_with()
    {
        var editor = DraftStub.Editor(DraftStub.Edit([], []), DraftStub.Check);
        editor.SetSpan(editor.Start.AddHours(1), editor.End.AddHours(1));
        Assert.Equal(
            (new DateTime(2026, 8, 3, 10, 0, 0), new DateTime(2026, 8, 3, 11, 0, 0)), editor.Opened);
    }

    [Fact]
    public void A_wall_clock_that_does_not_parse_is_the_epoch_not_a_crash()
    {
        Assert.Equal(new DateTime(1970, 1, 1), EventDraftEditor.Wall("not a day", 30));
        Assert.Equal(new DateTime(2026, 8, 3, 9, 30, 0), CalendarFormat.ParseWall("2026-08-03T09:30:00"));
        Assert.Equal(new DateTime(2026, 8, 3), CalendarFormat.ParseWall("2026-08-03"));
    }

    [Theory]
    [InlineData(30u, "m30")]
    [InlineData(60u, "h1")]
    [InlineData(150u, "h2m30")]
    public void A_duration_takes_the_catalogs_shape_for_its_parts(uint minutes, string expected) =>
        Assert.Equal(
            expected,
            CalendarFormat.Duration(minutes, m => $"m{m}", h => $"h{h}", (h, m) => $"h{h}m{m}"));

    [Fact]
    public void Empty_notes_load_nothing_so_the_placeholder_shows()
    {
        var script = EventNotesRules.LoadScript(string.Empty, "Add notes");
        Assert.Contains("window.setComposerPlainText(true);", script);
        Assert.Contains("window.setSignatureBody(\"\", \"Add notes\");", script);
        Assert.DoesNotContain("setPlainText(", script);
    }

    [Fact]
    public void Notes_are_loaded_as_text_quoted_for_the_script()
    {
        var script = EventNotesRules.LoadScript("Bring the \"plan\"\n</script>", "Add notes");
        Assert.Contains("window.setPlainText(\"Bring the \\u0022plan\\u0022\\n\\u003C/script\\u003E\");", script);
    }

    [Theory]
    [InlineData("Agenda\n", "Agenda")]
    [InlineData("Line one\nLine two", "Line one\r\nLine two")]
    public void A_read_that_only_ended_the_text_or_changed_its_line_breaks_is_no_edit(string read, string seed) =>
        Assert.Equal(seed, EventNotesRules.Written(read, seed));

    [Fact]
    public void A_read_that_changed_the_words_is_the_notes()
    {
        Assert.Equal("Agenda, revised", EventNotesRules.Written("Agenda, revised", "Agenda"));
        Assert.Equal("Agenda", EventNotesRules.Written(null, "Agenda"));
    }
}
