// A Settings card that opens another page. The toolkit's card raises Click for the pointer and the
// keyboard but exposes no Invoke pattern, so assistive technology could not press it. This one
// is the card itself with a peer that adds Invoke, so focus, name and the press are one element.
// Its style is declared in App.xaml: XAML must know the type before a style can apply to it.

using System;
using CommunityToolkit.WinUI.Controls;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Allodia.Mailcal.Controls;

internal sealed partial class NavigationCard : SettingsCard
{
    private readonly Action _open;

    internal NavigationCard(Action open)
    {
        DefaultStyleKey = typeof(NavigationCard);
        _open = open;
        IsClickEnabled = true;
        IsTabStop = true;
        Click += (_, _) => _open();
    }

    // Enter and Space open the page: the card is a button for the keyboard as it is for the pointer.
    protected override void OnKeyDown(KeyRoutedEventArgs e)
    {
        if (e.Key is VirtualKey.Enter or VirtualKey.Space)
        {
            e.Handled = true;
            _open();
            return;
        }
        base.OnKeyDown(e);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new NavigationCardPeer(this);

    private sealed partial class NavigationCardPeer(NavigationCard owner) : ButtonBaseAutomationPeer(owner), IInvokeProvider
    {
        protected override string GetClassNameCore() => nameof(NavigationCard);

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Button;

        // The name set on the card, else its header: the words a pointer user reads.
        protected override string GetNameCore() =>
            AutomationProperties.GetName(owner) is { Length: > 0 } name ? name : owner.Header as string ?? string.Empty;

        protected override object? GetPatternCore(PatternInterface pattern) =>
            pattern == PatternInterface.Invoke ? this : base.GetPatternCore(pattern);

        // Off the automation thread's call, so a client pressing it is not held while a page draws.
        public void Invoke() => _ = owner.DispatcherQueue.TryEnqueue(owner._open.Invoke);
    }
}
