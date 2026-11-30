// The moves the suites that set an account up share: the manual form from the first-run screen, the
// questions setting an account up asks afterwards, an account's page in Settings → Accounts, and
// removing the account again so the next suite starts where this one did.

using Allodia.Mailcal.UiTests.Driver;

namespace Allodia.Mailcal.UiTests.Suites;

internal sealed class SetupFlow(App app)
{
    private Agent Agent => app.Agent;

    /// <summary>
    /// From the first-run screen, the manual form with <paramref name="type"/> chosen. "Set up
    /// manually" rather than Continue: detection for test.local reaches no server, and waiting it out
    /// would test the strategies' timeouts rather than the form.
    /// </summary>
    internal void OpenManualSetup(string address, Filter type)
    {
        var email = Agent.Wait(Filter.ById("DetectEmail", "Edit") with { OnScreen = true }, TimeSpan.FromSeconds(15))
            ?? throw new InvalidOperationException("the first-run screen has no address field (#DetectEmail)");
        Agent.SetText(email, address);
        Agent.Invoke(Agent.Find(Filter.ById("ManualButton", "Button")) ?? throw new InvalidOperationException("the first-run screen offers no manual set-up"));
        var choice = Agent.Wait(type, TimeSpan.FromSeconds(10))
            ?? throw new InvalidOperationException($"the manual form has no #{type.Id} account type");
        Agent.Select(choice);
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(300));
    }

    /// <summary>
    /// Answers what setting an account up asks once it has connected, each with the answer that
    /// changes nothing, until the mailbox is on screen with none of them up: the link step, skipped;
    /// the name a mailbox sends under, skipped; and the default-mail-app offer, declined. Which of
    /// them a route asks is the route's business and asserted elsewhere, so each is answered only if
    /// it comes. The offer comes last when it comes, so answering it ends the wait; otherwise the
    /// mailbox has to stay quiet for three seconds, because one question can follow another.
    /// </summary>
    internal void CompleteSetupPrompts()
    {
        var deadline = DateTime.UtcNow.AddSeconds(60);
        DateTime? quietSince = null;
        while (DateTime.UtcNow < deadline)
        {
            if (Agent.Find(Filter.ById("SetupLinksSkip") with { OnScreen = true }) is { } skip)
            {
                Agent.Invoke(skip);
                Agent.Settle();
                quietSince = null;
                continue;
            }
            var offer = Agent.Find(Filter.ById("DefaultMailAppOffer"));
            var prompt = offer is null ? Agent.Find(Filter.ById("SenderNamePrompt")) : null;
            if (offer is not null || prompt is not null)
            {
                // The prompt is found the moment it opens, before its buttons are in the tree, and
                // closing dialogs then finds nothing to press.
                if (prompt is not null)
                {
                    Agent.Wait(Filter.ById("CloseButton", "Button") with { Under = prompt }, TimeSpan.FromSeconds(5));
                }
                app.CloseDialogs();
                if (offer is not null)
                {
                    return;
                }
                quietSince = null;
                continue;
            }
            if (Agent.Find(Filter.ById("SettingsItem") with { OnScreen = true }) is null || Agent.Find(Filter.ById("ConnectButton") with { OnScreen = true }) is not null)
            {
                quietSince = null;
            }
            else if ((quietSince ??= DateTime.UtcNow) < DateTime.UtcNow.AddSeconds(-3))
            {
                return;
            }
            Thread.Sleep(100);
        }
        throw new InvalidOperationException("setting the account up did not reach the mailbox within 60 s");
    }

    /// <summary>The Settings window's content, opened from the sidebar gear if it is not up already.
    /// Elements are looked up under it, which keeps a lookup out of the mailbox behind.</summary>
    internal Element Settings()
    {
        if (app.SettingsContent() is { } open)
        {
            return open;
        }
        Agent.Invoke(Agent.Find(Filter.ById("SettingsItem")) ?? throw new InvalidOperationException("the sidebar has no Settings gear (#SettingsItem)"));
        var content = app.WaitSettings();
        return content;
    }

    /// <summary>The categories' tags, in the order the dialog draws them.</summary>
    internal List<string> Categories() =>
        Agent.FindAll(new Filter { Type = "ListItem", Under = Settings() })
            .Where(item => item.Id.StartsWith("SettingsCategory_", StringComparison.Ordinal))
            .Select(item => item.Id["SettingsCategory_".Length..])
            .ToList();

    /// <summary>Opens the category tagged <paramref name="tag"/> and returns the dialog, its panel
    /// drawn.</summary>
    internal Element OpenCategory(string tag)
    {
        var dialog = Settings();
        Agent.Select(Agent.Find(new Filter { Id = $"SettingsCategory_{tag}", Under = dialog })
            ?? throw new InvalidOperationException($"Settings offers no '{tag}' category"));
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        return dialog;
    }

    /// <summary>Opens the add-account form the way a later add is made: Settings, Accounts, Add account.
    /// Returns the address field.</summary>
    internal Element OpenAddAccount()
    {
        var dialog = Settings();
        Agent.Select(Agent.Find(new Filter { Id = "SettingsCategory_general", Under = dialog })!);
        Agent.Select(Agent.Find(new Filter { Id = "SettingsCategory_accounts", Under = dialog })!);
        Agent.Invoke(Agent.Wait(new Filter { Id = "SettingsAddAccount", Under = dialog }, TimeSpan.FromSeconds(10))
            ?? throw new InvalidOperationException("Settings, Accounts has no Add account button (#SettingsAddAccount)"));
        return Agent.Wait(Filter.ById("DetectEmail", "Edit") with { OnScreen = true }, TimeSpan.FromSeconds(10))
            ?? throw new InvalidOperationException("Add account in Settings opened no setup form (#DetectEmail)");
    }

    /// <summary>Opens the expander card of the Settings page under <paramref name="dialog"/> whose
    /// header is the catalog message <paramref name="headingKey"/>, so the choices inside it are in
    /// the tree; a card already open stays open.</summary>
    internal void ExpandCard(Element dialog, string headingKey)
    {
        var card = Agent.Find(new Filter { Type = "Button", Name = Catalog.English(headingKey), Under = dialog })
            ?? throw new InvalidOperationException($"Settings has no card headed '{Catalog.English(headingKey)}'");
        Agent.Expand(card);
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
    }

    /// <summary>
    /// The account rows of Settings → Accounts, drawn afresh, by leaving the category and coming
    /// back, so what they show is the core's answer and not a value the client kept; and selecting
    /// Accounts while an account's page is open leaves that page on screen.
    /// </summary>
    internal IReadOnlyList<Element> AccountRows()
    {
        var dialog = Settings();
        Agent.Select(Agent.Find(new Filter { Id = "SettingsCategory_general", Under = dialog })!);
        Agent.Select(Agent.Find(new Filter { Id = "SettingsCategory_accounts", Under = dialog })!);
        Agent.Wait(new Filter { Type = "Button", TextLike = "@", Under = dialog }, TimeSpan.FromSeconds(10));
        return Agent.FindAll(new Filter { Type = "Button", TextLike = "@", Under = dialog });
    }

    /// <summary>
    /// Opens <paramref name="address"/>'s page in Settings → Accounts and returns the dialog: the
    /// <paramref name="index"/>th account of that address, as the list orders them, since one address
    /// can be a mailbox and a calendar account apart.
    /// </summary>
    internal Element OpenAccount(string address, int index = 0)
    {
        List<Element> rows = [];
        if (!App.Eventually(() => (rows = AccountRows().Where(r => r.Name == address).ToList()).Count > index, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException($"Settings → Accounts lists {rows.Count} account(s) for {address}, not {index + 1}");
        }
        var row = rows[index];
        var dialog = Settings();
        Agent.Invoke(row);
        if (Agent.Wait(new Filter { Id = "AccountRemove", Under = dialog }, TimeSpan.FromSeconds(10)) is null)
        {
            throw new InvalidOperationException($"pressing {address} in Settings → Accounts opened no account page");
        }
        Agent.Settle(quiet: TimeSpan.FromMilliseconds(200));
        return dialog;
    }

    /// <summary>
    /// Removes the account whose page is open in <paramref name="dialog"/>, confirmation and all.
    /// The page is redrawn from every snapshot, and the ones that follow its opening replace its
    /// buttons: a handle found a moment earlier is refused as gone, or presses a button no longer on
    /// screen and nothing asks. So each step is found afresh and pressed until it takes.
    /// </summary>
    internal void Remove(Element dialog)
    {
        bool Press(string id)
        {
            try
            {
                if (Agent.Find(new Filter { Id = id, Under = dialog }) is not { } button)
                {
                    return false;
                }
                Agent.Invoke(button);
                return true;
            }
            catch (AgentRefusal e) when (e.Code == "gone")
            {
                return false;
            }
        }
        Agent.Settle();
        var asked = App.Eventually(() =>
        {
            if (app.FindQuestion("AccountRemove") is not null)
            {
                return true;
            }
            if (!Press("AccountRemove"))
            {
                return false;
            }
            Agent.Settle();
            return app.FindQuestion("AccountRemove") is not null;
        }, TimeSpan.FromSeconds(15));
        if (!asked)
        {
            throw new InvalidOperationException("Remove asked nothing before removing the account");
        }
        bool Confirmed()
        {
            try
            {
                if (app.FindQuestion("AccountRemove") is null)
                {
                    return false;
                }
                app.Answer("AccountRemove", action: true);
                return true;
            }
            catch (Exception e) when (e is AgentRefusal { Code: "gone" } or InvalidOperationException)
            {
                return false;
            }
        }
        if (!App.Eventually(() => Confirmed() || Agent.Find(new Filter { Id = "AccountRemove", Under = dialog }) is null, TimeSpan.FromSeconds(10)))
        {
            throw new InvalidOperationException("the account's removal could not be confirmed");
        }
        Agent.Settle();
    }

    /// <summary>Removes the one account from its page, and waits for the first-run screen it leaves.</summary>
    internal void RemoveOnlyAccount(string address)
    {
        Remove(OpenAccount(address));
        app.CloseDialogs();
        if (Agent.Wait(Filter.ById("DetectEmail", "Edit") with { OnScreen = true }, TimeSpan.FromSeconds(20)) is null)
        {
            throw new InvalidOperationException("removing the last account did not return the window to first-run setup");
        }
    }
}
