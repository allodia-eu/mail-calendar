// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17): what this host picks
// from the core's ZoomSection. The section itself, the sign-in it holds and Disconnect running off
// the caller's thread are the core's, pinned in mailcal-bindings' zoom_tests.rs.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class ZoomSectionRulesTests
{
    private static readonly ControlState Free = new(true, false);
    private static readonly ControlState Running = new(false, true);

    private static readonly ZoomFailureWords Words = new(
        refusal => $"refused: {refusal.GetType().Name}",
        address => $"{address} is still connected");

    private static ZoomSection Section(
        BrowserSignIn? browser = null, ZoomFailure? failure = null, ControlState? connect = null, ZoomAccount[]? accounts = null) =>
        new(accounts ?? [], connect ?? Free, browser, failure);

    private static BrowserSignIn SignIn(BrowserSignInStage stage) => new(3, "zoom-sign-in", stage, Free);

    private static ZoomAccount Alice(ControlState? disconnect = null) =>
        new("zoom-1", "alice@example.org", disconnect ?? Free);

    [Fact]
    public void TheWaitingLineIsDrawnOnlyWhileTheBrowserHoldsTheSignIn()
    {
        var inBrowser = SignIn(new BrowserSignInStage.InBrowser("https://zoom.us/oauth/authorize", "http://127.0.0.1:50123/zoom"));
        Assert.Same(inBrowser, ZoomSectionRules.Waiting(Section(inBrowser)));
        // Starting and completing are Connect Zoom running; nothing out draws nothing.
        Assert.Null(ZoomSectionRules.Waiting(Section(SignIn(new BrowserSignInStage.Starting()))));
        Assert.Null(ZoomSectionRules.Waiting(Section(SignIn(new BrowserSignInStage.Completing()))));
        Assert.Null(ZoomSectionRules.Waiting(Section()));
    }

    [Fact]
    public void ASignInIsSaidAsAnAccountsPageSaysItAndADisconnectNamesTheAddress()
    {
        Assert.Equal(
            "refused: NotFinished",
            ZoomSectionRules.Said(new ZoomFailure.SignIn(new AccountChangeRefusal.NotFinished()), Words));
        Assert.Equal(
            "alice@example.org is still connected",
            ZoomSectionRules.Said(new ZoomFailure.Disconnect("alice@example.org"), Words));
        Assert.Null(ZoomSectionRules.Said(null, Words));
    }

    [Fact]
    public void ARedrawFollowsEveryPartTheSectionDraws()
    {
        var plain = ZoomSectionRules.Fingerprint(Section(accounts: [Alice()]));
        Assert.Equal(plain, ZoomSectionRules.Fingerprint(Section(accounts: [Alice()])));
        Assert.NotEqual(plain, ZoomSectionRules.Fingerprint(null));
        Assert.NotEqual(plain, ZoomSectionRules.Fingerprint(Section()));
        Assert.NotEqual(plain, ZoomSectionRules.Fingerprint(Section(accounts: [Alice(Running)])));
        Assert.NotEqual(plain, ZoomSectionRules.Fingerprint(Section(connect: Running, accounts: [Alice()])));
        Assert.NotEqual(plain, ZoomSectionRules.Fingerprint(new ZoomSection([Alice()], null, null, null)));
        Assert.NotEqual(plain, ZoomSectionRules.Fingerprint(Section(SignIn(new BrowserSignInStage.Starting()), accounts: [Alice()])));
        Assert.NotEqual(
            plain,
            ZoomSectionRules.Fingerprint(Section(failure: new ZoomFailure.Disconnect("alice@example.org"), accounts: [Alice()])));
    }
}
