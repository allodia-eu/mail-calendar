// Labels as this client draws and words them (docs/labels.md): the wording of every state and
// refusal the core gives, which swatch a theme draws, what a press in the picker sends, how its
// check box shows a mixed selection, and that a search the core ran is not asked for again.

using System.Reflection;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class LabelsTests
{
    private static LabelsCatalog Catalog()
    {
        var catalog = (LabelsCatalog)Activator.CreateInstance(typeof(LabelsCatalog), nonPublic: true)!;
        foreach (var property in typeof(LabelsCatalog).GetProperties(BindingFlags.Instance | BindingFlags.NonPublic))
        {
            var name = property.Name;
            object said = property.PropertyType switch
            {
                var type when type == typeof(string) => $"[{name}]",
                var type when type == typeof(Func<string, string>) => new Func<string, string>(a => $"[{name} {a}]"),
                var type when type == typeof(Func<int, int, string>) => new Func<int, int, string>((a, b) => $"[{name} {a} {b}]"),
                _ => new Func<int, string>(n => $"[{name} {n}]"),
            };
            property.SetValue(catalog, said);
        }
        return catalog;
    }

    private static readonly LabelsWords Words = new(Catalog());

    private static readonly Swatch Light = new("#ffffff", "#000000", "#cccccc");
    private static readonly Swatch Dark = new("#000000", "#ffffff", "#333333");

    private static LabelLook Look(string name, string? colour = null) =>
        new(Id: $"keyword:{name.ToLowerInvariant()}", Name: name, Coloured: colour is not null, Colour: colour, Light: Light, Dark: Dark);

    private static LabelsOutcome Outcome(LabelChangeKind change, LabelsResult result) =>
        new(Serial: 1, Change: change, Result: result, Transient: false, FromPicker: false);

    private static readonly ControlState Free = new(true, false);

    [Fact]
    public void EveryNameRefusalIsWordedAndABlankFieldSaysNothingYet()
    {
        Assert.Equal((true, string.Empty), Words.Name(new LabelNameCheck.Valid()));
        Assert.Equal((false, string.Empty), Words.Name(new LabelNameCheck.Refused(new LabelNameProblem.Blank())));
        Assert.Equal((false, "[NamePadded]"), Words.Name(new LabelNameCheck.Refused(new LabelNameProblem.Padded())));
        Assert.Equal((false, "[NameTooLong 40]"), Words.Name(new LabelNameCheck.Refused(new LabelNameProblem.TooLong(40))));
        Assert.Equal("[NameTaken]", Words.Problem(new LabelNameProblem.Taken()));
        Assert.Equal("[NameCaseOnly]", Words.Problem(new LabelNameProblem.CaseOnly()));
        Assert.Equal("[NameReserved]", Words.Problem(new LabelNameProblem.Reserved()));
        Assert.Equal("[NameUnusable]", Words.Problem(new LabelNameProblem.Unusable()));
    }

    [Fact]
    public void ThePickersNewLabelWaitsWhileTheCoreHasNoAnswerAndTakesAnExistingName()
    {
        Assert.Equal((false, string.Empty), Words.NewLabel(null));
        Assert.Equal((true, string.Empty), Words.NewLabel(new NewLabel.Create("Work")));
        // A name another label has applies that label rather than being refused.
        Assert.Equal((true, string.Empty), Words.NewLabel(new NewLabel.Existing("keyword:work")));
        Assert.Equal((false, "[NameReserved]"), Words.NewLabel(new NewLabel.Refused(new LabelNameProblem.Reserved())));
    }

    [Fact]
    public void AnOutcomeSaysWhatTheChangeCameToAndOnlyARefusalIsAFailure()
    {
        Assert.Equal("[OutcomeCreated]", Words.Outcome(Outcome(LabelChangeKind.Create, new LabelsResult.Done())));
        Assert.Equal("[OutcomeRenamed]", Words.Outcome(Outcome(LabelChangeKind.Rename, new LabelsResult.Done())));
        Assert.Equal("[OutcomeRecoloured]", Words.Outcome(Outcome(LabelChangeKind.Recolour, new LabelsResult.Done())));
        Assert.Equal("[OutcomeDeleted]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.Done())));
        Assert.Equal("[OutcomeQueued]", Words.Outcome(Outcome(LabelChangeKind.Rename, new LabelsResult.Queued())));
        Assert.Equal("[OutcomeMayHaveSaved]", Words.Outcome(Outcome(LabelChangeKind.Rename, new LabelsResult.MayHaveSaved())));
        Assert.Equal("[NameTaken]", Words.Outcome(Outcome(LabelChangeKind.Create, new LabelsResult.NameTaken())));
        Assert.Equal("[NamePadded]", Words.Outcome(Outcome(LabelChangeKind.Create, new LabelsResult.Refused(new LabelNameProblem.Padded()))));
        Assert.Equal("[OutcomeChangedElsewhere]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.ChangedElsewhere())));
        Assert.Equal("[OutcomeUnreachable]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.Failed(LabelsFailure.Unreachable))));
        Assert.Equal("[OutcomeSignIn]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.Failed(LabelsFailure.SignIn))));
        Assert.Equal("[OutcomeNotPermitted]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.Failed(LabelsFailure.NotPermitted))));
        Assert.Equal("[OutcomeFailed]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.Failed(LabelsFailure.Failed))));
        Assert.Equal("[OutcomeAccountGone]", Words.Outcome(Outcome(LabelChangeKind.Delete, new LabelsResult.AccountGone())));

        Assert.False(LabelsWords.IsFailure(Outcome(LabelChangeKind.Create, new LabelsResult.Done())));
        Assert.False(LabelsWords.IsFailure(Outcome(LabelChangeKind.Create, new LabelsResult.Queued())));
        Assert.True(LabelsWords.IsFailure(Outcome(LabelChangeKind.Create, new LabelsResult.NameTaken())));
    }

    [Fact]
    public void DeleteSaysTheMailStaysAndWhatTheAccountAdds()
    {
        Assert.Equal(("[DeleteTitle Work]", "[DeleteMessage]"), Words.Delete("Work", LabelDeleteNote.Plain));
        Assert.Equal("[DeleteMessage] [DeleteSublabelsStay]", Words.Delete("Work", LabelDeleteNote.SublabelsStay).Message);
        Assert.Equal("[DeleteMessage] [DeleteEventsContacts]", Words.Delete("Work", LabelDeleteNote.EventsAndContacts).Message);
        Assert.Equal("[DeleteMessage] [DeleteDevice]", Words.Delete("Work", LabelDeleteNote.ForgetsDeviceName).Message);
    }

    [Fact]
    public void AnAccountIsListedWithWhatItOffersWhereThatIsNotLabels()
    {
        Assert.Equal("a@test.local", Words.Account(new LabelsAccount("a", "a@test.local", LabelsOffer.Offered)));
        Assert.Equal("a@test.local · [OfferNotOffered]", Words.Account(new LabelsAccount("a", "a@test.local", LabelsOffer.NotOffered)));
        Assert.Equal("a@test.local · [OfferNotKnownYet]", Words.Account(new LabelsAccount("a", "a@test.local", LabelsOffer.NotKnownYet)));
    }

    [Fact]
    public void ASwatchIsSpokenByItsPlaceAndARowNamesItsLabelsThenHowManyMore()
    {
        // Never by its hex value: "Colour 1 of 10".
        Assert.Equal("[ColourNumber 1 10]", Words.Colour(0, 10));
        Assert.Equal("[More 2]", Words.More(2));
        Assert.Equal(", Work, Receipts, [MoreDescription 2]", Words.Spoken([Look("Work"), Look("Receipts")], 2));
        Assert.Equal(", Work", Words.Spoken([Look("Work")], 0));
        Assert.Equal(string.Empty, Words.Spoken([], 0));
        Assert.Equal("[SearchAction Work]", Words.Search("Work"));
    }

    [Fact]
    public void AThemeDrawsItsOwnSwatchAndAColourIsFoundAmongThoseOffered()
    {
        var look = Look("Work", "#AA0000");
        Assert.Same(Light, LabelsPageRules.SwatchOf(look, dark: false));
        Assert.Same(Dark, LabelsPageRules.SwatchOf(look, dark: true));

        LabelPaletteColour[] colours = [new("#00aa00", Light, Dark), new("#aa0000", Light, Dark)];
        Assert.Equal(1, LabelsPageRules.ColourAt(colours, "#AA0000"));
        Assert.Equal(-1, LabelsPageRules.ColourAt(colours, "#123456"));
        Assert.Equal(-1, LabelsPageRules.ColourAt(colours, null));
    }

    [Fact]
    public void APickerPressSendsWhatTheCoreSaysAndAMixedLabelIsIndeterminate()
    {
        var work = Look("Work");
        var adds = LabelsPageRules.Press(new PickerLabel(work, LabelState.Mixed, AddsOnPress: true));
        Assert.Equal(["keyword:work"], adds.Add);
        Assert.Empty(adds.Remove);
        var removes = LabelsPageRules.Press(new PickerLabel(work, LabelState.On, AddsOnPress: false));
        Assert.Empty(removes.Add);
        Assert.Equal(["keyword:work"], removes.Remove);
        Assert.True(LabelsPageRules.Checked(LabelState.On));
        Assert.False(LabelsPageRules.Checked(LabelState.Off));
        Assert.Null(LabelsPageRules.Checked(LabelState.Mixed));
    }

    [Fact]
    public void WorkRunsOnThePageWhileAnyOfItsControlsRuns()
    {
        var running = new ControlState(false, true);
        var row = new LabelRow(Look("Work"), Waiting: false, Rename: Free, Recolour: null, Delete: Free);
        var page = new LabelsPage(
            Accounts: [], Selected: "a", Picker: Free, Refresh: Free, State: LabelsListState.Listed, Labels: [row], Creating: [],
            Add: Free, Colours: [], MaxNameLen: null, Kept: LabelsKept.Account, DeleteNote: LabelDeleteNote.Plain,
            Work: null, Outcome: null);
        Assert.False(LabelsPageRules.Runs(page));
        Assert.True(LabelsPageRules.Runs(page with { Labels = [row with { Delete = running }] }));
        Assert.True(LabelsPageRules.Runs(page with { Picker = running }));
    }

    [Fact]
    public void TwoRowsCarryTheSameLabelsWhenTheirLooksAgree()
    {
        var a = new RowLabels("a", [Look("Work")], 1);
        Assert.Equal(a, new RowLabels("a", [Look("Work")], 1));
        Assert.NotEqual(a, new RowLabels("a", [Look("Work")], 2));
        Assert.NotEqual(a, new RowLabels("a", [Look("Home")], 1));
        Assert.True(RowLabels.None.IsEmpty);
    }

    [Theory]
    [InlineData("red", "red", false)]
    [InlineData("red", "RED", false)]
    [InlineData(null, null, false)]
    [InlineData("red", "blue", true)]
    [InlineData("red", null, true)]
    [InlineData(null, "red", true)]
    public void PickingTheColourALabelAlreadyHasSendsNothing(string? current, string? picked, bool sends) =>
        Assert.Equal(sends, LabelsPageRules.Recolours(current, picked));
}
