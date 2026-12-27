// The Labels submenu as this client draws it (docs/labels.md rule 27, docs/row-actions.md rule 11):
// what each pick sends over the rows the menu was asked about, which account New label… and Manage
// labels… act on, the ids and glyphs the items carry, and a label's colour dot.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class LabelsSubmenuTests
{
    private static readonly Swatch Light = new("#d4e8ff", "#003366", "#336699");

    private static PickerLabel Work(LabelState state, bool addsOnPress) =>
        new(new LabelLook(Id: "keyword:work", Name: "Work", Coloured: true, Colour: "#336699", Light: Light, Dark: Light), state, addsOnPress);

    private static readonly SelectedRow[] Rows =
        [new SelectedRow.Message("acc-1", "m-1"), new SelectedRow.Thread("acc-1", "t-1")];

    /// <summary>A label's pick is the picker's press: the core says whether it adds or takes off,
    /// a mixed label included.</summary>
    [Theory]
    [InlineData("Off", true, "keyword:work", "")]
    [InlineData("Mixed", true, "keyword:work", "")]
    [InlineData("On", false, "", "keyword:work")]
    public void ALabelsPickSendsWhatThePickersPressSends(string state, bool addsOnPress, string add, string remove)
    {
        var label = Work(Enum.Parse<LabelState>(state), addsOnPress);
        var pick = Assert.IsType<SubmenuPick.Set>(LabelsSubmenuRules.Pick(new SubmenuItem.Label(label), Rows));
        Assert.Equal(add, string.Join(",", pick.Add));
        Assert.Equal(remove, string.Join(",", pick.Remove));
    }

    /// <summary>New label… and Manage labels… act on the rows' account, a conversation's included.</summary>
    [Fact]
    public void NewLabelAndManageLabelsActOnTheRowsAccount()
    {
        Assert.Equal(new SubmenuPick.NewOn("acc-1"), LabelsSubmenuRules.Pick(new SubmenuItem.NewLabel(), Rows));
        Assert.Equal(new SubmenuPick.Manage("acc-2"), LabelsSubmenuRules.Pick(new SubmenuItem.ManageLabels(), [new SelectedRow.Thread("acc-2", "t-9")]));
        Assert.Null(LabelsSubmenuRules.Pick(new SubmenuItem.NewLabel(), []));
    }

    /// <summary>Each item is found by its own id; the last section's glyphs are docs/icons.md's.</summary>
    [Fact]
    public void EachItemCarriesItsIdAndTheLastSectionTheGlyphsTheIconsContractNames()
    {
        Assert.Equal("LabelsMenu_keyword:work", LabelsSubmenuRules.AutomationId(new SubmenuItem.Label(Work(LabelState.On, false))));
        Assert.Equal("LabelsMenuNew", LabelsSubmenuRules.AutomationId(new SubmenuItem.NewLabel()));
        Assert.Equal("LabelsMenuManage", LabelsSubmenuRules.AutomationId(new SubmenuItem.ManageLabels()));
        Assert.Equal("\uE710", LabelsSubmenuRules.NewGlyph);
        Assert.Equal("\uE713", LabelsSubmenuRules.ManageGlyph);
    }

    /// <summary>The dot is filled and ringed with the swatch; anything but a colour is drawn grey,
    /// so nothing else reaches the image.</summary>
    [Fact]
    public void TheDotIsTheSwatchAndNothingElse()
    {
        var dot = LabelsSubmenuRules.Dot(Light);
        Assert.Contains("fill=\"#d4e8ff\"", dot, StringComparison.Ordinal);
        Assert.Contains("stroke=\"#336699\"", dot, StringComparison.Ordinal);
        var odd = LabelsSubmenuRules.Dot(new Swatch("red\"/><script", "#000000", "#12345"));
        Assert.Contains("fill=\"#808080\"", odd, StringComparison.Ordinal);
        Assert.Contains("stroke=\"#808080\"", odd, StringComparison.Ordinal);
        Assert.DoesNotContain("script", odd, StringComparison.Ordinal);
    }
}
