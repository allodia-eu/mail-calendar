// The appearance the app's windows are painted in, which a window opening later takes on. It is not
// the stored choice: a debug launch pinned by MAILCAL_APPEARANCE paints in the override while the
// stored choice says otherwise, and a window that opened in the stored one would contradict the
// window it came from. It moves only when the main window is repainted (a pick in Settings).
//
// WinUI-free, so the rule is pinned in Mailcal.Tests; MainWindow.Theme.cs owns the one instance.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>What every window of the app is painted in now.</summary>
internal sealed class PaintedAppearance(Appearance atLaunch)
{
    /// <summary>The appearance a window opening now is painted in.</summary>
    internal Appearance Current { get; private set; } = atLaunch;

    /// <summary>The app was repainted in <paramref name="appearance"/>.</summary>
    internal void Repainted(Appearance appearance) => Current = appearance;
}
