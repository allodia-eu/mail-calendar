// A refresh control the core says is running (docs/sync-progress.md, "A refresh someone asked for
// shows that it is working"): its words become "Syncing", its glyph turns, and it is held, so it
// cannot be pressed again meanwhile. Part of the control components (docs/waiting.md).

using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using uniffi.mailcal_bindings;
using Windows.Foundation;

namespace Allodia.Mailcal.Controls;

internal static partial class ControlComponents
{
    /// <summary>Draws a command bar's refresh button from <paramref name="control"/>: held while
    /// it cannot be used, and with a turning glyph and the words "Syncing" while it runs.
    /// <paramref name="label"/> is what it says at rest.</summary>
    internal static void ShowRefresh(AppBarButton button, ControlState control, string label)
    {
        button.Label = control.Running ? L10n.ActionRefreshing() : label;
        button.IsEnabled = control.Enabled;
        if (button.Icon is FontIcon icon)
        {
            Turn(icon, control.Running);
        }
    }

    /// <summary>Turns the glyph for as long as <paramref name="on"/>, and leaves it upright
    /// otherwise.</summary>
    private static void Turn(FontIcon icon, bool on)
    {
        icon.RenderTransformOrigin = new Point(0.5, 0.5);
        if (icon.RenderTransform is not RotateTransform rotation)
        {
            rotation = new RotateTransform();
            icon.RenderTransform = rotation;
        }
        if (icon.Tag is not Storyboard board)
        {
            if (!on)
            {
                return;
            }
            var turn = new DoubleAnimation
            {
                From = 0,
                To = 360,
                Duration = new Duration(TimeSpan.FromSeconds(1)),
                RepeatBehavior = RepeatBehavior.Forever,
            };
            Storyboard.SetTarget(turn, rotation);
            Storyboard.SetTargetProperty(turn, "Angle");
            board = new Storyboard();
            board.Children.Add(turn);
            icon.Tag = board;
        }
        if (on && board.GetCurrentState() != ClockState.Active)
        {
            board.Begin();
        }
        else if (!on)
        {
            board.Stop();
        }
    }
}
