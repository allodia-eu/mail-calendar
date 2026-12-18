// The classic Save As, which the system draws for a FileSavePicker (the .eml export) and for the PDF
// printer: a #32770 dialog of the app's own process, outside the XAML tree, so it is read through UI
// Automation. It is found through the window list rather than UI Automation's tree, which files an
// owned window under its owner, so a search of the desktop's children never meets it.

using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Automation;

namespace Allodia.Mailcal.UiTests.Driver;

internal static class SaveDialogs
{
    /// <summary>Every classic dialog <paramref name="process"/> has open.</summary>
    internal static IReadOnlyList<AutomationElement> Open(int process)
    {
        var found = new List<AutomationElement>();
        var name = new StringBuilder(16);
        EnumWindows((hwnd, _) =>
        {
            GetWindowThreadProcessId(hwnd, out var owner);
            name.Clear();
            if (owner == process && IsWindowVisible(hwnd) && GetClassNameW(hwnd, name, name.Capacity) > 0 && name.ToString() == "#32770")
            {
                found.Add(AutomationElement.FromHandle(hwnd));
            }
            return true;
        }, 0);
        return found;
    }

    /// <summary>
    /// Answers the Save As <paramref name="process"/> raises with <paramref name="destination"/>,
    /// and waits until the file's length has settled: it is created empty and written afterwards.
    /// Returns the name the dialog came up with, which is the only evidence of what the app asked
    /// for the file to be called.
    /// </summary>
    /// <remarks>
    /// The name box is #1001 under #FileNameControlHost; the address band carries a #1001 of its own,
    /// which a search of the whole dialog meets first. The path goes in by <see cref="Enter"/>.
    /// </remarks>
    internal static string Save(int process, string destination)
    {
        AutomationElement? dialog = null;
        if (!App.Eventually(() => (dialog = Open(process).FirstOrDefault()) is not null, TimeSpan.FromSeconds(30)))
        {
            throw new InvalidOperationException("no Save As came up within 30 s");
        }
        var host = Desktop.ById("FileNameControlHost", dialog!) ?? throw new InvalidOperationException("the Save As has no file name field");
        var box = Desktop.ById("1001", host, ControlType.Edit) ?? throw new InvalidOperationException("the Save As has no file name box");
        var suggested = ((ValuePattern)box.GetCurrentPattern(ValuePattern.Pattern)).Current.Value;
        Enter(box, destination);
        Confirm(dialog!, "Save");
        long previous = -1;
        var written = App.Eventually(() =>
        {
            Thread.Sleep(250);
            var length = File.Exists(destination) ? new FileInfo(destination).Length : -1;
            var settled = length > 0 && length == previous;
            previous = length;
            return settled;
        }, TimeSpan.FromSeconds(30));
        if (!written)
        {
            throw new InvalidOperationException($"nothing was written at {destination}");
        }
        return suggested;
    }

    /// <summary>
    /// Answers the Open dialog <paramref name="process"/> raises (a FileOpenPicker's) with
    /// <paramref name="path"/>, entered by <see cref="Enter"/> as <see cref="Save"/> does.
    /// </summary>
    internal static void Choose(int process, string path)
    {
        AutomationElement? dialog = null;
        if (!App.Eventually(() => (dialog = Open(process).FirstOrDefault()) is not null, TimeSpan.FromSeconds(30)))
        {
            throw new InvalidOperationException("no Open dialog came up within 30 s");
        }
        // An Open dialog's name box is the edit of combo box #1148, not Save As's #1001.
        var box = Desktop.ById("1148", dialog!, ControlType.Edit) ?? throw new InvalidOperationException("the Open dialog has no file name box");
        Enter(box, path);
        Confirm(dialog!, "Open");
        if (!App.Eventually(() => Open(process).Count == 0, TimeSpan.FromSeconds(15)))
        {
            throw new InvalidOperationException("the Open dialog did not close on the file it was given");
        }
    }

    /// <summary>
    /// Puts <paramref name="path"/> in a dialog's name <paramref name="box"/> as a person's typing
    /// would, and waits until the box holds exactly that.
    /// </summary>
    /// <remarks>
    /// The dialog takes only a name it saw being typed. Text set through the box's value (a
    /// WM_SETTEXT) does not count: where Windows hides known extensions, its default, the box opens
    /// on "report" rather than "report.csv", and Save then writes under that name in the folder the
    /// dialog opened on, with the box showing the path all along. So all but the last character go
    /// in through the value, which leaves the caret at the start; the caret is moved to the end and
    /// the last character posted to the box as a typed one (WM_CHAR). Keys sent through the keyboard
    /// are no substitute: they need the foreground, and as the dialog opens they lose their first
    /// characters.
    /// </remarks>
    private static void Enter(AutomationElement box, string path)
    {
        var value = (ValuePattern)box.GetCurrentPattern(ValuePattern.Pattern);
        var entered = App.Eventually(() =>
        {
            var edit = box.Current.NativeWindowHandle;
            value.SetValue(path[..^1]);
            PostMessageW(edit, EmSetSel, path.Length - 1, path.Length - 1);
            PostMessageW(edit, WmChar, path[^1], 0);
            return App.Eventually(() => value.Current.Value == path, TimeSpan.FromSeconds(2));
        }, TimeSpan.FromSeconds(10));
        if (!entered)
        {
            throw new InvalidOperationException($"the name box would not take {path}; it holds '{value.Current.Value}'");
        }
    }

    /// <summary>Presses a dialog's default button, #1 (Save, Open).</summary>
    /// <remarks>
    /// An Open dialog's is a split button, which UI Automation files as a Pane with no Invoke, so
    /// it is clicked through its window. The folder view's first item is a #1 as well, a ListItem.
    /// </remarks>
    private static void Confirm(AutomationElement dialog, string name)
    {
        var button = Desktop.ById("1", dialog, ControlType.Button)
            ?? Desktop.ById("1", dialog, ControlType.Pane)
            ?? throw new InvalidOperationException($"the dialog has no {name} button");
        if (button.TryGetCurrentPattern(InvokePattern.Pattern, out var invoke))
        {
            ((InvokePattern)invoke).Invoke();
        }
        else
        {
            PostMessageW(button.Current.NativeWindowHandle, BmClick, 0, 0);
        }
    }

    /// <summary>Closes every classic dialog <paramref name="process"/> has open, a message box over a
    /// Save As included. Closing one is its Cancel; the topmost goes first, which is why this repeats.</summary>
    internal static void CloseAll(int process)
    {
        var closed = App.Eventually(() =>
        {
            foreach (var classic in Open(process))
            {
                PostMessageW(classic.Current.NativeWindowHandle, WmClose, 0, 0);
            }
            Thread.Sleep(200);
            return Open(process).Count == 0;
        }, TimeSpan.FromSeconds(10));
        if (!closed)
        {
            throw new InvalidOperationException("a Save As would not close");
        }
    }

    private const uint WmClose = 0x0010;
    private const uint WmChar = 0x0102;
    private const uint EmSetSel = 0x00B1;
    private const uint BmClick = 0x00F5;

    private delegate bool EnumWindowsProc(nint hwnd, nint parameter);

    [DllImport("user32.dll")] private static extern bool PostMessageW(nint hwnd, uint message, nint wParam, nint lParam);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(nint hwnd);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsProc callback, nint parameter);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(nint hwnd, out int process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassNameW(nint hwnd, StringBuilder name, int count);
}
