using System.ComponentModel;

namespace Allodia.Mailcal.Settings;

/// <summary>One crumb of a Settings page's title. Its text can change under the page, which the rule
/// editor's title does while its record is read again.</summary>
/// <remarks>The title's template reaches these properties by name ({Binding}), and a native build
/// keeps a property reachable by name only on a type marked for it: unmarked, every title is
/// blank there and nothing says so.</remarks>
[WinRT.GeneratedBindableCustomProperty]
internal sealed partial class Crumb(string text, string id, double opacity = 1) : INotifyPropertyChanged
{
    private string _text = text;

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Text
    {
        get => _text;
        set
        {
            _text = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Text)));
        }
    }

    public string Id { get; } = id;

    public double Opacity { get; } = opacity;

    // The name assistive technology and tests read the crumb by.
    public override string ToString() => _text;
}
