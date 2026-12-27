// Which of the core's notices the Windows client draws where (docs/notices.md rules 2, 6 and 12).
// The core has ranked them; every rule here keeps that order.

using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;
using uniffi.mailcal_rules;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class NoticeRulesTests
{
    private static Notice Make(
        string id,
        string screens,
        string severity = nameof(NoticeSeverity.Degraded),
        string? account = null,
        bool dismissible = false,
        bool remedyFailed = false,
        bool action = true,
        NoticeKind? kind = null) =>
        new(
            Id: id,
            Kind: kind ?? new NoticeKind.Unreachable(),
            Title: new NoticeText("notice_" + id, new Dictionary<string, string> { ["address"] = account ?? "" }),
            Detail: null,
            Mark: account is null ? null : new NoticeText("notice_mark_" + id, []),
            Severity: Enum.Parse<NoticeSeverity>(severity),
            Screens: Enum.Parse<NoticeScreens>(screens),
            Account: account,
            Action: action ? NoticeAction.Retry : null,
            ActionLabel: action ? new NoticeText("notice_action_retry", []) : null,
            SecondAction: null,
            SecondActionLabel: null,
            Running: false,
            Dismissible: dismissible,
            RemedyFailed: remedyFailed);

    private static string Words(NoticeText text) =>
        text.Key + (text.Args.TryGetValue("address", out var address) && address.Length > 0 ? ":" + address : "");

    [Theory]
    [InlineData(nameof(AppDestination.Mail), nameof(NoticeScreens.Mail))]
    [InlineData(nameof(AppDestination.Calendar), nameof(NoticeScreens.Calendar))]
    [InlineData(nameof(AppDestination.Contacts), nameof(NoticeScreens.Contacts))]
    public void Each_destination_is_the_screen_of_its_name(string destination, string screen) =>
        Assert.Equal(Enum.Parse<NoticeScreens>(screen), NoticeRules.ScreenOf(Enum.Parse<AppDestination>(destination)));

    [Fact]
    public void The_bar_draws_the_first_notice_that_belongs_to_the_screen_in_the_cores_order()
    {
        Notice[] notices =
        [
            Make("calendar", nameof(NoticeScreens.Calendar), nameof(NoticeSeverity.Blocked)),
            Make("mail", nameof(NoticeScreens.Mail)),
            Make("everywhere", nameof(NoticeScreens.Everywhere), nameof(NoticeSeverity.Informational)),
        ];

        Assert.Equal("calendar", NoticeRules.Prominent(notices, NoticeScreens.Calendar)?.Id);
        // Not the Blocked one: it belongs to another screen. Never re-ranked by severity here.
        Assert.Equal("mail", NoticeRules.Prominent(notices, NoticeScreens.Mail)?.Id);
        // A notice for every screen is drawn where nothing of the screen's own comes first.
        Assert.Equal("everywhere", NoticeRules.Prominent(notices, NoticeScreens.Contacts)?.Id);
    }

    [Fact]
    public void A_screen_with_nothing_of_its_own_has_no_bar_and_no_more_entry()
    {
        Notice[] notices = [Make("mail", nameof(NoticeScreens.Mail), account: "a")];

        Assert.Null(NoticeRules.Prominent(notices, NoticeScreens.Calendar));
        Assert.Equal(0, NoticeRules.More(notices, NoticeScreens.Calendar));
        Assert.Null(NoticeRules.Prominent([], NoticeScreens.Mail));
        Assert.Equal(0, NoticeRules.More([], NoticeScreens.Mail));
    }

    [Fact]
    public void Settings_draws_the_first_notice_that_belongs_everywhere_in_the_cores_order()
    {
        Notice[] notices =
        [
            Make("mail", nameof(NoticeScreens.Mail), nameof(NoticeSeverity.Blocked)),
            Make("expired", nameof(NoticeScreens.Everywhere), nameof(NoticeSeverity.Blocked), account: "a"),
            Make("unsaved", nameof(NoticeScreens.Everywhere)),
        ];

        // A notice for one screen is the window's, whatever its rank.
        Assert.Equal("expired", NoticeRules.InSettings(notices, accountPage: null)?.Id);
        // Another account's page leaves it in place.
        Assert.Equal("expired", NoticeRules.InSettings(notices, accountPage: "b")?.Id);
        Assert.Null(NoticeRules.InSettings([notices[0]], accountPage: null));
        Assert.Null(NoticeRules.InSettings([], accountPage: null));
    }

    [Fact]
    public void On_an_accounts_page_Settings_leaves_out_what_the_page_lists()
    {
        Notice[] notices =
        [
            Make("expired", nameof(NoticeScreens.Everywhere), nameof(NoticeSeverity.Blocked), account: "a"),
            Make("unsaved", nameof(NoticeScreens.Everywhere)),
        ];

        Assert.Equal("unsaved", NoticeRules.InSettings(notices, accountPage: "a")?.Id);
        Assert.Null(NoticeRules.InSettings([notices[0]], accountPage: "a"));
    }

    [Theory]
    [InlineData(nameof(NoticeAction.OpenAccountSettings), true)]
    [InlineData(nameof(NoticeAction.Review), true)]
    [InlineData(nameof(NoticeAction.Retry), false)]
    [InlineData(nameof(NoticeAction.SignInAgain), false)]
    [InlineData(nameof(NoticeAction.SignInToAllodia), false)]
    [InlineData(nameof(NoticeAction.UseDeviceTimeZone), false)]
    public void Inside_Settings_only_an_action_that_opens_a_dialog_opens_the_accounts_page_instead(string action, bool opens) =>
        Assert.Equal(opens, NoticeRules.OpensAccountPage(Enum.Parse<NoticeAction>(action)));

    [Fact]
    public void More_counts_every_other_notice_in_force_whatever_screen_it_belongs_to()
    {
        Notice[] notices =
        [
            Make("one", nameof(NoticeScreens.Mail)),
            Make("two", nameof(NoticeScreens.Calendar)),
            Make("three", nameof(NoticeScreens.Everywhere)),
        ];

        Assert.Equal(2, NoticeRules.More(notices, NoticeScreens.Mail));
        Assert.Equal(0, NoticeRules.More([notices[0]], NoticeScreens.Mail));
    }

    [Fact]
    public void A_calendar_groups_heading_finds_its_accounts_mark_by_the_groups_account()
    {
        // The calendar pane's group heading carries the mark its account's folder-tree row does
        // (docs/calendar-pane.md rule 7), looked up by CalendarGroup.Account: the id a notice
        // carries, never the address the heading shows.
        var group = new CalendarGroup("acct-1", "eva@example.com", true, []);
        var marks = NoticeRules.Marks([Make("outage", nameof(NoticeScreens.Calendar), account: "acct-1")], Words, count => $"{count} issues");

        Assert.Equal("notice_mark_outage", marks[group.Account].Label);
        Assert.False(marks.ContainsKey(group.Address));
    }
    [Fact]
    public void Each_account_with_a_notice_is_marked_by_its_first_on_one_short_line()
    {
        Notice[] notices =
        [
            Make("expired", nameof(NoticeScreens.Everywhere), nameof(NoticeSeverity.Blocked), account: "a"),
            Make("offline", nameof(NoticeScreens.Everywhere), nameof(NoticeSeverity.Informational)),
            Make("calendar", nameof(NoticeScreens.Calendar), account: "b"),
            Make("outage", nameof(NoticeScreens.Calendar), account: "a"),
        ];

        var marks = NoticeRules.Marks(notices, Words, count => $"{count} issues");

        Assert.Equal(["a", "b"], marks.Keys.Order());
        // Several notices: the first one's glyph, and how many, never one sentence picked from them.
        Assert.Equal(SidebarMarkTone.Blocked, marks["a"].Tone);
        Assert.Equal("2 issues", marks["a"].Label);
        // A screen reader still hears every sentence, in the core's order.
        Assert.Equal("notice_expired:a\nnotice_outage:a", marks["a"].Detail);
        // One notice: its short mark, not its sentence, which repeats the address the row shows.
        Assert.Equal(SidebarMarkTone.Degraded, marks["b"].Tone);
        Assert.Equal("notice_mark_calendar", marks["b"].Label);
        Assert.Equal("notice_calendar:b", marks["b"].Detail);
    }

    [Theory]
    [InlineData(nameof(NoticeSeverity.Blocked), nameof(SidebarMarkTone.Blocked), "\uE783")]
    [InlineData(nameof(NoticeSeverity.Degraded), nameof(SidebarMarkTone.Degraded), "\uE7BA")]
    [InlineData(nameof(NoticeSeverity.Informational), nameof(SidebarMarkTone.Informational), "\uE946")]
    public void A_mark_takes_its_glyph_from_its_severity(string severity, string tone, string glyph)
    {
        Assert.Equal(Enum.Parse<SidebarMarkTone>(tone), NoticeRules.ToneOf(Enum.Parse<NoticeSeverity>(severity)));
        Assert.Equal(glyph, SidebarMark.GlyphFor(Enum.Parse<SidebarMarkTone>(tone)));
    }

    [Fact]
    public void A_notice_is_announced_once_when_its_id_first_appears()
    {
        var announcements = new NoticeAnnouncements();
        var first = Make("first", nameof(NoticeScreens.Mail));
        var second = Make("second", nameof(NoticeScreens.Mail));

        Assert.Equal(["first"], announcements.Arrived([first]).Select(notice => notice.Id));
        // A redraw of the same notice, even one whose remedy has since failed, says nothing.
        Assert.Empty(announcements.Arrived([first with { RemedyFailed = true }]));
        Assert.Equal(["second"], announcements.Arrived([first, second]).Select(notice => notice.Id));
        // One that went and came back is raised again.
        Assert.Empty(announcements.Arrived([second]));
        Assert.Equal(["first"], announcements.Arrived([first, second]).Select(notice => notice.Id));
    }

    [Fact]
    public void A_retry_is_the_cores_to_run_and_to_judge()
    {
        var notice = Make("unreachable", nameof(NoticeScreens.Mail), account: "a");

        // The core refreshes the notice's screen itself and marks the notice when that dial ends
        // with it still standing (docs/notices.md rules 7 and 10), so the client sends only this.
        var sent = Assert.IsType<NoticeIntent.Retry>(NoticeRules.CoreRemedy(notice, notice.Action!.Value));
        Assert.Equal(notice.Id, sent.Id);
    }

    [Fact]
    public void A_sign_in_that_is_not_saved_stands_everywhere_and_its_retry_is_the_cores()
    {
        var notice = Make(
            "sign_in_not_saved", nameof(NoticeScreens.Everywhere), account: "alice@example.org",
            kind: new NoticeKind.SignInNotSaved("alice@example.org"));

        Assert.Equal(notice.Id, NoticeRules.Prominent([notice], NoticeScreens.Calendar)?.Id);
        Assert.Equal(notice.Id, NoticeRules.InSettings([notice], accountPage: null)?.Id);
        var sent = Assert.IsType<NoticeIntent.Retry>(NoticeRules.CoreRemedy(notice, notice.Action!.Value));
        Assert.Equal(notice.Id, sent.Id);
        // The bar holds the button while the store is asked, so the change has to redraw it.
        Assert.NotEqual(
            NoticeRules.Fingerprint([notice]), NoticeRules.Fingerprint([notice with { Running = true }]));
    }

    [Theory]
    [InlineData(nameof(NoticeAction.SignInAgain))]
    [InlineData(nameof(NoticeAction.OpenAccountSettings))]
    [InlineData(nameof(NoticeAction.SignInToAllodia))]
    [InlineData(nameof(NoticeAction.Review))]
    [InlineData(nameof(NoticeAction.ConnectZoom))]
    public void Every_other_action_is_a_flow_the_client_runs(string action)
    {
        var flow = Enum.Parse<NoticeAction>(action);
        var notice = Make("other", nameof(NoticeScreens.Mail), account: "a") with { Action = flow };

        Assert.Null(NoticeRules.CoreRemedy(notice, flow));
        Assert.Null(NoticeRules.Answer(notice, flow, Subject));
    }

    private static string Subject(InvitationResponse response, string summary) => $"{response}: {summary}";

    private static Notice Question(NoticeKind kind, NoticeAction first, NoticeAction second) =>
        Make("question", nameof(NoticeScreens.Everywhere), account: "a", kind: kind) with
        {
            Action = first,
            ActionLabel = new NoticeText("first", []),
            SecondAction = second,
            SecondActionLabel = new NoticeText("second", []),
        };

    [Fact]
    public void Each_answer_sends_the_intent_the_client_already_had_for_it()
    {
        var copy = Question(new NoticeKind.SentNotFiled("Quarterly figures"), NoticeAction.FileSentCopy, NoticeAction.LeaveSentCopy);
        Assert.IsType<Intent.RetryUnfiledCopy>(NoticeRules.Answer(copy, NoticeAction.FileSentCopy, Subject));
        Assert.IsType<Intent.DismissUnfiledCopy>(NoticeRules.Answer(copy, NoticeAction.LeaveSentCopy, Subject));

        var zone = Question(new NoticeKind.TimeZoneChanged("Europe/Lisbon"), NoticeAction.UseDeviceTimeZone, NoticeAction.KeepTimeZone);
        Assert.IsType<Intent.AcceptTimeZoneChange>(NoticeRules.Answer(zone, NoticeAction.UseDeviceTimeZone, Subject));
        Assert.IsType<Intent.DismissTimeZoneChange>(NoticeRules.Answer(zone, NoticeAction.KeepTimeZone, Subject));

        var on = Make("on", nameof(NoticeScreens.Mail), account: "acct", kind: new NoticeKind.AutomaticRepliesOn()) with
        {
            Action = NoticeAction.TurnOffAutomaticReplies,
        };
        Assert.Equal(
            new Intent.AutomaticReplies(new AutomaticRepliesIntent.TurnOff("acct")),
            NoticeRules.Answer(on, NoticeAction.TurnOffAutomaticReplies, Subject));
    }

    [Fact]
    public void Sending_the_reply_carries_the_subject_composed_from_the_answer_and_the_meeting()
    {
        var reply = Question(
            new NoticeKind.ReplyNotDelivered("Board meeting", "chair@example.org", InvitationResponse.Decline),
            NoticeAction.SendReply, NoticeAction.DontSendReply);

        var send = Assert.IsType<Intent.AnswerReplyPrompt>(NoticeRules.Answer(reply, NoticeAction.SendReply, Subject));
        Assert.True(send.Send);
        // The tick is gone: a standing answer is the account page's setting now, never this one's.
        Assert.False(send.Remember);
        Assert.Equal("Decline: Board meeting", send.ReplySubject);

        var dont = Assert.IsType<Intent.AnswerReplyPrompt>(NoticeRules.Answer(reply, NoticeAction.DontSendReply, Subject));
        Assert.False(dont.Send);
        Assert.False(dont.Remember);
        Assert.Null(dont.ReplySubject);
    }

    [Fact]
    public void Only_a_question_offers_a_second_button()
    {
        var zone = Question(new NoticeKind.TimeZoneChanged("Europe/Lisbon"), NoticeAction.UseDeviceTimeZone, NoticeAction.KeepTimeZone);
        Assert.True(NoticeRules.OffersSecond(zone));
        Assert.False(NoticeRules.OffersSecond(zone with { SecondActionLabel = null }), "the core sends both or neither");
        Assert.False(NoticeRules.OffersSecond(Make("retry", nameof(NoticeScreens.Mail))));
    }

    [Fact]
    public void Only_a_notice_with_an_action_offers_a_button()
    {
        Assert.True(NoticeRules.Offers(Make("retry", nameof(NoticeScreens.Mail))));
        Assert.False(NoticeRules.Offers(Make("none", nameof(NoticeScreens.Mail), action: false)));
    }

    [Fact]
    public void The_connection_status_names_the_unreachable_accounts_only_while_the_device_is_online()
    {
        var offline = Make("offline", nameof(NoticeScreens.Everywhere), kind: new NoticeKind.Offline());
        Notice[] online =
        [
            Make("b-unreachable", nameof(NoticeScreens.Mail), account: "b"),
            Make("a-expired", nameof(NoticeScreens.Everywhere), account: "a", kind: new NoticeKind.SignInExpired()),
            Make("a-unreachable", nameof(NoticeScreens.Mail), account: "a"),
        ];

        Assert.False(NoticeRules.Offline(online));
        // In the core's order; an expired sign-in is its own notice, not an outage.
        Assert.Equal(["b", "a"], NoticeRules.Unreachable(online));
        // Offline, the device is the fault, so no account is named.
        Assert.True(NoticeRules.Offline([offline, .. online]));
        Assert.Empty(NoticeRules.Unreachable([offline, .. online]));
    }

    [Fact]
    public void The_fingerprint_moves_with_what_a_notice_says_and_not_otherwise()
    {
        var notice = Make("a", nameof(NoticeScreens.Mail), account: "a");
        var drawn = NoticeRules.Fingerprint([notice]);

        Assert.Equal(drawn, NoticeRules.Fingerprint([Make("a", nameof(NoticeScreens.Mail), account: "a")]));
        Assert.NotEqual(drawn, NoticeRules.Fingerprint([notice with { RemedyFailed = true }]));
        // An answer starting or ending holds and frees the buttons, so it redraws.
        Assert.NotEqual(drawn, NoticeRules.Fingerprint([notice with { Running = true }]));
        Assert.NotEqual(drawn, NoticeRules.Fingerprint([notice with { SecondAction = NoticeAction.KeepTimeZone }]));
        Assert.NotEqual(drawn, NoticeRules.Fingerprint([notice with { Action = NoticeAction.OpenAccountSettings }]));
        Assert.NotEqual(drawn, NoticeRules.Fingerprint([notice with { Title = new NoticeText("notice_other", []) }]));
        Assert.NotEqual(drawn, NoticeRules.Fingerprint([]));
    }
}
