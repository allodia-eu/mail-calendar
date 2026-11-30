// What Settings → Automatic replies says and decides about drawing the core's page
// (docs/automatic-replies.md): which catalog words each record is said with, the day and time as
// the core's text, the script that loads the message into the editor, and the order the editor's
// reads send in. Each catalog word is drawn as its own name in brackets, so a case reads which key
// it says.

using System.Reflection;
using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class AutomaticRepliesTests
{
    private static AutomaticRepliesCatalog Catalog()
    {
        var catalog = (AutomaticRepliesCatalog)Activator.CreateInstance(typeof(AutomaticRepliesCatalog), nonPublic: true)!;
        foreach (var property in typeof(AutomaticRepliesCatalog).GetProperties(BindingFlags.Instance | BindingFlags.NonPublic))
        {
            var name = property.Name;
            object said = property.PropertyType == typeof(MomentWords)
                ? new MomentWords($"[{name}]", $"[{name}Day]", $"[{name}Time]", $"[{name}None]")
                : $"[{name}]";
            property.SetValue(catalog, said);
        }
        return catalog;
    }

    private static readonly AutomaticRepliesWords Words = new(Catalog());

    private static readonly ControlState Free = new(true, false);

    private static AutomaticRepliesOutcome Outcome(AutomaticReplyResult result, AutomaticRepliesChangeKind change = AutomaticRepliesChangeKind.Save) =>
        new(1, "acct", change, result, false);

    [Fact]
    public void AnAccountIsItsAddressWithWhatItOffersWhereThatIsNotAReply()
    {
        Assert.Equal("ada@test.local", Words.Account(new AutomaticRepliesAccount("a", "ada@test.local", AutomaticRepliesOffer.Offered)));
        Assert.Equal(
            "ada@test.local · [OfferNotOffered]",
            Words.Account(new AutomaticRepliesAccount("a", "ada@test.local", AutomaticRepliesOffer.NotOffered)));
        Assert.Equal("[OfferNotKnownYet]", Words.Offer(AutomaticRepliesOffer.NotKnownYet));
    }

    [Fact]
    public void AnOutcomeIsItsHeadlineThenWhatItDidToTheRulesOrWhyItWasNotWritten()
    {
        Assert.Equal(["[OutcomeSaved]"], Words.Outcome(Outcome(new AutomaticReplyResult.Saved(null))));
        Assert.Equal(
            ["[OutcomeSaved]", "[RulesSwitchedOff]"],
            Words.Outcome(Outcome(new AutomaticReplyResult.Saved(AutomaticReplyRulesEffect.SwitchedOff))));
        Assert.Equal(
            ["[OutcomeTurnedOff]", "[RulesStillOff]"],
            Words.Outcome(Outcome(new AutomaticReplyResult.Saved(AutomaticReplyRulesEffect.StillOff), AutomaticRepliesChangeKind.TurnOff)));
        Assert.Equal(
            ["[OutcomeNotSaved]", "[FailureStorageFull]"],
            Words.Outcome(Outcome(new AutomaticReplyResult.Refused(AutomaticRepliesFailure.StorageFull))));
        Assert.Equal(["[OutcomeChangedElsewhere]"], Words.Outcome(Outcome(new AutomaticReplyResult.ChangedElsewhere())));
        Assert.Equal(["[OutcomeMayHaveSaved]"], Words.Outcome(Outcome(new AutomaticReplyResult.MayHaveSaved())));
        Assert.Equal(["[OutcomeAccountGone]"], Words.Outcome(Outcome(new AutomaticReplyResult.AccountGone())));
    }

    [Fact]
    public void OnlyAWriteThatDidNotGoAsAskedIsDrawnAsAnError()
    {
        // The rules switched off are said as they are: the reply was written.
        Assert.False(AutomaticRepliesWords.IsFailure(Outcome(new AutomaticReplyResult.Saved(AutomaticReplyRulesEffect.SwitchedOff))));
        Assert.True(AutomaticRepliesWords.IsFailure(Outcome(new AutomaticReplyResult.ChangedElsewhere())));
        Assert.True(AutomaticRepliesWords.IsFailure(Outcome(new AutomaticReplyResult.Refused(AutomaticRepliesFailure.SignIn))));
    }

    [Fact]
    public void AFailedReadAgainSaysTheReplyIsShownAsLastReadAndWhy()
    {
        Assert.Equal("[ReadAgainFailed] [FailureUnreachable]", Words.ReadAgainFailed(AutomaticRepliesFailure.Unreachable));
        Assert.Equal("[RefusalNeedsBothEnds]", Words.Refusal(AutomaticReplyRefusal.NeedsBothEnds));
        Assert.Equal("[AudienceContactsInOrganization]", Words.Audience(AutomaticReplyAudience.ContactsInOrganization));
        Assert.Equal("[StartNone]", Words.Bound(AutomaticReplyBound.Start).None);
        Assert.Equal("[EndTime]", Words.Bound(AutomaticReplyBound.End).Time);
    }

    [Fact]
    public void ADayAndATimeAreTheCoresTextBothWays()
    {
        Assert.Equal(new DateOnly(2026, 12, 24), AutomaticRepliesPageRules.Day("2026-12-24"));
        Assert.Null(AutomaticRepliesPageRules.Day(null));
        Assert.Null(AutomaticRepliesPageRules.Day("24-12-2026"));
        Assert.Equal("2026-01-05", AutomaticRepliesPageRules.DayText(new DateOnly(2026, 1, 5)));
        Assert.Equal(new TimeSpan(17, 30, 0), AutomaticRepliesPageRules.Time("17:30"));
        // A time not yet set is midnight, as the core holds it.
        Assert.Equal(TimeSpan.Zero, AutomaticRepliesPageRules.Time(null));
        Assert.Equal("09:05", AutomaticRepliesPageRules.TimeText(new TimeSpan(9, 5, 42)));
        Assert.Equal("00:00", AutomaticRepliesPageRules.TimeText(TimeSpan.Zero));
    }

    [Fact]
    public void HtmlIsLoadedAsASignaturesBodyAndTextIntoAnEmptyOne()
    {
        Assert.Equal(
            "window.setSignatureBody(\"\\u003Cp\\u003EAway\\u003C/p\\u003E\", \"Write\");",
            AutomaticRepliesPageRules.LoadScript(new AutomaticReplyBody.Html("<p>Away</p>"), "Write"));
        // The text goes in after an empty body, which is what carries the placeholder.
        Assert.Equal(
            "window.setSignatureBody(\"\", \"Write\");window.setPlainText(\"Back \\u0022soon\\u0022\");",
            AutomaticRepliesPageRules.LoadScript(new AutomaticReplyBody.Text("Back \"soon\""), "Write"));
    }

    [Fact]
    public void OnlyTheEditorsAnswerCarriesHtml()
    {
        Assert.Equal("<p>Hi</p>", AutomaticRepliesPageRules.WrittenHtml("{\"body_html\":\"<p>Hi</p>\",\"body_plain\":\"Hi\"}"));
        Assert.Null(AutomaticRepliesPageRules.WrittenHtml(null));
        Assert.Null(AutomaticRepliesPageRules.WrittenHtml("null"));
        Assert.Null(AutomaticRepliesPageRules.WrittenHtml("{\"body_plain\":\"Hi\"}"));
        Assert.Null(AutomaticRepliesPageRules.WrittenHtml("not json"));
    }

    [Fact]
    public void WorkRunsWhileAControlOnThePageOrItsFormRuns()
    {
        var form = new AutomaticReplyForm(
            Enabled: true, Switch: Free, SendingNow: false, Window: null, Start: null, End: null, Subject: null,
            Message: new AutomaticReplyMessage(new AutomaticReplyBody.Html(""), "", 1, Free), Audience: null,
            Refusal: null, Save: Free, Discard: null);
        var page = new AutomaticRepliesPage(
            Accounts: [], Selected: "acct", Picker: Free, State: new AutomaticRepliesState.Read(), Form: form,
            ReadFailed: null, Refresh: Free, Remedy: null, Outcome: null);
        Assert.False(AutomaticRepliesPageRules.Runs(page));
        Assert.True(AutomaticRepliesPageRules.Runs(page with { Refresh = new ControlState(false, true) }));
        Assert.True(AutomaticRepliesPageRules.Runs(page with { Form = form with { Save = new ControlState(false, true) } }));
        // What the top of the page draws leaves the form out, so typing never redraws it.
        Assert.Null(AutomaticRepliesPageRules.Top(page).Form);
    }

    [Fact]
    public void AnEditIsCountedOnceFromTheBaselineTheLoadLeft()
    {
        var sync = new AutomaticReplyEditorSync();
        var load = sync.Load(7);
        // Nothing counts while the load is going in.
        var early = sync.Begin();
        Assert.False(sync.Counted(early, 3));
        sync.End();
        sync.Seeded(load, 3);
        var same = sync.Begin();
        Assert.False(sync.Counted(same, 3));
        sync.End();
        var typed = sync.Begin();
        Assert.True(sync.Counted(typed, 4));
        Assert.Equal(7UL, sync.Written(typed));
        sync.End();
        var again = sync.Begin();
        Assert.False(sync.Counted(again, 4));
        sync.End();
    }

    [Fact]
    public void AReadBegunBeforeAnotherLoadIsDropped()
    {
        var sync = new AutomaticReplyEditorSync();
        sync.Seeded(sync.Load(1), 0);
        var read = sync.Begin();
        // The core put another message in the form while the read was out.
        sync.Seeded(sync.Load(2), 5);
        Assert.False(sync.Counted(read, 6));
        Assert.Null(sync.Written(read));
        Assert.False(sync.Reloads(2));
        Assert.True(sync.Reloads(3));
    }

    [Fact]
    public void ALoadWhoseCountWasNotReadTakesTheFirstCountAsItsBaseline()
    {
        var sync = new AutomaticReplyEditorSync();
        sync.Seeded(sync.Load(1), -1);
        var first = sync.Begin();
        Assert.False(sync.Counted(first, 2));
        sync.End();
        var next = sync.Begin();
        Assert.True(sync.Counted(next, 3));
    }

    [Fact]
    public void WhatWaitsRunsOnlyOnceEveryReadBeforeItHasEnded()
    {
        var sync = new AutomaticReplyEditorSync();
        var ran = new List<string>();
        sync.Begin();
        sync.Begin(() => ran.Add("save"));
        Assert.True(sync.Reading);
        Assert.Empty(sync.End());
        var waiting = sync.End();
        foreach (var then in waiting)
        {
            then();
        }
        Assert.Equal(["save"], ran);
        Assert.False(sync.Reading);
    }
}
