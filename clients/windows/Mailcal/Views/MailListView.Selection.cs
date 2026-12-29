// The message list's multi-selection: reading what the ListView has picked and the two keys bound
// on it. Split from MailListView.xaml.cs to keep each file under the 500-line limit.
//
// The ListView owns the selection (docs/list-selection.md, rule 1). What this file adds is the
// place WinUI's defaults are not what a mailbox wants (a modified click must not also open a
// message). The command bar over the selection is MainWindow's, and runs through the row menu's
// path (MailListView.RowMenu.cs).

using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.mailcal_bindings;
using Windows.System;
using Windows.UI.Core;

namespace Allodia.Mailcal.Views;

public sealed partial class MailListView : UserControl
{
    /// <summary>
    /// Whether the click that is being handled carried Ctrl or Shift, in which case it was aimed
    /// at the selection and must not also open a message: Ctrl-clicking twenty rows would
    /// otherwise fetch and display twenty bodies in turn.
    /// </summary>
    private static bool SelectionModifierDown =>
        IsDown(VirtualKey.Control) || IsDown(VirtualKey.Shift);

    private static bool IsDown(VirtualKey key) =>
        InputKeyboardSource
            .GetKeyStateForCurrentThread(key)
            .HasFlag(CoreVirtualKeyStates.Down);

    // Whether the list feed's changes are being applied (DrawFedRows).
    private bool _drawingFedRows;

    private void OnSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_drawingFedRows)
        {
            Model?.SetSelection(RowsList.SelectedItems.OfType<MailRow>());
        }
    }

    // A row that moves is taken away and put back (docs/list-feed.md), and the ListView lets go of
    // it when it leaves. So the selection is read before the changes, put back after them, and
    // reported once: in between it would fold the conversation that is only moving.
    private FedStep DrawFedRows(Func<FedStep> change)
    {
        var selected = RowsList.SelectedItems.OfType<MailRow>().ToList();
        FedStep step;
        _drawingFedRows = true;
        try
        {
            step = change();
            if (Model is { } model && RowsList.SelectedItems.Count < selected.Count)
            {
                var standing = model.Rows.ToHashSet();
                standing.ExceptWith(RowsList.SelectedItems.OfType<MailRow>());
                foreach (var row in selected.Where(standing.Contains))
                {
                    RowsList.SelectedItems.Add(row);
                }
            }
        }
        finally
        {
            _drawingFedRows = false;
        }
        SyncSelectionAfterReconcile();
        Model?.SetSelection(RowsList.SelectedItems.OfType<MailRow>());
        if (step == FedStep.Opened && Model?.Rows.FirstOrDefault() is { } first)
        {
            RowsList.ScrollIntoView(first, ScrollIntoViewAlignment.Leading);
        }
        return step;
    }

    // Delete (and Backspace) on the list is the bar's Delete over the selection: a move to Trash,
    // which asks nothing, and in Trash a delete for good, which asks first (docs/command-bar.md,
    // rule 6).
    private async void OnDeleteSelection(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        if (Model is { } model && CommandBarPresentation.Delete(model.Bar) is { } delete)
        {
            await RunCommandAsync(delete, this);
        }
    }

    private void OnClearSelection(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        RowsList.SelectedItems.Clear();
    }
}
