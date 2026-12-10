// What an account's page draws beneath the push switch: a folder list under a per-folder push
// scope, nothing under any other (docs/settings.md). The scope is the core's; the client draws by it.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class AccountPushScopeTests
{
    private static readonly ControlState Free = new(true, false);

    private static AccountMailSettings Mail(PushScope scope, bool? pushOn)
    {
        var count = new AccountCountChoice([3], 0, Free);
        return new AccountMailSettings(
            Depth: count,
            Size: count,
            Push: pushOn is { } on ? new AccountToggle(on, Free) : null,
            PushScope: scope,
            Interval: null,
            Folders: []);
    }

    [Fact]
    public void The_folder_list_is_drawn_for_a_per_folder_scope_that_pushes()
    {
        Assert.Equal((byte)4, AccountSettingsRules.WatchLimit(Mail(new PushScope.PerFolder(4), true)));
        Assert.Null(AccountSettingsRules.WatchLimit(Mail(new PushScope.PerFolder(4), false)));
    }

    [Fact]
    public void The_switch_is_the_whole_of_it_under_any_other_scope()
    {
        Assert.Null(AccountSettingsRules.WatchLimit(Mail(new PushScope.Account(), true)));
        Assert.Null(AccountSettingsRules.WatchLimit(Mail(new PushScope.None(), null)));
    }
}
