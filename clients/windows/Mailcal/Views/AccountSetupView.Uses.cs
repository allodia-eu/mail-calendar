// What the account is used for, chosen on the setup form: mail, calendar and contacts on the IMAP
// and calendar-and-contacts cards, colleagues too before a Microsoft or Google sign-in, and shared
// mailboxes before a Microsoft one for a work address, video meetings before a Microsoft work
// sign-in or a Google one (docs/account-autodetect.md rule 8, docs/accounts.md rules 10 and 19,
// docs/shared-mailboxes.md rule 2). Which uses are offered and how
// each starts is the core's; what the toggles make of the account is SetupUses, which the unit
// suite drives. This partial draws the toggles and reads them back.

using Allodia.Mailcal;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

public sealed partial class AccountSetupView
{
    // The route detection took, and what its card offered; null on the manual form.
    private DetectTab? _detectedTab;
    private UseOffer _detectedUses = UseOffer.None;
    private IReadOnlyList<DetectedServerRow> _detectedServers = [];

    // What the panel is drawn for, and its toggles.
    private UseOffer _uses = UseOffer.None;
    private CheckBox? _mailUse;
    private CheckBox? _sharedMailboxesUse;
    private CheckBox? _calendarUse;
    private CheckBox? _contactsUse;
    private CheckBox? _colleaguesUse;
    private CheckBox? _meetingsUse;
    private TextBox? _calendarTyped;
    private TextBox? _contactsTyped;

    /// <summary>
    /// Draws the choices the route on screen offers: the detected card's own, a provider's for the
    /// address typed when the manual form chose Microsoft or Google, and none otherwise.
    /// </summary>
    private void RefreshUses(DetectTab tab)
    {
        var offer = tab switch
        {
            _ when _detectedTab == tab => _detectedUses,
            DetectTab.Microsoft => ProviderOffer(AccountKind.Microsoft),
            DetectTab.Google => ProviderOffer(AccountKind.Google),
            _ => UseOffer.None,
        };
        DrawUses(offer);
        // The servers the panel decides are not typed beside it, and the mail servers follow the
        // mail toggle.
        var choosing = offer.Choices.Count > 0;
        CaldavUrl.Visibility = choosing ? Visibility.Collapsed : Visibility.Visible;
        CarddavUrl.Visibility = choosing ? Visibility.Collapsed : Visibility.Visible;
        ShowMailServers(_mailUse?.IsChecked != false);
    }

    private UseOffer ProviderOffer(AccountKind kind) =>
        new(MailcalBindingsMethods.ProviderSetupChoices(kind, DetectEmail.Text.Trim()), string.Empty, string.Empty);

    private void DrawUses(UseOffer offer)
    {
        _uses = offer;
        _mailUse = _sharedMailboxesUse = _calendarUse = _contactsUse = _colleaguesUse = _meetingsUse = null;
        _calendarTyped = _contactsTyped = null;
        UsesPanel.Children.Clear();
        UsesPanel.Visibility = offer.Choices.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        foreach (var choice in offer.Choices)
        {
            switch (choice.Capability)
            {
                case AccountCapability.Mail:
                    UsesPanel.Children.Add(Section(L10n.SetupDetectSectionEmail()));
                    _mailUse = UseBox(L10n.SetupDetectMailEnable(), choice.On, "SetupUseMail");
                    _mailUse.Checked += (_, _) => ShowMailServers(true);
                    _mailUse.Unchecked += (_, _) => ShowMailServers(false);
                    UsesPanel.Children.Add(_mailUse);
                    if (_detectedTab == DetectTab.Imap)
                    {
                        foreach (var server in _detectedServers)
                        {
                            UsesPanel.Children.Add(Following(_mailUse, ServerLine(server)));
                        }
                    }
                    break;
                // Drawn beneath the calendar, which opens them as mail does, when one is offered.
                case AccountCapability.SharedMailboxes when offer.For(AccountCapability.Calendar) is null:
                    _sharedMailboxesUse = SharedUse(choice);
                    break;
                case AccountCapability.Calendar:
                    UsesPanel.Children.Add(Section(L10n.SetupDetectSectionCalendar()));
                    (_calendarUse, _calendarTyped) = DavUse(
                        choice, offer.CaldavUrl, L10n.SetupDetectCalendarEnable(), L10n.SetupDetectCalendarAdd(),
                        L10n.SetupHintCaldav(), "SetupUseCalendar");
                    // Video meetings are made for an event on any calendar, so they sit with the
                    // calendar without waiting for it.
                    if (offer.For(AccountCapability.Meetings) is { } meetings)
                    {
                        _meetingsUse = MeetingsUse(meetings);
                    }
                    if (offer.For(AccountCapability.SharedMailboxes) is { } shared)
                    {
                        _sharedMailboxesUse = SharedUse(shared);
                    }
                    break;
                case AccountCapability.Contacts:
                    UsesPanel.Children.Add(Section(L10n.SetupDetectSectionContacts()));
                    (_contactsUse, _contactsTyped) = DavUse(
                        choice, offer.CarddavUrl.Length > 0 ? offer.CarddavUrl : offer.CaldavUrl,
                        L10n.SetupDetectContactsEnable(), L10n.SetupDetectContactsAdd(),
                        L10n.SetupHintCarddav(), "SetupUseContacts");
                    break;
                case AccountCapability.Colleagues:
                    _colleaguesUse = Subchoice(
                        L10n.SetupDetectColleaguesEnable(), choice.On, "SetupUseColleagues", _contactsUse);
                    break;
                // Drawn with the calendar, and here only when no calendar is offered beside it.
                case AccountCapability.Meetings when _meetingsUse is null:
                    _meetingsUse = MeetingsUse(choice);
                    break;
            }
        }
        KeepOneOn();
    }

    /// <summary>One detected mail server, named rather than offered to edit
    /// (docs/account-autodetect.md: confirmed, not retyped). "Set up manually" edits it.</summary>
    private static Grid ServerLine(DetectedServerRow server)
    {
        var caption = (Style)Application.Current.Resources["CaptionTextBlockStyle"];
        var secondary = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"];
        // Wraps within the card: a narrow one moves the security name to the next line whole.
        var detail = new TextBlock
        {
            Text = AccountDetectForm.WrappingServerLine(server),
            Style = caption,
            Foreground = secondary,
            TextWrapping = TextWrapping.Wrap,
        };
        Grid.SetColumn(detail, 1);
        AutomationProperties.SetAutomationId(detail, server.Protocol == "SMTP" ? "SetupMailServerSMTP" : "SetupMailServerIMAP");
        // Read aloud without the characters that hold the line together.
        AutomationProperties.SetName(detail, AccountDetectForm.ServerLine(server));
        var protocol = new TextBlock
        {
            Text = server.Protocol,
            Style = caption,
            Foreground = secondary,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
        };
        return new Grid
        {
            ColumnSpacing = 8,
            Margin = new Thickness(28, 0, 0, 0),
            ColumnDefinitions = { new ColumnDefinition { Width = new GridLength(40) }, new ColumnDefinition() },
            Children = { protocol, detail },
        };
    }

    /// <summary><paramref name="detail"/>, on screen while <paramref name="box"/> is checked, so a
    /// use switched off leaves nothing behind claiming otherwise.</summary>
    private static T Following<T>(CheckBox box, T detail) where T : FrameworkElement
    {
        void Follow() => detail.Visibility = box.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
        Follow();
        box.Checked += (_, _) => Follow();
        box.Unchecked += (_, _) => Follow();
        return detail;
    }

    private static TextBlock Section(string text) => new()
    {
        Text = text,
        Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
    };

    private CheckBox UseBox(string label, bool on, string automationId)
    {
        var box = new CheckBox { Content = label, IsChecked = on };
        AutomationProperties.SetAutomationId(box, automationId);
        box.Checked += (_, _) => UpdateCanConnect();
        box.Unchecked += (_, _) => UpdateCanConnect();
        return box;
    }

    /// <summary>
    /// A calendar or contacts toggle, and beneath it, following it so a use switched off leaves
    /// nothing behind claiming otherwise: the server detection found, by host, or a field for one
    /// when it found none. A provider's sign-in covers the use with no server to name.
    /// </summary>
    private (CheckBox, TextBox?) DavUse(
        SetupChoice choice, string found, string enable, string add, string hint, string automationId)
    {
        var box = UseBox(choice.ServerFound ? enable : add, choice.On, automationId);
        UsesPanel.Children.Add(box);
        FrameworkElement? detail = null;
        TextBox? typed = null;
        if (!choice.ServerFound)
        {
            typed = new TextBox { PlaceholderText = hint };
            AutomationProperties.SetName(typed, add);
            AutomationProperties.SetAutomationId(typed, automationId + "Server");
            detail = typed;
        }
        else if (found.Length > 0)
        {
            detail = new TextBlock
            {
                Text = SetupUses.Host(found),
                Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
                Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"],
                Margin = new Thickness(28, 0, 0, 0),
            };
        }
        if (detail is not null)
        {
            UsesPanel.Children.Add(Following(box, detail));
        }
        return (box, typed);
    }

    /// <summary>
    /// A choice within a use, indented beneath it, and offered only while that use is on, as on the
    /// account's page: colleagues come from the organisation's directory beside the person's own
    /// contacts.
    /// </summary>
    private CheckBox Subchoice(string label, bool on, string automationId, CheckBox? within)
    {
        var box = UseBox(label, on, automationId);
        box.Margin = new Thickness(28, 0, 0, 0);
        UsesPanel.Children.Add(box);
        if (within is not null)
        {
            box.IsEnabled = within.IsChecked == true;
            within.Checked += (_, _) => box.IsEnabled = true;
            within.Unchecked += (_, _) =>
            {
                box.IsChecked = false;
                box.IsEnabled = false;
            };
        }
        return box;
    }

    /// <summary>Shared mailboxes and calendars, indented beneath mail and the calendar and offered
    /// while either is on: each opens that much of a store shared with the account.</summary>
    private CheckBox SharedUse(SetupChoice choice)
    {
        var box = UseBox(L10n.SetupDetectSharedMailboxesEnable(), choice.On, "SetupUseSharedMailboxes");
        box.Margin = new Thickness(28, 0, 0, 0);
        UsesPanel.Children.Add(box);
        var within = new[] { _mailUse, _calendarUse }.OfType<CheckBox>().ToArray();
        void Follow()
        {
            var open = within.Any(use => use.IsChecked == true);
            if (!open)
            {
                box.IsChecked = false;
            }
            box.IsEnabled = open;
        }
        foreach (var use in within)
        {
            use.Checked += (_, _) => Follow();
            use.Unchecked += (_, _) => Follow();
        }
        Follow();
        return box;
    }

    /// <summary>Video meetings, not indented: they depend on no other use, and are never the use
    /// <see cref="KeepOneOn"/> holds on.</summary>
    private CheckBox MeetingsUse(SetupChoice choice)
    {
        var box = UseBox(L10n.SetupDetectMeetingsEnable(), choice.On, "SetupUseMeetings");
        UsesPanel.Children.Add(box);
        return box;
    }

    /// <summary>The last use switched on cannot be switched off: an account used for nothing is
    /// not one.</summary>
    private void KeepOneOn()
    {
        var all = new (AccountCapability Use, CheckBox? Box)[]
            {
                (AccountCapability.Mail, _mailUse), (AccountCapability.Calendar, _calendarUse),
                (AccountCapability.Contacts, _contactsUse),
            }
            .Where(pair => pair.Box is not null)
            .Select(pair => (pair.Use, Box: pair.Box!))
            .ToList();
        void Settle()
        {
            var on = all.Where(pair => pair.Box.IsChecked == true).Select(pair => pair.Use).ToList();
            foreach (var (use, box) in all)
            {
                box.IsEnabled = box.IsChecked != true || SetupUses.CanSwitchOff(use, on);
            }
        }
        Settle();
        foreach (var (_, box) in all)
        {
            box.Checked += (_, _) => Settle();
            box.Unchecked += (_, _) => Settle();
        }
    }

    /// <summary>The mail servers are on screen to edit while the account is to be used for mail,
    /// except on the found card, which names them under the mail toggle instead and signs in
    /// with the address typed.</summary>
    private void ShowMailServers(bool shown)
    {
        var found = _detectedTab == DetectTab.Imap;
        var visibility = shown && !found ? Visibility.Visible : Visibility.Collapsed;
        Username.Visibility = found ? Visibility.Collapsed : Visibility.Visible;
        ImapServerRow.Visibility = visibility;
        AdvancedHeading.Visibility = visibility;
        SmtpServerRow.Visibility = visibility;
        PortNote.Visibility = visibility;
    }

    private static PickedUse? Picked(CheckBox? box, TextBox? typed) =>
        box is null ? null : new PickedUse(box.IsChecked == true, typed?.Text ?? string.Empty);

    /// <summary>What the toggles on screen make of the account.</summary>
    private ChosenUses ChosenUses() => SetupUses.Chosen(
        _uses,
        _mailUse?.IsChecked,
        Picked(_calendarUse, _calendarTyped),
        Picked(_contactsUse, _contactsTyped),
        new Subchoices(_sharedMailboxesUse?.IsChecked, _colleaguesUse?.IsChecked, _meetingsUse?.IsChecked));

    /// <summary>Points at a server still to be typed for a use switched on, and says whether there
    /// was one; nothing can be set up until it is filled in.</summary>
    private bool FlagMissingServer()
    {
        var field = SetupUses.Missing(
                _uses, Picked(_calendarUse, _calendarTyped), Picked(_contactsUse, _contactsTyped)) switch
        {
            MissingServer.Calendar => _calendarTyped,
            MissingServer.Contacts => _contactsTyped,
            _ => null,
        };
        if (field is null)
        {
            return false;
        }
        Flag(field);
        return true;
    }

    /// <summary>Marks <paramref name="field"/> as the one still to fill in and moves to it; typing
    /// in it clears the mark.</summary>
    private static void Flag(TextBox field)
    {
        field.BorderBrush = (Brush)Application.Current.Resources["SystemFillColorCriticalBrush"];
        AutomationProperties.SetIsRequiredForForm(field, true);
        field.TextChanged += (_, _) => field.ClearValue(Control.BorderBrushProperty);
        field.Focus(FocusState.Programmatic);
    }

    /// <summary>
    /// What a Microsoft or Google sign-in asks for: the uses chosen, less any the address it signs
    /// in with is not offered, so a personal address is never asked for colleagues or shared
    /// mailboxes. Null where the form offered no choice, which asks for everything.
    /// </summary>
    private AccountCapability[]? ProviderUses(AccountKind kind)
    {
        var chosen = _uses.Choices.Count > 0 ? ChosenUses().Uses : null;
        return SetupUses.Allowed(
            chosen, MailcalBindingsMethods.ProviderSetupChoices(kind, DetectEmail.Text.Trim()));
    }
}
