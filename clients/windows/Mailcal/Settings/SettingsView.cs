// The unified Settings view, the Windows twin of macOS's SettingsView and Android's
// SettingsScreen, hosted by SettingsWindow. A categorised editor (a navigation pane of General /
// Reading / Composing / Accounts / Advanced beside a page) that consolidates settings which used to
// be scattered across the toolbars and the calendar header: language, time zone, conversation
// grouping, the default quote style, per-account fetch depth + sync behaviour, and the
// destructive database reset. Built imperatively in code-behind (no XAML data-binding) so the
// control tree is deterministic; state lives in Rust (the snapshot the model projects) and each
// change forwards to the core, which re-signals the settings surface. The one host-owned
// setting is the UI language, which needs a restart to re-resolve already-loaded x:Bind text.

using System;
using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

/// <summary>The categorised app-settings editor a <see cref="SettingsWindow"/> shows.</summary>
public sealed partial class SettingsView : UserControl
{
    private readonly MailboxModel _model;

    // The panels below are built once and never rebuilt, and this view is where the
    // appearance is picked, so their colours are handed out as brushes that follow the
    // theme rather than read once (ThemePalette.cs).
    private readonly ThemeBrushes _brushes;

    // The navigation pane and the detail panel its selection fills. The detail is rebuilt per
    // category (and, within Accounts, after a strategy/folder change) so it always mirrors the
    // core.
    private readonly NavigationView _nav = NewNavigation();
    private readonly StackPanel _detail = new() { Spacing = 16 };

    // Guards the programmatic IsChecked / SelectedItem / SelectedIndex assignments during a
    // (re)build from firing the change handlers (which would re-enter the build), the same
    // pattern the mail list's mode toggle and the old sync dialog used.
    private bool _rebuilding;

    // The question open over this window, if any (ConfirmDialog).
    private readonly QuestionHost _questions;

    // The language restart hint, revealed once the user changes the UI language (already-loaded
    // text only re-resolves on the next launch). Held so a rebuild of the General panel can keep
    // it open if the user already switched.
    private bool _languageChanged;

    /// <summary>Raised by the window once it has closed: every subscription this view made to the
    /// model ends here.</summary>
    internal event EventHandler? Closed;

    /// <summary>Set by the window: closes it, for a page that hands the screen back to the mailbox.</summary>
    internal Action? RequestClose { get; set; }

    internal void RaiseClosed()
    {
        _questions.Dismiss();
        Closed?.Invoke(this, EventArgs.Empty);
    }

    private void Hide() => RequestClose?.Invoke();

    /// <summary>Builds the view over the shared model, opened on <paramref name="category"/>,
    /// a tag from <see cref="Categories"/>, and within Accounts on <paramref name="account"/>'s
    /// page with <paramref name="notice"/> said over it. The app itself opens on General, which is
    /// not the first category in a build that carries the Allodia route.</summary>
    public SettingsView(
        MailboxModel model, string category = "general", string? account = null, (string Title, string Message)? notice = null)
    {
        _model = model;
        _questions = new QuestionHost(() => XamlRoot);
        _accountPage = account;
        if (notice is { } said)
        {
            _accountNotice = new AccountNotice(InfoBarSeverity.Warning, said.Title, said.Message);
        }
        // Settings → Accounts is drawn from the core, and the core says when that may have
        // changed: an account added, removed, linked or signed in again, or its sign-in expiring.
        _hadAccounts = model.AccountsSnapshot().Accounts.Length > 0;
        model.AccountsChanged += OnAccountsChanged;
        Closed += (_, _) => model.AccountsChanged -= OnAccountsChanged;
        model.AllodiaChanged += OnAllodiaChanged;
        Closed += (_, _) => model.AllodiaChanged -= OnAllodiaChanged;
        Closed += (_, _) => LeavingAllodiaSubscription();
        model.SignaturesChanged += OnSignaturesChanged;
        Closed += (_, _) => model.SignaturesChanged -= OnSignaturesChanged;
        _aiEndpointOutcomes = new AiEndpointOutcomes(model.AiEndpointForm());
        model.AiEndpointChanged += OnAiEndpointChanged;
        Closed += (_, _) => model.AiEndpointChanged -= OnAiEndpointChanged;
        _styleOutcomes = new WritingStyleOutcomes(model.WritingStylePage());
        model.WritingStyleChanged += OnWritingStyleChanged;
        Closed += (_, _) => model.WritingStyleChanged -= OnWritingStyleChanged;
        Closed += (_, _) => LeaveWritingStyle();
        model.OtherDevicesChanged += OnOtherDevices;
        Closed += (_, _) => model.OtherDevicesChanged -= OnOtherDevices;
        model.RemovalFailed += OnRemovalFailed;
        Closed += (_, _) => model.RemovalFailed -= OnRemovalFailed;
        model.PropertyChanged += OnCalendarChanged;
        Closed += (_, _) => model.PropertyChanged -= OnCalendarChanged;
        _brushes = new ThemeBrushes(this);

        foreach (var (tag, label) in Categories())
        {
            _nav.MenuItems.Add(CategoryItem(tag, label));
        }
        _nav.SelectionChanged += (_, _) =>
        {
            if (!_rebuilding && CurrentCategory() is { } tag)
            {
                ShowCategory(tag);
            }
        };
        _nav.BackRequested += (_, _) => StepOut();

        var scroller = new ScrollViewer { Content = Constrained(_detail), VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        _detailScroller = scroller;
        // Named for the UI suite: the pane scrolls too once it outgrows the window, and a scroll
        // aimed at the window reaches whichever scroller comes first.
        AutomationProperties.SetAutomationId(scroller, "SettingsDetail");
        _nav.Content = DetailColumn(scroller);
        // The one element a test scopes a lookup to: the pane and the page. A UserControl has no
        // automation peer to carry an id, and the navigation view is the control that holds both.
        AutomationProperties.SetAutomationId(_nav, "SettingsView");
        Content = WithSettingsNotice(_nav);

        // Closing the window leaves the detail panel built, so a signature editor open at that
        // moment would keep its WebView2 alive past the window.
        Closed += (_, _) => CloseSignatureEditor();
        WatchRules();

        var index = Array.FindIndex(Categories(), entry => entry.Tag == category);
        _rebuilding = true;
        _nav.SelectedItem = _nav.MenuItems[index < 0 ? 0 : index];
        _rebuilding = false;
        ShowCategory(index < 0 ? "general" : category);
    }

    // Rebuilds the detail panel for the selected category.
    // A question open when the page is built again stays open if the new page asks it again,
    // and is put away as dismissed otherwise (its page is gone).
    private void ShowCategory(string tag) => _questions.Redraw(() => BuildCategory(tag));

    private void BuildCategory(string tag)
    {
        _rebuilding = true;
        // The Signatures editor hosts a WebView2, and dropping one from the tree does not release
        // it. Every rebuild replaces the panel wholesale, so the outgoing host goes here, including
        // when the rebuild is what closes the editor.
        CloseSignatureEditor();
        // Leaving the category abandons whatever it was mid-way through, so coming back shows the
        // library rather than an editor over a signature the user walked away from.
        if (tag != "signatures")
        {
            _editingSignature = null;
            _deletingSignature = null;
        }
        ShowingAllodiaSubscription(tag);
        // The editor's bar is the rules editor's alone, and a passing notice belongs to the page
        // it was raised on.
        ClearDetailBar();
        // A page with a sub-page draws it as a second crumb when it is built.
        SetHeader(tag);
        if (tag != RulesTag)
        {
            LeaveRules();
        }
        if (tag != WritingStyleTag)
        {
            LeaveWritingStyle();
        }
        // Leaving Accounts goes back to its list, and what a page said goes with it.
        if (tag != "accounts")
        {
            _accountPage = null;
            _accountNotice = null;
            _accountNoticeBar = null;
            _serverChangeOpen = null;
        }
        _detail.Children.Clear();
        _detail.Children.Add(tag switch
        {
            "allodia" => BuildAllodiaAccount()!,
            "calendar" => BuildCalendar(),
            "videoconferencing" => BuildVideoconferencing(),
            "reading" => BuildReading(),
            "composing" => BuildComposing(),
            "signatures" => BuildSignatures(),
            WritingStyleTag => BuildWritingStyle(),
            RulesTag => BuildRules(),
            "notifications" => BuildNotifications(),
            "privacy" => BuildPrivacy(),
            "accounts" => BuildAccounts(),
            "advanced" => BuildAdvanced(),
            "diagnostics" => BuildDiagnostics(),
            "about" => BuildAbout(),
            _ => BuildGeneral(),
        });
        // Opening or leaving an account's page decides whether a notice about it is drawn above.
        _settingsNotice.Draw();
        _rebuilding = false;
    }

    // A labelled settings group: a heading, a one-line description, and its control(s). Mirrors
    // the macOS SettingsView's settingsGroup GroupBox.
    private static UIElement Group(string heading, string description, UIElement content)
    {
        var panel = new StackPanel { Spacing = 6 };
        panel.Children.Add(Heading(heading));
        panel.Children.Add(Description(description));
        panel.Children.Add(content);
        return panel;
    }

    // A group's one-line explanation, under its heading. Shared with the account cards, which
    // draw the same heading/description/control run without Group's semibold heading, inside a
    // card that weight belongs to the account's own address.
    private static TextBlock Description(string text) =>
        new() { Text = text, TextWrapping = TextWrapping.Wrap, Opacity = 0.7 };

    // A semibold group/account heading, set via FontWeight rather than a theme Style resource,
    // which isn't reliably reachable through Application.Current.Resources from code-behind.
    private static TextBlock Heading(string text) => new() { Text = text, FontWeight = FontWeights.SemiBold };

    // --- General: language + time zone + the 12/24-hour clock ------------------

    private UIElement BuildGeneral()
    {
        var panel = new StackPanel { Spacing = 20 };

        // Language: "System", then one row per language the catalog ships, each labelled with its
        // own endonym ("Deutsch", never "German"). The rows come from L10n.Locales, so adding a
        // language to messages/ adds it here. Persisted by LanguageStore; already-loaded text only
        // re-resolves after a restart, so a change reveals the restart hint.
        var languageBox = new ComboBox { MinWidth = 220 };
        languageBox.Items.Add(new ComboBoxItem { Content = L10n.SettingsLanguageSystem(), Tag = "system" });
        foreach (var code in L10n.Locales)
        {
            languageBox.Items.Add(new ComboBoxItem { Content = L10n.LanguageName(code), Tag = code });
        }
        // "system" is row 0, so a stored locale sits at its catalog index + 1.
        var stored = Array.IndexOf(L10n.Locales, LanguageStore.Read());
        languageBox.SelectedIndex = stored < 0 ? 0 : stored + 1;

        var restart = new InfoBar
        {
            IsOpen = _languageChanged,
            IsClosable = true,
            Severity = InfoBarSeverity.Informational,
            Title = L10n.SettingsLanguageRestartTitle(),
            Message = L10n.SettingsLanguageRestartMessage(),
            Margin = new Thickness(0, 8, 0, 0),
        };
        var relaunch = new Button { Content = L10n.SettingsLanguageRestartNow() };
        relaunch.Click += (_, _) => Microsoft.Windows.AppLifecycle.AppInstance.Restart(string.Empty);
        restart.ActionButton = relaunch;

        languageBox.SelectionChanged += (_, _) =>
        {
            if (_rebuilding || (languageBox.SelectedItem as ComboBoxItem)?.Tag is not string choice)
            {
                return;
            }
            LanguageStore.Write(choice);
            LanguageStore.Apply(choice);
            _languageChanged = true;
            restart.IsOpen = true;
        };

        // Group() draws the heading as a sibling TextBlock, which is not a relation a screen
        // reader follows: every picker under one needs its own name, or it announces nothing.
        AutomationProperties.SetName(languageBox, L10n.SettingsLanguageHeading());
        var languageStack = new StackPanel { Spacing = 0 };
        languageStack.Children.Add(languageBox);
        languageStack.Children.Add(restart);
        panel.Children.Add(Group(L10n.SettingsLanguageHeading(), L10n.SettingsLanguageDescription(), languageStack));

        // Light / dark. Unlike the clock below it is drawn whether or not a core is up yet: the
        // window is already painted in an appearance, so there is a real value to show.
        panel.Children.Add(AppearanceGroup());

        // Time zone: the engine's authoritative IANA list (its bundled tzdb), not the host OS set.
        var zoneBox = new ComboBox { MinWidth = 260 };
        foreach (var zone in _model.AvailableZones)
        {
            zoneBox.Items.Add(zone);
        }
        if (!zoneBox.Items.Contains(_model.ActiveZone))
        {
            zoneBox.Items.Add(_model.ActiveZone);
        }
        zoneBox.SelectedItem = _model.ActiveZone;
        zoneBox.SelectionChanged += (_, _) =>
        {
            if (!_rebuilding && zoneBox.SelectedItem is string id)
            {
                _model.SetTimeZone(id);
            }
        };
        AutomationProperties.SetName(zoneBox, L10n.TzPickerTitle());
        panel.Children.Add(Group(L10n.TzPickerTitle(), L10n.SettingsTimezoneDescription(), zoneBox));

        // The 12/24-hour clock (SettingsView.Calendar.cs), under General on every platform,
        // because it spans mail AND calendar. Absent until a core exists.
        if (TimeFormatGroup() is { } timeFormat)
        {
            panel.Children.Add(timeFormat);
        }

        // The permanent way back from the one-time offer to become the default mail app, and the
        // only way in for someone who dismissed it (docs/os-integration.md). Windows can only
        // take the user to its own Default apps page; setting a handler from code has not been
        // possible since Windows 10, by design.
        panel.Children.Add(DefaultMailAppGroup());

        return panel;
    }

    // The default-mail-app row: one button to Windows' own settings, plus a line saying where
    // things stand when the offer was turned down. Nothing is said when it has not been put yet,
    // "you have not been asked" is not something to tell someone, and nothing when it was taken,
    // since Windows' own page is what shows whether it took effect.
    private UIElement DefaultMailAppGroup()
    {
        var stack = new StackPanel { Spacing = 4 };
        var open = new Button { Content = L10n.SettingsDefaultMailAppOpenSettings() };
        open.Click += (_, _) =>
        {
            MainWindow.OpenDefaultAppsSettings();
            _model.RecordDefaultMailAppOffer(DefaultMailAppOutcome.Accepted);
        };
        stack.Children.Add(open);
        if (_model.DefaultMailAppOffer == false)
        {
            stack.Children.Add(new TextBlock
            {
                Text = L10n.SettingsDefaultMailAppDeclined(),
                Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
            });
        }
        return Group(
            L10n.SettingsDefaultMailAppHeading(), L10n.SettingsDefaultMailAppDescription(), stack);
    }

    // The light/dark picker. The core holds the choice; the window is repainted here, in what the
    // core now holds, because the core signals Settings alone for it: it computes nothing from the
    // appearance, so there is no snapshot for a repaint to ride in on.
    private UIElement AppearanceGroup()
    {
        var current = _model.CurrentAppearance;
        var group = "appearance";
        var stack = new StackPanel { Spacing = 4 };
        foreach (var (label, value) in new (string, Appearance)[]
        {
            (L10n.SettingsAppearanceSystem(), Appearance.System),
            (L10n.SettingsAppearanceLight(), Appearance.Light),
            (L10n.SettingsAppearanceDark(), Appearance.Dark),
        })
        {
            stack.Children.Add(Radio(label, group, current == value, () =>
            {
                _model.SetAppearance(value);
                App.Shell?.ApplyAppearance(_model.CurrentAppearance);
            }));
        }
        return Group(L10n.SettingsAppearanceHeading(), L10n.SettingsAppearanceDescription(), stack);
    }

    // --- Reading: conversation grouping + swipe actions ------------------------

    private UIElement BuildReading()
    {
        var panel = new StackPanel { Spacing = 20 };

        var group = "grouping";
        var stack = new StackPanel { Spacing = 4 };
        stack.Children.Add(Radio(
            L10n.SettingsGroupingThreaded(), group, _model.IsThreaded,
            () => _model.SetMode(ViewModeKind.Threaded)));
        stack.Children.Add(Radio(
            L10n.SettingsGroupingFlat(), group, !_model.IsThreaded,
            () => _model.SetMode(ViewModeKind.Flat)));
        panel.Children.Add(Group(L10n.SettingsGroupingHeading(), L10n.SettingsGroupingDescription(), stack));

        // The two per-direction swipe pickers (SettingsView.Swipe.cs), as on macOS and Android.
        panel.Children.Add(Group(
            L10n.SettingsSwipeHeading(), L10n.SettingsSwipeDescription(), SwipeActionControls()));
        panel.Children.Add(Group(
            L10n.SettingsDarkMessagesHeading(), L10n.SettingsDarkMessagesDescription(), DarkMessagesToggle()));

        return panel;
    }

    // --- Composing: default quote style + default send account ----------------

    private UIElement BuildComposing()
    {
        var panel = new StackPanel { Spacing = 20 };

        // The quote-style chooser (each style shown as a worked example) + the per-message opt-in.
        // It lives in SettingsView.QuoteStyle.cs to keep this file under the 500-line limit.
        panel.Children.Add(Group(
            L10n.QuoteStyleLabel(), L10n.SettingsComposingDescription(), QuoteStyleControl()));

        panel.Children.Add(Group(
            L10n.SettingsSendAccountHeading(), L10n.SettingsSendAccountDescription(), SendAccountControl()));

        return panel;
    }

    // --- Shared helpers -------------------------------------------------------

    // A radio button whose Checked handler is attached after IsChecked is set, so the initial
    // selection doesn't fire it; only a user pick runs [onSelect]. When [rebuild] is set the pick
    // changes the panel layout (push <-> poll), so it re-renders on the next dispatcher turn.
    private RadioButton Radio(string label, string group, bool selected, Action onSelect, bool rebuild = false)
    {
        var radio = new RadioButton { Content = label, GroupName = group, IsChecked = selected };
        radio.Checked += (_, _) =>
        {
            if (_rebuilding)
            {
                return;
            }
            if (rebuild)
            {
                Apply(onSelect);
            }
            else
            {
                onSelect();
            }
        };
        return radio;
    }

    // Applies a change that affects the current panel's layout, then re-renders the selected
    // category on the next dispatcher turn so the tree isn't mutated mid-event.
    private void Apply(Action change)
    {
        if (_rebuilding)
        {
            return;
        }
        change();
        if (CurrentCategory() is { } tag)
        {
            _ = DispatcherQueue.TryEnqueue(() => ShowCategory(tag));
        }
    }
}
