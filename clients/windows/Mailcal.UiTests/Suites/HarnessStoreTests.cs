// What the driver takes out of a harness store before a launch. An Allodia sign-in left there by hand
// is presented to the real account service by every launch of every suite, and nothing a suite sends may
// leave the machine. On the first-run store, without starting the app.

using Allodia.Mailcal.UiTests.Driver;
using Xunit;

namespace Allodia.Mailcal.UiTests.Suites;

[Trait("Dataset", "first-run")]
public sealed class HarnessStoreTests
{
    private const string Space = "dev-first-run";
    private const string Other = "ai-endpoint";

    [OfflineFact]
    public void AnAllodiaSignInIsRemovedBeforeALaunchAndNothingElseIs()
    {
        StoredAccounts.Plant(Space, StoredAccounts.AllodiaSignIn, "[allodia]\nrefresh_token = \"planted\"\n");
        StoredAccounts.Plant(Space, Other, "[ai_endpoint]\nkey = \"planted\"\n");
        try
        {
            App.PrepareStore(new() { ["MAILCAL_DEV_ACCOUNT"] = "first-run" });
            Assert.False(StoredAccounts.Holds(Space, StoredAccounts.AllodiaSignIn), "a launch would present the stored Allodia sign-in");
            Assert.True(StoredAccounts.Holds(Space, Other), "an entry the suites may need went with it");
        }
        finally
        {
            StoredAccounts.Remove(Space, StoredAccounts.AllodiaSignIn);
            StoredAccounts.Remove(Space, Other);
        }
    }
}
