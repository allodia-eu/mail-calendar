// The Labels submenu of the row menu and the command bar (docs/labels.md rule 27,
// docs/row-actions.md rule 11) apart from any WinUI type, so Mailcal.Tests can pin it: each item's
// automation id and glyph, a label's colour dot, and what a pick sends. The core decides the items,
// their order and every label's state; nothing about a label is decided here.

using System.Text.RegularExpressions;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;

namespace Allodia.Mailcal.Services;

/// <summary>What a pick in the Labels submenu does.</summary>
internal abstract record SubmenuPick
{
    private SubmenuPick()
    {
    }

    /// <summary>Puts <paramref name="Add"/> on every row and takes <paramref name="Remove"/> off,
    /// as a press on the picker's row does.</summary>
    internal sealed record Set(string[] Add, string[] Remove) : SubmenuPick;

    /// <summary>New label…: asks for a name on <paramref name="Account"/>, then puts it on the rows.</summary>
    internal sealed record NewOn(string Account) : SubmenuPick;

    /// <summary>Manage labels…: Settings → Labels on <paramref name="Account"/>.</summary>
    internal sealed record Manage(string Account) : SubmenuPick;
}

internal static partial class LabelsSubmenuRules
{
    /// <summary>New label… (docs/icons.md): E710 Add.</summary>
    internal const string NewGlyph = "\uE710";

    /// <summary>Manage labels… (docs/icons.md): E713 Setting.</summary>
    internal const string ManageGlyph = "\uE713";

    /// <summary>A label only some of the rows carry: the mark an indeterminate check box draws, as
    /// the picker's does, put where a menu item's check goes.</summary>
    internal const string MixedGlyph = "\uE73C";

    /// <summary>The automation id an item is found by.</summary>
    internal static string AutomationId(SubmenuItem item) => item switch
    {
        SubmenuItem.Label label => $"LabelsMenu_{label.LabelValue.Look.Id}",
        SubmenuItem.NewLabel => "LabelsMenuNew",
        _ => "LabelsMenuManage",
    };

    /// <summary>The account the rows are of: a menu offers Labels over one account's rows only.</summary>
    internal static string? Account(IReadOnlyList<SelectedRow> rows) => rows.Count == 0 ? null : rows[0] switch
    {
        SelectedRow.Message message => message.Account,
        SelectedRow.Thread thread => thread.Account,
        _ => null,
    };

    /// <summary>What picking <paramref name="item"/> over <paramref name="rows"/> sends, or
    /// <c>null</c> where the rows name no account.</summary>
    internal static SubmenuPick? Pick(SubmenuItem item, IReadOnlyList<SelectedRow> rows)
    {
        if (item is SubmenuItem.Label label)
        {
            var (add, remove) = LabelsPageRules.Press(label.LabelValue);
            return new SubmenuPick.Set(add, remove);
        }
        return Account(rows) switch
        {
            null => null,
            var account when item is SubmenuItem.NewLabel => new SubmenuPick.NewOn(account),
            var account => new SubmenuPick.Manage(account),
        };
    }

    /// <summary>A label's colour as a menu item's image: a dot filled and ringed with its swatch, as
    /// the picker draws it. A colour that is not "#rrggbb" is drawn grey.</summary>
    internal static string Dot(Swatch swatch) =>
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\">"
        + $"<circle cx=\"8\" cy=\"8\" r=\"5.5\" fill=\"{Hex(swatch.Background)}\" stroke=\"{Hex(swatch.Border)}\" stroke-width=\"1\"/>"
        + "</svg>";

    private static string Hex(string colour) => HexColour().IsMatch(colour) ? colour : "#808080";

    [GeneratedRegex("^#[0-9A-Fa-f]{6}$")]
    private static partial Regex HexColour();
}
