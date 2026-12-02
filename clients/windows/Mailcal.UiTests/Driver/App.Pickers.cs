// Opening a picker or a menu button, and a picker's open list: the items a person sees once a
// ComboBox is open, and presses.

namespace Allodia.Mailcal.UiTests.Driver;

internal sealed partial class App
{
    /// <summary>
    /// Opens <paramref name="picker"/> and answers the items of its open list, in its order.
    /// </summary>
    /// <remarks>
    /// The open list is a popup whose parent is the picker, and its items are the ones drawn. The
    /// picker also lists its items under itself, by the same names and in the same place, and those
    /// take no press. They cannot be told apart by handle: UI Automation makes the picker's peers
    /// anew between two lookups, so the picker and its own items come back under new handles. Only
    /// where an item sits in the tree tells them apart. A list still opening has drawn only some of
    /// its items, so it is read until two reads agree.
    /// </remarks>
    internal List<Element> OpenList(Element picker)
    {
        List<Element> items = [];
        var previous = "";
        if (!Open(picker, () =>
            {
                items = Drawn(picker);
                var read = string.Join("\n", items.Select(item => $"{item.Name} {item.X},{item.Y}"));
                var agreed = items.Count > 0 && read == previous;
                previous = read;
                return agreed;
            }))
        {
            throw new InvalidOperationException($"'{picker.Name}' (#{picker.Id}) opened no list");
        }
        return items;
    }

    /// <summary>Opens <paramref name="expander"/>, one a page does not draw again while it opens, until
    /// <paramref name="open"/> holds (see the overload that finds it afresh).</summary>
    internal bool Open(Element expander, Func<bool> open) => Open(() => expander, open);

    /// <summary>
    /// Expands a picker or a menu button until <paramref name="open"/> holds, and answers whether it
    /// did within <see cref="Patience"/>. <paramref name="expander"/> finds it afresh on every turn,
    /// for a page that draws it again while it opens.
    /// </summary>
    /// <remarks>
    /// One Expand is not enough: a list or menu is now and then found closed before what it offers
    /// has been read, and nothing opens it again. So whenever it reads closed it is expanded again,
    /// but no sooner than a second after the last Expand: a menu may read closed while it is still
    /// opening, and showing it again would replace items already found. A read refused mid-layout
    /// counts as not open yet.
    /// </remarks>
    internal bool Open(Func<Element?> expander, Func<bool> open)
    {
        var expanded = DateTime.MinValue;
        return Eventually(() =>
        {
            try
            {
                if (expander() is { } found && Agent.Read(found).Expanded != true && DateTime.UtcNow - expanded > TimeSpan.FromSeconds(1))
                {
                    Agent.Expand(found);
                    expanded = DateTime.UtcNow;
                }
                return open();
            }
            catch (AgentRefusal)
            {
                return false;
            }
        }, Patience);
    }

    /// <summary>The items <paramref name="picker"/>'s open list draws now; none while it is closed.
    /// For a caller that opens the picker itself (see <see cref="OpenList"/>).</summary>
    /// <remarks>
    /// The agent walks a popup from the popup, so a lookup under the picker does not reach its open
    /// list: the list is found among the popups, as the one whose parent is the picker.
    /// </remarks>
    internal List<Element> Drawn(Element picker) =>
        Agent.FindAll(new Filter { Type = "Window", Window = picker.Window })
            .Where(popup => Agent.Parent(popup) is { } parent && Same(parent, picker))
            .SelectMany(popup => Agent.FindAll(new Filter { Type = "ListItem", Under = popup }))
            .Where(item => item.Rendered)
            .ToList();

    // The same control read twice, under two handles. Not by its rectangle: opening a picker
    // scrolls it into view.
    private static bool Same(Element a, Element b) =>
        a.Type == b.Type && a.Id == b.Id && a.Name == b.Name && a.Class == b.Class && a.Window == b.Window;
}
