// The recipient field's suggestion list: the debounced lookup, the highlighted row, and picking a
// row by click or by Return (docs/contacts.md §4, "Suggestions answer the keyboard").
//
// The highlight is the list's selection. The list never takes focus: Down and Up arrive at the
// input and are forwarded here, so the caret stays where the user is typing, and a screen reader
// hears the row from a notification on the input, which is what holds its focus.

using System.Threading.Tasks;
using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

public sealed partial class RecipientField
{
    /// <summary>The key an input method reports for a keystroke it is composing with.</summary>
    private const int ImeProcessKey = 229;

    private static readonly RecipientSuggestions NoSuggestions = new([], null);

    /// <summary>The highlighted row, the one Return adds; <c>null</c> when none is.</summary>
    private int? _highlighted;

    /// <summary>The token generation the list on screen answers.</summary>
    /// <remarks>
    /// The list stays on screen through the debounce, answering the token before the last
    /// keystroke. Return adds its highlighted row only when it answers the current token: otherwise
    /// a new <c>jan@example.co</c> typed quickly would be swapped for a known <c>jan@example.com</c>
    /// the list still showed.
    /// </remarks>
    private int _shownGeneration = -1;

    /// <summary>The token generation an Enter waits on, pressed over a list answering an earlier
    /// token; <c>null</c> when none waits.</summary>
    /// <remarks>
    /// The answer decides the Enter: its highlighted row, else the text as typed. A further keystroke
    /// starts a new generation, which the answer it waited on never matches, so the Enter is dropped.
    /// </remarks>
    private int? _pendingEnter;

    /// <summary>Whether an input method is composing in the input.</summary>
    private bool _composing;

    // Debounced, off-the-UI-thread lookup. A per-keystroke call would stall the composer whenever a
    // sync held the store's connection; the generation guard means a burst of keystrokes costs one
    // query and a superseded result is dropped rather than overwriting a newer one.
    private async Task QuerySuggestionsAsync(string token, int generation)
    {
        if (SuggestionsFor is null || token.Length == 0)
        {
            ShowSuggestions(NoSuggestions, generation);
            return;
        }
        await Task.Delay(SuggestionDebounceMs);
        if (generation != _generation)
        {
            return;
        }
        var found = await SuggestionsFor(token);
        if (generation != _generation)
        {
            return;
        }
        ShowSuggestions(found, generation);
    }

    private void ShowSuggestions(RecipientSuggestions found, int generation)
    {
        var enter = _pendingEnter == generation;
        _pendingEnter = null;
        _matches.Clear();
        var emails = new string[found.Matches.Length];
        for (var index = 0; index < found.Matches.Length; index++)
        {
            var match = found.Matches[index];
            _matches.Add(new RecipientSuggestionItem
            {
                Email = match.Email,
                DisplayName = match.DisplayName,
            });
            emails[index] = match.Email;
        }
        _shownGeneration = generation;
        // Closed once the current token is exactly one of them: the user has finished that
        // recipient, and a list offering what is already typed covers the next field for nothing.
        if (!RecipientTokens.ShouldShowSuggestions(_text, emails))
        {
            CloseSuggestions();
        }
        else
        {
            // Width is set here as well as on SizeChanged: the first open usually happens without
            // the input ever having resized, so the handler alone would leave the surface at its
            // content width.
            SuggestionSurface.Width = Input.ActualWidth;
            SuggestionPopup.IsOpen = true;
            Highlight(SuggestionHighlight.Start(found.Highlighted, _matches.Count), announce: !enter);
        }
        if (enter && !AcceptHighlighted() && Input.Text.Trim().Length > 0)
        {
            EnterOverTyped();
        }
    }

    // Enter over a list that answers an earlier token waits for the lookup of the token now typed,
    // rather than take the old list's highlight. False when no lookup is on its way.
    private bool HoldEnterForLookup()
    {
        if (!SuggestionPopup.IsOpen || _shownGeneration == _generation || SuggestionsFor is null
            || RecipientTokens.CurrentToken(_text).Length == 0)
        {
            return false;
        }
        _pendingEnter = _generation;
        return true;
    }

    private void CloseSuggestions()
    {
        _pendingEnter = null;
        SuggestionPopup.IsOpen = false;
        Highlight(null, announce: false);
    }

    private void StepHighlight(bool down)
    {
        var next = down
            ? SuggestionHighlight.Down(_highlighted, _matches.Count)
            : SuggestionHighlight.Up(_highlighted, _matches.Count);
        Highlight(next, announce: true);
    }

    private void Highlight(int? row, bool announce)
    {
        _highlighted = row;
        SuggestionList.SelectedIndex = row ?? -1;
        if (row is not { } index)
        {
            return;
        }
        var item = _matches[index];
        SuggestionList.ScrollIntoView(item);
        if (announce)
        {
            var peer = FrameworkElementAutomationPeer.FromElement(Input)
                ?? FrameworkElementAutomationPeer.CreatePeerForElement(Input);
            peer?.RaiseNotificationEvent(
                AutomationNotificationKind.Other,
                AutomationNotificationProcessing.MostRecent,
                item.ToString(),
                "recipient-suggestion-highlighted");
        }
    }

    // Return over a highlighted row adds it, exactly as a click does. False when there is nothing
    // to add, so Return falls through to the typed text.
    private bool AcceptHighlighted()
    {
        if (!SuggestionPopup.IsOpen || _shownGeneration != _generation || _highlighted is not { } row
            || row >= _matches.Count)
        {
            return false;
        }
        Accept(_matches[row]);
        return true;
    }

    private void OnSuggestionPicked(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is RecipientSuggestionItem match)
        {
            Accept(match);
        }
    }

    private void Accept(RecipientSuggestionItem match)
    {
        // The address goes in BARE, not as `Name <address>`: the core parses addresses, a display
        // name adds nothing it uses, and a name containing a comma would split into two invalid
        // recipients, which the user would not discover until the send failed.
        Change(RecipientTokens.Accept(_text, match.Email), typed: false);
        Input.Focus(FocusState.Programmatic);
    }

    // The pointer moves the same highlight the keys do, so the two never point at different rows.
    private void OnSuggestionPointerMoved(object sender, PointerRoutedEventArgs e)
    {
        for (var node = e.OriginalSource as DependencyObject; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node is ListViewItem container)
            {
                var index = SuggestionList.IndexFromContainer(container);
                if (index >= 0 && index != _highlighted)
                {
                    Highlight(index, announce: false);
                }
                return;
            }
        }
    }

    private void OnInputCompositionStarted(TextBox sender, TextCompositionStartedEventArgs args) =>
        _composing = true;

    private void OnInputCompositionEnded(TextBox sender, TextCompositionEndedEventArgs args) =>
        _composing = false;

    private bool IsComposing(KeyRoutedEventArgs e) => _composing || (int)e.Key == ImeProcessKey;
}
