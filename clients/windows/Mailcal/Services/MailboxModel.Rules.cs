// Settings → Rules as the core draws it (docs/mail-rules.md): the page, the editor while one is
// open, and the intents they send. Nothing is cached here: each is read from the core's memory when
// it is drawn, and every intent returns at once.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Raised when Settings → Rules may have changed (<c>Surface.Rules</c>, and
    /// <c>Surface.Settings</c>): the page and an open editor read again.</summary>
    internal event Action? RulesChanged;

    /// <summary>The page, or <c>null</c> before the app has connected.</summary>
    internal RulesPage? RulesPage() => _app?.RulesPage();

    /// <summary>The editor while the core holds one open, else <c>null</c>.</summary>
    internal RuleEditor? RuleEditor() => _app?.RuleEditor();

    private int _rulesOfferedVersion;

    /// <summary>Bumped on every <c>Surface.Reading</c> signal, which is also what brings the answer
    /// to whether an account offers rules (docs/mail-rules.md, rule 24): the reading view asks
    /// again, since it asked before the answer was there.</summary>
    public int RulesOfferedVersion
    {
        get => _rulesOfferedVersion;
        private set => Set(ref _rulesOfferedVersion, value);
    }

    internal void BumpRulesOffered() => RulesOfferedVersion++;

    /// <summary>Whether <paramref name="account"/> offers rules: what puts Create rule on a
    /// message's menus (docs/mail-rules.md, rule 24).</summary>
    internal bool RulesOffered(string account) => _app?.RulesOffered(account) ?? false;

    /// <summary>Opens the editor on a rule the core makes from a message; Settings → Rules draws
    /// it (docs/mail-rules.md, rule 23).</summary>
    internal void CreateRule(string account, string key) =>
        ChangeRules(new RulesIntent.NewFromMessage(account, key));

    /// <summary>A change on the page or in the editor. Returns at once.</summary>
    internal void ChangeRules(RulesIntent intent) => _app?.Dispatch(new Intent.Rules(intent));

    /// <summary>The page came on screen: every account is asked again and the selected one's rules
    /// read again, in the background.</summary>
    internal void RulesPageOpened() => _app?.RulesPageOpened();

    /// <summary>The page was left or Settings closed: nothing is asked until it opens again.</summary>
    internal void RulesPageClosed() => _app?.RulesPageClosed();

    /// <summary>Raised on <c>Surface.Rules</c> and on <c>Surface.Settings</c>: an account added,
    /// removed or no longer used for mail moves the page's picker.</summary>
    private void RaiseRulesChanged() => RulesChanged?.Invoke();

    /// <summary>Follows a signal only one Settings page reads: Writing style's (its page, the
    /// learning flow, a reveal or a detail), Rules' or Automatic replies'; or one only the
    /// scheduling assistant reads. True when it was one of those.</summary>
    private bool FollowPageSignal(Surface? changed)
    {
        switch (changed)
        {
            case Surface.WritingStyle:
                RaiseWritingStyleChanged();
                return true;
            case Surface.Rules:
                RaiseRulesChanged();
                return true;
            case Surface.AutomaticReplies:
                RaiseAutomaticRepliesChanged();
                return true;
            case Surface.Scheduling:
                RaiseSchedulingChanged();
                return true;
            case Surface.Labels:
                // No page draws Settings → Labels yet; the signal must not reload the mailbox.
                return true;
            default:
                return false;
        }
    }
}
