// A window opening later is painted in what the app is painted in now, not in the stored choice:
// a debug launch pinned by MAILCAL_APPEARANCE paints every window in the override until a pick in
// Settings repaints the app. A window opened from a dark mailbox in the stored light would show two
// themes in one capture.

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class PaintedAppearanceTests
{
    [Fact]
    public void AnOverriddenLaunchPaintsTheNextWindowInTheOverrideNotTheStoredChoice()
    {
        var painted = new PaintedAppearance(AppearanceChoice.Resolve("dark", Appearance.Light));
        Assert.Equal(Appearance.Dark, painted.Current);
    }

    [Fact]
    public void APickInSettingsIsWhatTheNextWindowIsPaintedIn()
    {
        var painted = new PaintedAppearance(AppearanceChoice.Resolve("dark", Appearance.Light));
        painted.Repainted(Appearance.Light);
        Assert.Equal(Appearance.Light, painted.Current);
    }

    [Fact]
    public void WithoutAnOverrideTheNextWindowIsPaintedInTheStoredChoice() =>
        Assert.Equal(Appearance.Light, new PaintedAppearance(AppearanceChoice.Resolve(null, Appearance.Light)).Current);
}
