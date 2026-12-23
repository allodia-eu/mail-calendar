// What the app saves as it ends (docs/credential-record.md, section 4). That the window's Closed
// calls it is Mailcal.UiTests' to see (ClosingSignInTests).

using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class ClosingSavesTests
{
    private readonly List<string> _said = [];

    [Fact]
    public void The_settings_go_first_and_nothing_is_said_when_all_is_saved()
    {
        List<string> calls = [];
        ClosingSaves.Run(() => calls.Add("settings"), () => { calls.Add("sign-ins"); return true; }, _said.Add);
        Assert.Equal(["settings", "sign-ins"], calls);
        Assert.Empty(_said);
    }

    [Fact]
    public void Both_are_done_before_it_returns_on_the_thread_that_asked()
    {
        List<int> threads = [];
        ClosingSaves.Run(
            () => threads.Add(Environment.CurrentManagedThreadId),
            () => { threads.Add(Environment.CurrentManagedThreadId); return true; },
            _said.Add);
        Assert.Equal([Environment.CurrentManagedThreadId, Environment.CurrentManagedThreadId], threads);
    }

    [Fact]
    public void A_sign_in_that_could_not_be_saved_is_logged_once()
    {
        ClosingSaves.Run(() => { }, () => false, _said.Add);
        Assert.Equal([ClosingSaves.SignInNotSaved], _said);
    }

    /// <summary>The window's placement is written after this, and is not lost with it.</summary>
    [Fact]
    public void A_call_that_throws_holds_up_neither_the_other_nor_the_caller()
    {
        var asked = false;
        ClosingSaves.Run(
            () => throw new InvalidOperationException("secret"),
            () => { asked = true; throw new InvalidOperationException("secret"); },
            _said.Add);
        Assert.True(asked);
        Assert.Equal(2, _said.Count);
        Assert.StartsWith(ClosingSaves.SignInNotSaved, _said[1]);
        Assert.DoesNotContain(_said, line => line.Contains("secret", StringComparison.Ordinal));
    }
}
