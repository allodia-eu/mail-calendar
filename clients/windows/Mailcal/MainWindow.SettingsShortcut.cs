// Ctrl+, opens Settings from anywhere in the shell, as it does in Windows' own apps.
//
// The accelerator's owner is the window's root, so its placement is Hidden: left at Auto, the
// framework raises a tooltip naming the key over every part of the window that has none of its
// own, and a pointer resting on the calendar grid or an empty pane reads a bare "Ctrl+,".

using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Allodia.Mailcal;

public sealed partial class MainWindow
{
    // A modifier chord: a text box takes it as nothing of its own, so it works while typing too.
    private void InitSettingsShortcut()
    {
        if (Content is not UIElement root)
        {
            return;
        }
        var open = new KeyboardAccelerator { Key = (VirtualKey)0xBC, Modifiers = VirtualKeyModifiers.Control };
        open.Invoked += (_, args) =>
        {
            OpenSettings();
            args.Handled = true;
        };
        root.KeyboardAccelerators.Add(open);
        root.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
    }
}
