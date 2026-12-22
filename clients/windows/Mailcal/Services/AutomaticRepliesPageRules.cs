// What Settings → Automatic replies decides about drawing the core's page (docs/automatic-replies.md),
// apart from any WinUI type so Mailcal.Tests can pin it: whether work runs on the page, which part of
// the page a record moved, the day and time as the core's text, and the script that loads the
// message into the editor. No rule about a reply is decided here.

using System.Globalization;
using System.Linq;
using System.Text.Json;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal static class AutomaticRepliesPageRules
{
    /// <summary>Whether work a control on the page started runs: what starts the page's quiet hold
    /// (docs/waiting.md rule 8).</summary>
    internal static bool Runs(AutomaticRepliesPage page)
    {
        var controls = new List<ControlState?> { page.Picker, page.Refresh };
        if (page.Form is { } form)
        {
            controls.AddRange([form.Switch, form.Message.Control, form.Save, form.Start?.Control, form.End?.Control,
                form.Subject?.Control, form.Audience?.Control, form.Discard]);
        }
        return controls.Any(control => control is { Running: true });
    }

    /// <summary>The part of the page above the form: the picker, Refresh, the outcome and the
    /// state, with what a failed read offers.</summary>
    internal static AutomaticRepliesPage Top(AutomaticRepliesPage page) => page with { Form = null };

    /// <summary>The switch and the window's two ends, drawn together.</summary>
    internal static FormHead? Head(AutomaticReplyForm? form, bool use24Hour) =>
        form is null ? null : new FormHead(form.Enabled, form.Switch, form.SendingNow, form.Window, form.Start, form.End, use24Hour);

    /// <summary>Why Save is held, Save and Discard, drawn together.</summary>
    internal static FormActions? Actions(AutomaticReplyForm? form) =>
        form is null ? null : new FormActions(form.Refusal, form.Save, form.Discard);

    /// <summary><c>YYYY-MM-DD</c> as a day; null for text that is not one.</summary>
    internal static DateOnly? Day(string? text) =>
        DateOnly.TryParseExact(text, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var day) ? day : null;

    /// <summary>A day as the core's text.</summary>
    internal static string DayText(DateOnly day) => day.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

    /// <summary><c>HH:MM</c> as a time of day; midnight for text that is not one, as the core holds
    /// a time not yet set.</summary>
    internal static TimeSpan Time(string? text) =>
        TimeOnly.TryParseExact(text, "HH:mm", CultureInfo.InvariantCulture, DateTimeStyles.None, out var time)
            ? time.ToTimeSpan()
            : TimeSpan.Zero;

    /// <summary>A time of day as the core's text, to the minute.</summary>
    internal static string TimeText(TimeSpan time) =>
        TimeOnly.FromTimeSpan(new TimeSpan(time.Hours, time.Minutes, 0)).ToString("HH:mm", CultureInfo.InvariantCulture);

    /// <summary>The script that loads <paramref name="body"/> with <paramref name="placeholder"/>:
    /// HTML as a signature's body, or text into an empty one, which is what carries the placeholder
    /// (docs/automatic-replies.md rule 8).</summary>
    internal static string LoadScript(AutomaticReplyBody body, string placeholder)
    {
        var said = JsonSerializer.Serialize(placeholder, AppJson.Default.String);
        return body switch
        {
            AutomaticReplyBody.Text text =>
                $"window.setSignatureBody(\"\", {said});window.setPlainText({JsonSerializer.Serialize(text.TextValue, AppJson.Default.String)});",
            AutomaticReplyBody.Html html => $"window.setSignatureBody({JsonSerializer.Serialize(html.HtmlValue, AppJson.Default.String)}, {said});",
            _ => $"window.setSignatureBody(\"\", {said});",
        };
    }

    /// <summary>The HTML <c>window.signatureBody()</c> hands back; null where it is not its answer.</summary>
    internal static string? WrittenHtml(string? json)
    {
        if (string.IsNullOrWhiteSpace(json))
        {
            return null;
        }
        try
        {
            using var parsed = JsonDocument.Parse(json);
            return parsed.RootElement.ValueKind == JsonValueKind.Object
                && parsed.RootElement.TryGetProperty("body_html", out var html)
                && html.ValueKind == JsonValueKind.String
                ? html.GetString()
                : null;
        }
        catch (JsonException)
        {
            return null;
        }
    }
}

/// <summary>The switch and the window, as the page draws them; the clock they are drawn on is part
/// of it.</summary>
internal sealed record FormHead(
    bool Enabled, ControlState Switch, bool SendingNow, AutomaticReplyWindow? Window, AutomaticReplyMoment? Start,
    AutomaticReplyMoment? End, bool Use24Hour);

/// <summary>Why Save is held, Save and Discard.</summary>
internal sealed record FormActions(AutomaticReplyRefusal? Refusal, ControlState Save, ControlState? Discard);

/// <summary>
/// What the message's editor keeps to send what was written in order. Reading the editor is two
/// round trips: its change count, then, where that moved, its HTML. A read started while another
/// is between its trips must not let what waits on it (Save, leaving the page) go before the
/// other's <c>SetMessage</c>, so every read is counted until it ends and what waits runs only once
/// none is left. A load starts a new generation: an answer to a read begun before it is dropped,
/// and nothing counts as an edit until the load's own count is in.
/// </summary>
internal sealed class AutomaticReplyEditorSync
{
    private ulong _generation;
    private bool _seeding = true;

    // The change count edits are measured from; null where the load's count could not be read, and
    // the first count read becomes it.
    private int? _revision;
    private int _reading;
    private readonly List<Action> _waiting = [];

    /// <summary>The seed last loaded.</summary>
    internal ulong? Loaded { get; private set; }

    /// <summary>Whether a read has started and not ended.</summary>
    internal bool Reading => _reading > 0;

    /// <summary>Whether the message with <paramref name="seed"/> is to be loaded: one the editor has
    /// not loaded.</summary>
    internal bool Reloads(ulong seed) => Loaded != seed;

    /// <summary>The message with <paramref name="seed"/> goes in: a new generation, in which
    /// nothing counts as an edit until <see cref="Seeded"/> is told what the load left.</summary>
    internal ulong Load(ulong seed)
    {
        _generation++;
        Loaded = seed;
        _seeding = true;
        return _generation;
    }

    /// <summary>The change count the load <paramref name="load"/> left: the baseline, where no
    /// other load came since.</summary>
    internal void Seeded(ulong load, int? count)
    {
        if (load != _generation)
        {
            return;
        }
        _seeding = false;
        _revision = count is >= 0 ? count : null;
    }

    /// <summary>Starts a read, with <paramref name="then"/> to run once it and every read before
    /// it have ended.</summary>
    internal ulong Begin(Action? then = null)
    {
        _reading++;
        if (then is not null)
        {
            _waiting.Add(then);
        }
        return _generation;
    }

    /// <summary>The change count the read <paramref name="read"/> got: whether the editor's HTML is
    /// to be read and sent.</summary>
    internal bool Counted(ulong read, int? count)
    {
        if (read != _generation || count is not >= 0 || _seeding)
        {
            return false;
        }
        if (_revision is not { } last)
        {
            _revision = count;
            return false;
        }
        if (count == last)
        {
            return false;
        }
        _revision = count;
        return true;
    }

    /// <summary>The seed the HTML the read <paramref name="read"/> got was written over, to send it
    /// with; null where a load came since, and it is dropped.</summary>
    internal ulong? Written(ulong read) => read == _generation ? Loaded : null;

    /// <summary>Ends a read: what waits, once no read is left.</summary>
    internal Action[] End()
    {
        _reading = Math.Max(_reading - 1, 0);
        if (_reading > 0)
        {
            return [];
        }
        var waiting = _waiting.ToArray();
        _waiting.Clear();
        return waiting;
    }
}
