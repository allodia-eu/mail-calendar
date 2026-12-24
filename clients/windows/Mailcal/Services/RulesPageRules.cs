// What Settings → Rules decides about drawing the core's records (docs/mail-rules.md), apart from
// any WinUI type so Mailcal.Tests can pin it: whether work runs on the page, how a kind picker
// orders its kinds, when a redraw is needed at all, how a field follows the record while it is
// typed in, and where focus goes once the editor closes. No rule about a rule is decided here.

using System.IO;
using System.Linq;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal static class RulesPageRules
{
    /// <summary>Whether work a control on the page started runs: what starts the page's quiet hold
    /// (docs/waiting.md rule 8).</summary>
    internal static bool Runs(RulesPage page) =>
        new ControlState?[] { page.Picker, page.Refresh, page.Add }
            .Concat(page.Rules.SelectMany(rule => new[] { rule.Toggle, rule.Edit, rule.MoveUp, rule.MoveDown, rule.Delete }))
            .Any(control => control is { Running: true });

    /// <summary>Orders <paramref name="kinds"/> for a picker: the ones not in
    /// <paramref name="expert"/> first, then the expert ones after "More options", each in the
    /// record's order.</summary>
    internal static KindMenu<T> Menu<T>(IReadOnlyList<T> kinds, IReadOnlyList<T> expert)
    {
        var common = kinds.Where(kind => !expert.Contains(kind)).ToArray();
        var more = kinds.Where(expert.Contains).ToArray();
        return new KindMenu<T>([.. common, .. more], more.Length > 0 ? common.Length : null);
    }

    /// <summary>Whether two of the core's records say the same, part by part: the generated
    /// records compare their arrays by reference. Compared as the bindings write them, which needs
    /// no reflection: a native build strips what only reflection would reach.</summary>
    internal static bool Same(RulesPage? a, RulesPage? b) => Same(FfiConverterTypeRulesPage.INSTANCE, a, b);

    /// <inheritdoc cref="Same(RulesPage?, RulesPage?)"/>
    internal static bool Same(RuleEditor? a, RuleEditor? b) => Same(FfiConverterTypeRuleEditor.INSTANCE, a, b);

    /// <inheritdoc cref="Same(RulesPage?, RulesPage?)"/>
    internal static bool Same(LabelsPage? a, LabelsPage? b) => Same(FfiConverterTypeLabelsPage.INSTANCE, a, b);

    /// <inheritdoc cref="Same(RulesPage?, RulesPage?)"/>
    internal static bool Same(BrowserSignIn? a, BrowserSignIn? b) => Same(FfiConverterTypeBrowserSignIn.INSTANCE, a, b);

    /// <inheritdoc cref="Same(RulesPage?, RulesPage?)"/>
    internal static bool Same(AutomaticRepliesPage? a, AutomaticRepliesPage? b) =>
        Same(FfiConverterTypeAutomaticRepliesPage.INSTANCE, a, b);

    /// <inheritdoc cref="Same(RulesPage?, RulesPage?)"/>
    internal static bool Same(AutomaticReplyAudiencePicker? a, AutomaticReplyAudiencePicker? b) =>
        Same(FfiConverterTypeAutomaticReplyAudiencePicker.INSTANCE, a, b);

    private static bool Same<T>(FfiConverterRustBuffer<T> converter, T? a, T? b)
        where T : class
    {
        return a is null || b is null ? a is null && b is null : Written(a).SequenceEqual(Written(b));

        byte[] Written(T record)
        {
            using var bytes = new MemoryStream();
            converter.Write(record, new BigEndianStream(bytes));
            return bytes.ToArray();
        }
    }

    /// <summary>The editor without what is drawn in place (what was typed and a size's number with
    /// it, the refusals, the problems, Save, Cancel, the outcome, the preview and a failed read):
    /// when it moves, the form is drawn again whole; otherwise only those are.</summary>
    internal static RuleEditor Shape(RuleEditor editor)
    {
        static RuleValue Blank(RuleValue value) => new(string.Empty, null);
        static RuleConditionRow Row(RuleConditionRow row) => row with
        {
            Header = row.Header is null ? null : Blank(row.Header),
            Values = row.Values.Select(Blank).ToArray(),
            // A size's number follows what is typed in its field, as the field's text does.
            SizeAmount = null,
        };
        var free = new ControlState(false, false);
        return editor with
        {
            Name = editor.Name is null ? null : string.Empty,
            NameRefusal = null,
            Conditions = editor.Conditions.Select(Row).ToArray(),
            Exceptions = editor.Exceptions?.Select(Row).ToArray(),
            Actions = editor.Actions
                .Select(row => row with { Addresses = row.Addresses.Select(Blank).ToArray(), NeedsFolder = false })
                .ToArray(),
            Problems = [],
            NoAction = false,
            Save = free,
            Cancel = free,
            Outcome = null,
            SaveAsks = null,
            Preview = editor.Preview with { Conditions = [], Exceptions = [], Actions = [] },
            ReadFailure = null,
        };
    }

    /// <summary>Whether <paramref name="part"/> names the whole rule rather than one row.</summary>
    internal static bool OfWholeRule(RulePart part) =>
        part is not (RulePart.Condition or RulePart.Exception or RulePart.Action);

    /// <summary>Each part that <paramref name="problems"/> names <paramref name="row"/> by.</summary>
    internal static RuleLoss[] Of(IEnumerable<RuleLoss> problems, RulePart row) =>
        problems.Where(loss => loss.Part.Equals(row)).ToArray();
}

/// <summary>A kind picker's list: the common kinds first, then the expert ones from
/// <see cref="MoreFrom"/>, after "More options".</summary>
internal sealed record KindMenu<T>(T[] Kinds, int? MoreFrom);

/// <summary>
/// One field's text as typed, following the editor's record. A keystroke is sent at once, but a
/// record read before the core had it can still be drawn: one holding a text the field sent on
/// its way to what it holds now. So the field remembers what it sent and has not yet seen come
/// back, and a record holding one of those is the core catching up, never a reason to move the
/// field. Only a record that moved to a text the field never sent (a row's kind changed, another
/// rule found) is drawn over what is typed.
/// </summary>
internal sealed class RuleFieldText(string initial)
{
    private readonly List<string> _sent = [];
    private string _drawn = initial;

    /// <summary>What the field holds.</summary>
    internal string Text { get; private set; } = initial;

    /// <summary>Follows the record's <paramref name="text"/>; true when the field is to show it.</summary>
    internal bool Follow(string text)
    {
        if (text == _drawn)
        {
            return false;
        }
        _drawn = text;
        var seen = _sent.IndexOf(text);
        if (seen >= 0)
        {
            // Everything sent before it has been overtaken; what came after is still on its way.
            _sent.RemoveRange(0, seen + 1);
            return false;
        }
        _sent.Clear();
        if (text == Text)
        {
            return false;
        }
        Text = text;
        return true;
    }

    /// <summary>The box shows <paramref name="shown"/> for the text it was given, which a
    /// single-line box can change (a value with a line break): that is what the field holds, and
    /// nothing anybody typed, so it is not sent.</summary>
    internal void Shown(string shown) => Text = shown;

    /// <summary>The person typed <paramref name="next"/>; true when it differs from what the
    /// field held, and so is sent.</summary>
    internal bool Type(string next)
    {
        if (next == Text)
        {
            return false;
        }
        Text = next;
        _sent.Add(next);
        return true;
    }
}

/// <summary>
/// Where focus goes back to when the editor closes: the row the page names
/// (<c>focus_after_editor</c>, by the row's key, which survives the read that follows a save), else
/// New rule.
/// </summary>
internal sealed class RulesFocusReturn
{
    private bool _open;
    private bool _deciding;

    /// <summary>Follows whether the editor is open. Once it has closed and the page is not
    /// <paramref name="pending"/> (the core still reads the rules the editor saved): the key of the
    /// row that takes focus, where <paramref name="target"/> names one <paramref name="listed"/>,
    /// else the empty string for New rule. Otherwise <c>null</c>: focus stays where it is, and
    /// while the page is pending, nothing is decided.</summary>
    internal string? Follow(bool editorOpen, bool pending, string? target, IReadOnlyCollection<string> listed)
    {
        if (_open && !editorOpen)
        {
            _deciding = true;
        }
        _open = editorOpen;
        if (!_deciding || editorOpen || pending)
        {
            return null;
        }
        _deciding = false;
        return target is not null && listed.Contains(target) ? target : string.Empty;
    }
}

/// <summary>Which outcomes of a Settings page have been said, by their serial: a client says each
/// once, and the one standing when the page first draws was said before.</summary>
internal sealed class RulesOutcomeSerials(ulong? standing)
{
    private ulong _said = standing ?? 0;

    /// <summary>Whether <paramref name="outcome"/> is new, and so is to be said; it counts as said.</summary>
    internal bool Fresh(RulesOutcome? outcome) => Fresh(outcome?.Serial);

    /// <summary>The same for Settings → Automatic replies' outcome.</summary>
    internal bool FreshReply(AutomaticRepliesOutcome? outcome) => Fresh(outcome?.Serial);

    /// <summary>The same for Settings → Labels' outcome.</summary>
    internal bool FreshLabels(LabelsOutcome? outcome) => Fresh(outcome?.Serial);

    private bool Fresh(ulong? serial)
    {
        if (serial is not { } said || said <= _said)
        {
            return false;
        }
        _said = said;
        return true;
    }
}

/// <summary>
/// Whether a control keeps its usual look while work runs on its page (docs/waiting.md rule 8),
/// decided per control. While work runs and has not yet outlasted the core's threshold
/// (<see cref="Quiet"/>), a held control looks free only where the last draw in which nothing ran
/// showed it free: one held for its own reason (the first rule's Move up) or first drawn while the
/// work runs is drawn held at once. A running control keeps its usual look throughout.
/// </summary>
internal sealed class HeldLook
{
    private readonly HashSet<string> _free = [];
    private bool _working;

    /// <summary>Work runs and has not yet run longer than the core's threshold.</summary>
    internal bool Quiet { get; set; }

    /// <summary>A draw starts: <paramref name="working"/> says whether work runs on the page.</summary>
    internal void Drawing(bool working) => _working = working;

    /// <summary>Whether the control named <paramref name="id"/>, in <paramref name="state"/>, is
    /// drawn as it looks when free; a draw in which nothing runs remembers it.</summary>
    internal bool LooksFree(string id, ControlState state)
    {
        if (!_working)
        {
            if (state.Enabled)
            {
                _free.Add(id);
            }
            else
            {
                _free.Remove(id);
            }
            return state.Enabled;
        }
        return state.Enabled || state.Running || (Quiet && _free.Contains(id));
    }
}
