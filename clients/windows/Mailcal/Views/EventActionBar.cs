// The editor window's action bar (docs/event-editor.md, section 2): one row under the title bar,
// drawn from the core's EventDraftView.Actions into a CommandBar whose dynamic overflow moves items
// from the end into its "More" menu, as the mail command bar's does (CommandBarGroups). This file
// gives each item its words and glyph and says which of the window's own handlers it runs. It
// decides nothing: which items stand, which are enabled and why not are the core's.
using System;
using System.Linq;
using Allodia.Mailcal.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using uniffi.mailcal_bindings;
using CommandBar = Microsoft.UI.Xaml.Controls.CommandBar;

namespace Allodia.Mailcal.Views;

/// <summary>The bar over one draft's actions.</summary>
internal sealed class EventActionBar
{
    private readonly CommandBar _bar = new()
    {
        HorizontalAlignment = HorizontalAlignment.Left,
        VerticalAlignment = VerticalAlignment.Center,
        Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
        IsOpen = false,
        IsDynamicOverflowEnabled = true,
        DefaultLabelPosition = CommandBarDefaultLabelPosition.Right,
        OverflowButtonVisibility = CommandBarOverflowButtonVisibility.Auto,
    };

    private readonly Action<EventDraftAction> _run;
    private readonly List<(AppBarButton Button, EventDraftActionItem Item)> _buttons = [];
    private string _shape = string.Empty;

    // Set while the scheduling assistant holds the form: only its own item, which goes back to the
    // form, responds.
    private bool _held;

    /// <param name="run">Runs an item's action; the window owns what each does.</param>
    internal EventActionBar(Action<EventDraftAction> run)
    {
        _run = run;
        AutomationProperties.SetAutomationId(_bar, "EventActionBar");
        CommandBarGroups.Follow(_bar);
        _bar.Loaded += (_, _) => CommandBarGroups.NameMore(_bar);
    }

    /// <summary>The bar, as the window places it.</summary>
    internal CommandBar View => _bar;

    /// <summary>The item for <paramref name="action"/> as last drawn, if the bar carries it.</summary>
    internal EventDraftActionItem? Item(EventDraftAction action) =>
        _buttons.Select(b => b.Item).FirstOrDefault(item => item.Action == action);

    /// <summary>Draws <paramref name="bar"/>: into the buttons already there when its items are the
    /// same, so the overflow does not measure a new set, and afresh otherwise.</summary>
    internal void Draw(EventDraftActionBar bar)
    {
        var shape = string.Join("|", bar.Sections.Select(s => string.Join(",", s.Items.Select(i => i.Action))));
        var items = bar.Sections.SelectMany(s => s.Items).ToList();
        if (shape != _shape)
        {
            _shape = shape;
            _buttons.Clear();
            _bar.PrimaryCommands.Clear();
            foreach (var section in bar.Sections)
            {
                if (_bar.PrimaryCommands.Count > 0)
                {
                    _bar.PrimaryCommands.Add(CommandBarGroups.Divider());
                }
                foreach (var item in section.Items)
                {
                    var button = Button(item.Action);
                    _bar.PrimaryCommands.Add(button);
                    _buttons.Add((button, item));
                }
            }
            CommandBarGroups.OrderOverflow(_bar);
        }
        for (var i = 0; i < items.Count; i++)
        {
            _buttons[i] = (_buttons[i].Button, items[i]);
            Update(_buttons[i].Button, items[i]);
        }
    }

    /// <summary>Holds the bar while the scheduling assistant holds the form, or lets it go.</summary>
    internal void Hold(bool held)
    {
        _held = held;
        foreach (var (button, item) in _buttons)
        {
            Update(button, item);
        }
    }

    private AppBarButton Button(EventDraftAction action)
    {
        var icon = new FontIcon { Glyph = Glyph(action) };
        // The one irreversible item, in the critical colour as the mail bar's is.
        if (action == EventDraftAction.Delete
            && Application.Current.Resources.TryGetValue("SystemFillColorCriticalBrush", out var critical))
        {
            icon.Foreground = (Brush)critical;
        }
        var button = new AppBarButton { Icon = icon, Label = Label(action) };
        AutomationProperties.SetAutomationId(button, AutomationId(action));
        button.Click += (_, _) => _run(action);
        return button;
    }

    private void Update(AppBarButton button, EventDraftActionItem item)
    {
        button.IsEnabled = item.Enabled && (!_held || item.Action == EventDraftAction.SchedulingAssistant);
        // A disabled item says why where the pointer finds it.
        var reason = item.Blocked is { } blocked ? Reason(blocked) : null;
        ToolTipService.SetToolTip(button, reason);
        AutomationProperties.SetHelpText(button, reason ?? string.Empty);
    }

    private static string Label(EventDraftAction action) => action switch
    {
        EventDraftAction.Save => L10n.ActionSave(),
        EventDraftAction.Discard => L10n.ActionDiscard(),
        EventDraftAction.Delete => L10n.ActionDelete(),
        _ => L10n.SchedulingTitle(),
    };

    private static string Glyph(EventDraftAction action) => action switch
    {
        EventDraftAction.Save => "",
        EventDraftAction.Discard => "",
        EventDraftAction.Delete => "",
        _ => "",
    };

    /// <summary>The ids the UI suites find each item by.</summary>
    private static string AutomationId(EventDraftAction action) => action switch
    {
        EventDraftAction.Save => "EventSave",
        EventDraftAction.Discard => "EventDiscard",
        EventDraftAction.Delete => "EventWindowDelete",
        _ => "EventSchedulingAssistant",
    };

    private static string Reason(EventDraftActionBlock block) => block switch
    {
        EventDraftActionBlock.Problem { ProblemValue: EventDraftProblem.Title } => L10n.EventTitleMissing(),
        EventDraftActionBlock.Problem => L10n.EventEditorInvalid(),
        EventDraftActionBlock.Scheduling { Reason: SchedulingNotOffered.ServerCannot } => L10n.SchedulingNotOfferedServer(),
        _ => L10n.SchedulingNotOfferedAccount(),
    };
}
