// Which of the core's notices this client draws where (docs/notices.md): the one prominent on the
// screen on show, how many more stand behind it, and the mark each account's row carries. The core
// has already ranked them, so every rule here keeps its order and decides nothing about rank.
//
// WinUI-free and L10n-free, so Mailcal.Tests links it: the words arrive as a parameter.

using Allodia.Mailcal.ViewModels;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal static class NoticeRules
{
    /// <summary>The screens a notice can name, for the shell's destination.</summary>
    internal static NoticeScreens ScreenOf(AppDestination destination) => destination switch
    {
        AppDestination.Calendar => NoticeScreens.Calendar,
        AppDestination.Contacts => NoticeScreens.Contacts,
        _ => NoticeScreens.Mail,
    };

    /// <summary>Whether <paramref name="notice"/> is drawn on <paramref name="screen"/>.</summary>
    internal static bool Belongs(Notice notice, NoticeScreens screen) =>
        notice.Screens == NoticeScreens.Everywhere || notice.Screens == screen;

    /// <summary>The notice drawn in the bar on <paramref name="screen"/>: the first, in the core's
    /// order, that belongs there (rule 2). None when nothing does.</summary>
    internal static Notice? Prominent(IReadOnlyList<Notice> notices, NoticeScreens screen) =>
        notices.FirstOrDefault(notice => Belongs(notice, screen));

    /// <summary>The notice drawn at the top of Settings (rule 2): the first, in the core's order,
    /// whose screens are everywhere, leaving out one about the account whose page is open
    /// (<paramref name="accountPage"/>), because the page lists it. None when nothing is.</summary>
    internal static Notice? InSettings(IReadOnlyList<Notice> notices, string? accountPage) =>
        notices.FirstOrDefault(notice => notice.Screens == NoticeScreens.Everywhere
            && (accountPage is null || notice.Account != accountPage));

    /// <summary>Whether an action is met by an account's page in Settings: from inside Settings it
    /// opens that page, because a second dialog cannot open over the first.</summary>
    internal static bool OpensAccountPage(NoticeAction action) =>
        action is NoticeAction.OpenAccountSettings or NoticeAction.Review;

    /// <summary>How many notices besides the bar's are in force, which the bar's "more" entry
    /// counts. None while the screen has no bar: an account's notices are on its row then.</summary>
    internal static int More(IReadOnlyList<Notice> notices, NoticeScreens screen) =>
        Prominent(notices, screen) is null ? 0 : notices.Count - 1;

    /// <summary>
    /// The mark each account with a notice carries in the folder pane (rule 6): the glyph of its
    /// first notice, which the core ranked most severe, and one short line beside it, that
    /// notice's mark, or how many there are when there are several (<paramref name="count"/>).
    /// Every one of the account's sentences, in order, is the detail a screen reader hears.
    /// </summary>
    internal static IReadOnlyDictionary<string, SidebarMark> Marks(
        IReadOnlyList<Notice> notices, Func<NoticeText, string> words, Func<int, string> count)
    {
        var marks = new Dictionary<string, SidebarMark>();
        foreach (var group in notices.Where(notice => notice.Account is not null).GroupBy(notice => notice.Account!))
        {
            var all = group.ToList();
            var first = all[0];
            marks[group.Key] = new SidebarMark(
                ToneOf(first.Severity),
                all.Count > 1 ? count(all.Count) : words(first.Mark ?? first.Title),
                string.Join("\n", all.Select(notice => words(notice.Title))));
        }
        return marks;
    }

    /// <summary>The pane's mirror of a severity, which a public view model can carry.</summary>
    internal static SidebarMarkTone ToneOf(NoticeSeverity severity) => severity switch
    {
        NoticeSeverity.Blocked => SidebarMarkTone.Blocked,
        NoticeSeverity.Degraded => SidebarMarkTone.Degraded,
        _ => SidebarMarkTone.Informational,
    };

    /// <summary>
    /// What the core runs for a notice's action, or null for a flow this client runs itself. A
    /// Retry is the core's: it runs the notice's remedy again (a dial of the account, or the
    /// preferences save that failed) and marks the notice when that ends with the notice still
    /// standing, which only it can tell (rules 7 and 10). So the client never reports a Retry as
    /// failed.
    /// </summary>
    internal static NoticeIntent? CoreRemedy(Notice notice, NoticeAction action) =>
        action == NoticeAction.Retry ? new NoticeIntent.Retry(notice.Id) : null;

    /// <summary>
    /// The intent one of a question's answers sends (rule 8), each one this client already had
    /// before the question was a notice, or null for an action that is not an answer. A reply's
    /// subject is composed by <paramref name="replySubject"/> from the answer given and the
    /// meeting, exactly as the answer's own email is: the core carries no locale.
    /// </summary>
    internal static Intent? Answer(
        Notice notice, NoticeAction action, Func<InvitationResponse, string, string> replySubject) => action switch
    {
        NoticeAction.FileSentCopy => new Intent.RetryUnfiledCopy(),
        NoticeAction.LeaveSentCopy => new Intent.DismissUnfiledCopy(),
        NoticeAction.SendReply when notice.Kind is NoticeKind.ReplyNotDelivered reply =>
            new Intent.AnswerReplyPrompt(true, false, replySubject(reply.Response, reply.Summary)),
        NoticeAction.DontSendReply => new Intent.AnswerReplyPrompt(false, false, null),
        NoticeAction.UseDeviceTimeZone => new Intent.AcceptTimeZoneChange(),
        NoticeAction.KeepTimeZone => new Intent.DismissTimeZoneChange(),
        NoticeAction.TurnOffAutomaticReplies when notice.Account is { } account =>
            new Intent.AutomaticReplies(new AutomaticRepliesIntent.TurnOff(account)),
        _ => null,
    };

    /// <summary>Whether a notice has something to run, which only an action label can say: the
    /// core sends both or neither.</summary>
    internal static bool Offers(Notice notice) => notice.Action is not null && notice.ActionLabel is not null;

    /// <summary>Whether a notice is a question with a second answer beside its first (rule 8), the
    /// lesser of the two buttons.</summary>
    internal static bool OffersSecond(Notice notice) =>
        Offers(notice) && notice.SecondAction is not null && notice.SecondActionLabel is not null;

    /// <summary>Whether the device has no network, which the folder pane's connection status
    /// says.</summary>
    internal static bool Offline(IReadOnlyList<Notice> notices) =>
        notices.Any(notice => notice.Kind is NoticeKind.Offline);

    /// <summary>The accounts that cannot reach their server while the device is online, in the
    /// core's order, which the folder pane's connection status names. None while offline: the
    /// device is the fault then.</summary>
    internal static IReadOnlyList<string> Unreachable(IReadOnlyList<Notice> notices) =>
        Offline(notices) ? [] : AccountsOf<NoticeKind.Unreachable>(notices);

    private static List<string> AccountsOf<TKind>(IReadOnlyList<Notice> notices)
        where TKind : NoticeKind =>
        notices.Where(notice => notice.Kind is TKind && notice.Account is not null)
            .Select(notice => notice.Account!)
            .Distinct()
            .ToList();

    /// <summary>What two snapshots differ in for a reader of them, so a signal that changed
    /// nothing redraws nothing.</summary>
    internal static string Fingerprint(IEnumerable<Notice> notices) =>
        string.Join("|", notices.Select(notice =>
            $"{notice.Id}:{notice.RemedyFailed}:{notice.Running}:{notice.Action}:{notice.SecondAction}:{Text(notice.Title)}:{Text(notice.Detail)}"));

    private static string Text(NoticeText? text) => text is null
        ? string.Empty
        : text.Key + "(" + string.Join(",", text.Args.OrderBy(arg => arg.Key, StringComparer.Ordinal)
            .Select(arg => arg.Key + "=" + arg.Value)) + ")";
}

/// <summary>
/// Which notices are new since the last snapshot, so each is announced to assistive technology
/// once, when its id first appears (rule 12), and never again on a redraw.
/// </summary>
internal sealed class NoticeAnnouncements
{
    private HashSet<string> _inForce = [];

    /// <summary>The notices in <paramref name="notices"/> that were not in force last time. A
    /// notice that goes and comes back is new again.</summary>
    internal IReadOnlyList<Notice> Arrived(IReadOnlyList<Notice> notices)
    {
        var arrived = notices.Where(notice => !_inForce.Contains(notice.Id)).ToList();
        _inForce = notices.Select(notice => notice.Id).ToHashSet();
        return arrived;
    }
}
