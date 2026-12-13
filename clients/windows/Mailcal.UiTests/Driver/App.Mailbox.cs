// The mailbox moves every suite shares: the rows, a row by its title, the windows beside the mailbox,
// putting the composer away, and getting back to the state a case starts from.

using System.Drawing;
using System.Runtime.InteropServices;

namespace Allodia.Mailcal.UiTests.Driver;

internal sealed partial class App
{
    internal static readonly TimeSpan Patience = TimeSpan.FromSeconds(30);

    /// <summary>The mailbox window: the one the app opened first.</summary>
    internal AppWindow Mailbox => Agent.Windows().First(w => w.Kind == "MainWindow");

    /// <summary>Every window but the mailbox.</summary>
    internal IReadOnlyList<AppWindow> ExtraWindows() => Agent.Windows().Where(w => w.Kind != "MainWindow").ToList();

    /// <summary>The message rows, and only those: a bare ListItem sweep also finds the sidebar's.</summary>
    internal IReadOnlyList<Element> Rows() =>
        Agent.FindAll(new Filter { Type = "ListItem", Under = RowsList() });

    /// <summary>The message list, the mail put back in place of the calendar or contacts first when
    /// a case before this one left either on screen.</summary>
    internal Element RowsList()
    {
        var list = Filter.ById("RowsList") with { Window = Mailbox.Hwnd };
        if (Agent.Find(list) is { } shown)
        {
            return shown;
        }
        // Through All Accounts' Inbox, which every store with an account draws. On the first-run form
        // there is none, and no list to go back to.
        if (UnifiedInboxRow() is { } inbox)
        {
            Agent.Invoke(inbox);
            Agent.Wait(list, Patience);
            Agent.Settle();
        }
        return Agent.Find(list) ?? throw new InvalidOperationException("the message list (#RowsList) is not on screen");
    }

    /// <summary>
    /// Mail back on screen when the calendar is showing: its pane stands in the folder tree's
    /// place, and the Mail destination returns to the list as it was left. Contacts keeps the tree,
    /// so nothing is done there.
    /// </summary>
    internal void ShowMail()
    {
        var pane = Filter.ById("CalendarPaneMonthTitle") with { Window = Mailbox.Hwnd };
        if (Agent.Find(pane) is null)
        {
            return;
        }
        Agent.Invoke(Agent.Find(Filter.ById("NavMail") with { Window = Mailbox.Hwnd })
            ?? throw new InvalidOperationException("the calendar is showing and there is no Mail destination beside it"));
        Agent.WaitGone(pane, Patience);
        Agent.Settle();
    }

    /// <summary>All Accounts' Inbox row, its group opened first in case it was left shut; null where
    /// the pane draws no such row.</summary>
    internal Element? UnifiedInboxRow()
    {
        ShowMail();
        if (Agent.Find(Filter.Named(Catalog.English("sidebar_all_accounts"), "ListItem") with { Window = Mailbox.Hwnd }) is not { } all)
        {
            return null;
        }
        Agent.Expand(all);
        return Agent.Wait(Filter.Named(Catalog.English("folder_inbox"), "ListItem") with { Under = all }, TimeSpan.FromSeconds(10));
    }

    /// <summary>What a folder-pane row says about its own unread mail, in any catalog language: ""
    /// when it draws no count. Off the row's own subtree: an account or group row holds its folder
    /// rows, and their counts are not its own.</summary>
    internal string PaneUnread(Element row)
    {
        var nested = Agent.FindAll(new Filter { Type = "ListItem", Under = row })
            .SelectMany(item => Agent.FindAll(new Filter { Under = item }).Prepend(item))
            .Select(e => e.Handle).ToHashSet();
        return string.Concat(Agent.FindAll(new Filter { Under = row })
            .Where(e => !nested.Contains(e.Handle))
            .Select(e => e.Name)
            .Where(name => UnreadSentences.Value.Any(sentence => sentence.IsMatch(name))));
    }

    private static readonly Lazy<List<System.Text.RegularExpressions.Regex>> UnreadSentences = new(() =>
        Catalog.Everywhere("a11y_unread_count").Concat(Catalog.Everywhere("a11y_unread_count_one"))
            .Select(pattern => new System.Text.RegularExpressions.Regex("^" + System.Text.RegularExpressions.Regex.Escape(pattern).Replace(@"\{count}", @"\d+") + "$"))
            .ToList());

    /// <summary>The row holding a text containing <paramref name="title"/>, scrolled into view because
    /// a row below the fold can be found but not pressed; throws naming what the list holds.</summary>
    internal Element RowTitled(string title)
    {
        var list = RowsList();
        var filter = new Filter { Type = "ListItem", Under = list, Has = new Filter { TextLike = title } };
        // The list is virtualised: a row far from the view has not been built, so it is looked for
        // down the list, a quarter at a time.
        var row = Agent.Find(filter);
        for (var percent = 0; row is null && percent <= 100; percent += 25)
        {
            Agent.ScrollTo(list, percent);
            Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
            row = Agent.Find(filter);
        }
        if (row is null)
        {
            throw new InvalidOperationException($"no message row matching '{title}'. The list holds: {string.Join(" | ", Rows().Select(r => r.Name))}");
        }
        // The list scrolls with an animation, so the row is drawn a moment after the request.
        Agent.ScrollIntoView(row);
        Element? drawn = null;
        Eventually(() => (drawn = Agent.Find(filter)) is { Rendered: true }, TimeSpan.FromSeconds(3));
        return drawn is null ? row : Steady(drawn);
    }

    /// <summary>
    /// Opens one of alice's folders, by the row the pane draws for it under the account, and waits
    /// until the list is that folder's, with rows or its empty panel drawn: Drafts is empty whenever
    /// the suite has tidied up after itself. Until the header names the folder, the rows on screen
    /// are still the last folder's, and a press meant for the new one lands on one of those.
    /// </summary>
    internal void OpenFolder(string folder)
    {
        ShowMail();
        var account = Agent.Find(Filter.Named(Harness.Alice, "ListItem") with { Window = Mailbox.Hwnd })
            ?? throw new InvalidOperationException($"the pane has no row for {Harness.Alice}");
        // A launch lists the account before its folders arrive from the server.
        Agent.Expand(account);
        var row = Agent.Wait(Filter.Named(folder, "ListItem") with { Under = account }, Patience)
            ?? throw new InvalidOperationException($"{Harness.Alice} shows no {folder} row; is its tree open?");
        Agent.Invoke(row);
        if (Agent.Wait(Filter.ById("MailboxHeader") with { Name = folder }, TimeSpan.FromSeconds(10)) is null)
        {
            throw new InvalidOperationException($"the list never became {folder}'s");
        }
        bool Drawn() => Agent.Find(Filter.ById("EmptyMailboxText") with { OnScreen = true }) is not null
            || (Agent.Find(Filter.ById("RowsList")) is { } list && Agent.Find(new Filter { Type = "ListItem", Under = list }) is not null);
        if (!Eventually(Drawn, TimeSpan.FromSeconds(40)))
        {
            throw new InvalidOperationException($"{folder} drew neither rows nor its empty panel within 40 s");
        }
        Agent.Settle();
    }

    /// <summary>The message titled <paramref name="subject"/> open in the reading pane: its row
    /// pressed, and the pane's subject read back, which is the evidence the open finished. One open
    /// already is left alone.</summary>
    /// <remarks>
    /// A press on a row within the desktop's double-click time of the last press on it is that
    /// double-click's second half, and the list opens nothing for it (MailListView.ReadingWindows.cs).
    /// The case before may have pressed this row a moment ago, so a press that opened nothing is
    /// made once more, past that time, which is a first click again.
    /// </remarks>
    internal void OpenMessage(string subject)
    {
        bool Showing() => Agent.Find(Filter.ById("ReadingSubject") with { Window = Mailbox.Hwnd })?.Name == subject;
        var heading = Filter.ById("ReadingSubject") with { Window = Mailbox.Hwnd, OnScreen = true };
        if (Agent.Find(heading)?.Name == subject)
        {
            return;
        }
        Agent.Invoke(RowTitled(subject));
        if (!Eventually(Showing, Input.DoubleClickTime + TimeSpan.FromMilliseconds(250)))
        {
            Agent.Invoke(RowTitled(subject));
        }
        if (!Eventually(Showing, Patience))
        {
            throw new InvalidOperationException($"the reading pane never showed '{subject}'");
        }
    }

    /// <summary>
    /// Clicks the row titled <paramref name="title"/> with the pointer, once or as a double-click,
    /// with the mailbox in front: a press goes to whatever is under the pointer. Then waits for the
    /// windows to settle, because a double-click opens its window on the second press and the pane
    /// is put back after the trailing click.
    /// </summary>
    internal void RowClicks(string title, int times = 1)
    {
        ShowMailbox();
        Input.Click(RowTitled(title), times);
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(300), floor: TimeSpan.FromMilliseconds(500), cap: TimeSpan.FromSeconds(3));
    }

    /// <summary>
    /// Clicks <paramref name="field"/> and types <paramref name="text"/> into it with real
    /// keystrokes, and returns once the field holds what was typed. A WinUI text box reports the
    /// keyboard before Windows' text input has attached to it, and characters arriving in between
    /// are dropped without a trace, so typing waits a moment past the focus and, if the field still
    /// came up short, empties it and types once more. It empties it only once the app has gone
    /// quiet: on a slow runner the first attempt's last keys can still be on their way, and land
    /// after the field was emptied, ahead of the second attempt.
    /// </summary>
    internal void TypeInto(Element field, string text)
    {
        ClickToType(field);
        if (text.Length == 0)
        {
            return;
        }
        bool Holds() => Eventually(() => Agent.Read(field).Value == text, TimeSpan.FromSeconds(3));
        Input.Type(text);
        if (Holds())
        {
            return;
        }
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(300), floor: TimeSpan.FromMilliseconds(300), cap: TimeSpan.FromSeconds(5));
        Agent.SetText(field, "");
        Input.Type(text);
        if (!Holds())
        {
            throw new InvalidOperationException($"#{field.Id} never held what was typed into it ('{Agent.Read(field).Value}')");
        }
    }

    /// <summary>
    /// Clicks <paramref name="field"/> and returns once it can take characters: past its focus and a
    /// moment more, for the reason <see cref="TypeInto"/> gives. For keys whose effect is the
    /// field's own business, such as a comma that finishes an address, where what the field holds
    /// afterwards is what the case asserts.
    /// </summary>
    /// <remarks>
    /// Windows names a window the foreground one before the app has handled its activation, and the
    /// activation then gives the focus back to whatever last held it in that window, over a click
    /// that landed in between. So the click waits for the app to go quiet once its window is in
    /// front, and a click the activation overrode is made once more.
    /// </remarks>
    internal void ClickToType(Element field)
    {
        var steady = Steady(field);
        if (!FocusedByClick(steady, TimeSpan.FromSeconds(1)) && !FocusedByClick(steady, TimeSpan.FromSeconds(5)))
        {
            throw new InvalidOperationException($"#{field.Id} did not take the keyboard when clicked");
        }
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(200), floor: TimeSpan.FromMilliseconds(300), cap: TimeSpan.FromSeconds(1));
    }

    /// <summary>
    /// <paramref name="element"/> once it has stopped moving: a scroll is animated, and a press aimed
    /// at a rectangle read mid-scroll lands where the element was. Two reads 100 ms apart that agree.
    /// </summary>
    private bool FocusedByClick(Element field, TimeSpan patience)
    {
        Input.BringToFront(field.Window);
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(150), floor: TimeSpan.FromMilliseconds(200), cap: TimeSpan.FromSeconds(1));
        Input.Click(field);
        return Eventually(() => Agent.Read(field).Focused, patience);
    }

    internal Element Steady(Element element)
    {
        var last = Agent.Read(element).Element;
        Eventually(() =>
        {
            Thread.Sleep(100);
            var now = Agent.Read(element).Element;
            var still = now.X == last.X && now.Y == last.Y && now.Width == last.Width && now.Height == last.Height;
            last = now;
            return still;
        }, TimeSpan.FromSeconds(3));
        return last;
    }

    /// <summary>
    /// The item in <paramref name="subject"/>'s row menu labelled with the catalog's
    /// <paramref name="key"/>, in whatever language the app came up in, or null when the menu does
    /// not offer it. A real right-click: the flyout is declared on the row template, which a keyboard
    /// shortcut sent to the focused container never reaches. Leaves the menu open.
    /// </summary>
    internal Element? RowMenuItem(string subject, string key)
    {
        ShowMailbox();
        Input.Click(RowTitled(subject), right: true);
        var labels = Catalog.Everywhere(key);
        Element? item = null;
        Eventually(
            () => (item = Agent.FindAll(new Filter { Type = "MenuItem", Window = Mailbox.Hwnd })
                .FirstOrDefault(m => labels.Contains(m.Name))) is not null,
            TimeSpan.FromSeconds(10));
        return item;
    }

    /// <summary>The window titled <paramref name="title"/>, waited for.</summary>
    internal AppWindow WaitWindow(string title, int timeoutSec = 20)
    {
        AppWindow? found = null;
        if (!Eventually(() => (found = Agent.Windows().FirstOrDefault(w => w.Title == title)) is not null, TimeSpan.FromSeconds(timeoutSec)))
        {
            throw new InvalidOperationException($"no window titled '{title}' within {timeoutSec} s; open windows: {string.Join(" | ", Agent.Windows().Select(w => w.Title))}");
        }
        return found!;
    }

    /// <summary>Raises the mailbox the way a person does, by pressing its title: a window the app
    /// has just opened stays in front until the reader asks for the mailbox.</summary>
    internal void ShowMailbox()
    {
        var title = Agent.Find(Filter.ById("PART_TitleText") with { Window = Mailbox.Hwnd })
            ?? throw new InvalidOperationException("the mailbox's title bar shows no title");
        Input.Click(title);
        Agent.Settle();
    }

    /// <summary>Closes every window but the mailbox, and waits until they are gone. An event
    /// editor goes first, answering Discard when it asks.</summary>
    internal void CloseExtraWindows()
    {
        CloseEventEditors();
        foreach (var window in ExtraWindows())
        {
            SendMessage((nint)window.Hwnd, WmClose, 0, 0);
        }
        if (!Eventually(() => ExtraWindows().Count == 0, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException($"windows would not close: {string.Join(" | ", ExtraWindows().Select(w => w.Title))}");
        }
    }

    /// <summary>Closes <paramref name="window"/>, as its close button does, and waits until it is gone.</summary>
    internal void CloseWindow(AppWindow window)
    {
        SendMessage((nint)window.Hwnd, WmClose, 0, 0);
        if (!Eventually(() => Agent.Windows().All(w => w.Hwnd != window.Hwnd), TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException($"the window '{window.Title}' would not close");
        }
    }

    /// <summary>
    /// Throws the open composer away by its Discard, answering "Discard draft?" when it asks, and
    /// waits until it is gone. Returns whether it asked; false, doing nothing, with no composer open.
    /// </summary>
    internal bool CloseComposer()
    {
        if (Agent.Find(Filter.ById("DiscardButton", "Button")) is not { } discard)
        {
            return false;
        }
        Agent.Invoke(discard);
        // The question's primary button is Discard (ComposerView.Drafts.cs).
        var confirm = DiscardQuestion();
        if (confirm is not null)
        {
            Agent.Invoke(confirm);
        }
        if (!Agent.WaitGone(Filter.ById("SendButton"), TimeSpan.FromSeconds(15)))
        {
            throw new InvalidOperationException("the composer is still open 15 s after its Discard was pressed");
        }
        return confirm is not null;
    }

    /// <summary>
    /// The primary button of "Discard draft?" once it is up, or null once the composer has gone
    /// without asking. The question is raised after the press that leads to it returns, and only
    /// when there is something to lose, so the wait is for whichever comes first. A fixed wait misses
    /// a question that arrives late, as it does on an app launched a moment ago.
    /// </summary>
    internal Element? DiscardQuestion()
    {
        Element? question = null;
        Eventually(() => (question = Agent.Find(Filter.ById("PrimaryButton", "Button"))) is not null
            || Agent.Find(Filter.ById("SendButton")) is null, TimeSpan.FromSeconds(15));
        return question;
    }

    /// <summary>Puts away what the last case left: its windows, its composer, a dialog over the list.</summary>
    internal void Reset()
    {
        CloseExtraWindows();
        CloseComposer();
        if (Agent.Find(Filter.ById("CancelButton", "Button") with { OnScreen = true }) is { } cancel)
        {
            Agent.Invoke(cancel);
            Agent.Settle();
        }
        CloseRecentSearches();
        // Waited out, not pressed and left: a press made while a dialog's dimming layer is still
        // closing opens nothing.
        CloseDialogs();
    }

    /// <summary>Puts away the recent searches under the search field, as moving the focus out of
    /// the field does: an emptied field with the focus offers them (docs/search.md, rule 11).</summary>
    private void CloseRecentSearches()
    {
        var list = Filter.ById("SuggestionsPopup", "Window") with { Window = Mailbox.Hwnd, OnScreen = true };
        if (Agent.Find(list) is null)
        {
            return;
        }
        Agent.Focus(RowsList());
        Agent.WaitGone(list, TimeSpan.FromSeconds(5));
    }

    /// <summary>The screen pixels under <paramref name="element"/>, read with its window in front:
    /// they come off the composited desktop, so anything lying over it would be read instead.</summary>
    internal static Bitmap Pixels(Element element) =>
        Pixels(element.Window, new Rectangle((int)element.X, (int)element.Y, (int)element.Width, (int)element.Height));

    /// <summary>The screen pixels in <paramref name="area"/>, in physical pixels, read with
    /// <paramref name="window"/> in front.</summary>
    internal static Bitmap Pixels(long window, Rectangle area)
    {
        Input.BringToFront(window);
        var bitmap = new Bitmap(area.Width, area.Height);
        using var graphics = Graphics.FromImage(bitmap);
        graphics.CopyFromScreen(area.X, area.Y, 0, 0, bitmap.Size);
        return bitmap;
    }

    /// <summary>The median luminance of an empty band of <paramref name="window"/>'s caption, right of
    /// the title and left of the caption buttons: the one surface that spans the app's whole theme
    /// and carries no text there.</summary>
    internal static double CaptionLuminance(long window)
    {
        var bounds = Desktop.Bounds(window);
        return Luminance(window, new Rectangle(bounds.X + (int)(bounds.Width * 0.55), bounds.Y + 12, 120, 8)).Median;
    }

    /// <summary>The median, darkest and lightest luminance (0 to 255, Rec. 601, as an eye weights
    /// it) of the screen pixels in <paramref name="area"/>, read with <paramref name="window"/> in front.</summary>
    internal static (double Median, double Darkest, double Lightest) Luminance(long window, Rectangle area)
    {
        using var pixels = Pixels(window, area);
        var values = new List<double>(area.Width * area.Height);
        for (var x = 0; x < pixels.Width; x++)
        {
            for (var y = 0; y < pixels.Height; y++)
            {
                var c = pixels.GetPixel(x, y);
                values.Add((0.299 * c.R) + (0.587 * c.G) + (0.114 * c.B));
            }
        }
        values.Sort();
        return (values[values.Count / 2], values[0], values[^1]);
    }

    private const uint WmClose = 0x0010;

    [DllImport("user32.dll")] private static extern nint SendMessage(nint hwnd, uint message, nint wParam, nint lParam);
}
