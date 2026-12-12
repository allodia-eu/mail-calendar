// A day picker that writes its date in the app's language, as every other date the app shows is
// written (AppCulture). Left alone, WinUI's CalendarDatePicker formats by the host's regional format
// whatever language was chosen, its Language included, so a German window read 12/7/2026; it is
// handed the culture's own short date.
using System.Globalization;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml.Controls;

namespace Allodia.Mailcal.Controls;

/// <summary>Day pickers in the app's language.</summary>
internal static class DateEntry
{
    /// <summary>A picker whose date and calendar are in the app's language when one was chosen;
    /// with "follow the system" it keeps the host's. The language is set before any date is.</summary>
    internal static CalendarDatePicker Picker()
    {
        var picker = new CalendarDatePicker();
        if (AppCulture.Tag is { } tag)
        {
            picker.Language = tag;
            picker.DateFormat = AppCulture.PickerFormat(CultureInfo.CurrentCulture);
        }
        return picker;
    }
}
