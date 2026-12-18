// A label in the Labels submenu (docs/labels.md rule 27): a menu item with a check, ticked where
// every row carries the label. A menu item has no third state, so a label only some of the rows
// carry is drawn with the picker's indeterminate mark where the tick goes, and read out as mixed:
// its toggle state is Indeterminate and its help text says so, as the picker's box does.

using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Controls;

internal sealed partial class LabelMenuItem : ToggleMenuFlyoutItem
{
    private readonly bool _mixed;

    /// <param name="state">The label's state over the rows, as the core gave it.</param>
    /// <param name="pick">What a pick does: the menu's own toggle of the check is never kept, since
    /// the menu closes on it and is built again from the core's answer.</param>
    internal LabelMenuItem(LabelState state, Action pick)
    {
        _mixed = state == LabelState.Mixed;
        IsChecked = state != LabelState.Off;
        if (_mixed)
        {
            AutomationProperties.SetHelpText(this, L10n.LabelsMixed());
        }
        Click += (_, _) => pick();
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        if (_mixed && GetTemplateChild("CheckGlyph") is FontIcon check)
        {
            check.Glyph = LabelsSubmenuRules.MixedGlyph;
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() =>
        _mixed ? new MixedPeer(this) : base.OnCreateAutomationPeer();

    // A mixed label reads as the third state. Toggling it is a pick, made as a click makes one: the
    // item's own invoke runs the pick and closes the menu.
    private sealed partial class MixedPeer(LabelMenuItem owner) : FrameworkElementAutomationPeer(owner), IToggleProvider
    {
        public ToggleState ToggleState => ToggleState.Indeterminate;

        public void Toggle() => _ = owner.DispatcherQueue.TryEnqueue(() =>
            ((IInvokeProvider)new MenuFlyoutItemAutomationPeer(owner)).Invoke());

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.Toggle ? this : base.GetPatternCore(patternInterface);

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.MenuItem;

        protected override string GetClassNameCore() => nameof(ToggleMenuFlyoutItem);

        protected override string GetNameCore() =>
            AutomationProperties.GetName(owner) is { Length: > 0 } name ? name : owner.Text;
    }
}
