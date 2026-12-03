// The line beside the contacts list for the most recent save or delete (docs/contacts.md §3).

using Allodia.Mailcal.Services;
using uniffi.mailcal_bindings;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class ContactWriteLinesTests
{
    [Fact]
    public void Every_status_maps_to_its_line()
    {
        Assert.Equal(ContactWriteLine.None, ContactWriteLines.Of(ContactWriteStatus.Idle));
        Assert.Equal(ContactWriteLine.Saving, ContactWriteLines.Of(ContactWriteStatus.Saving));
        Assert.Equal(ContactWriteLine.Saved, ContactWriteLines.Of(ContactWriteStatus.Saved));
        Assert.Equal(ContactWriteLine.NotSaved, ContactWriteLines.Of(ContactWriteStatus.NotSaved));
        Assert.Equal(ContactWriteLine.Unconfirmed, ContactWriteLines.Of(ContactWriteStatus.Unconfirmed));
        Assert.Equal(ContactWriteLine.Deleting, ContactWriteLines.Of(ContactWriteStatus.Deleting));
        Assert.Equal(ContactWriteLine.Deleted, ContactWriteLines.Of(ContactWriteStatus.Deleted));
        Assert.Equal(ContactWriteLine.NotDeleted, ContactWriteLines.Of(ContactWriteStatus.NotDeleted));
        Assert.Equal(
            ContactWriteLine.DeleteUnconfirmed, ContactWriteLines.Of(ContactWriteStatus.DeleteUnconfirmed));
        // Stated under the form the user is still looking at, and nowhere else.
        Assert.Equal(ContactWriteLine.None, ContactWriteLines.Of(ContactWriteStatus.Invalid));
    }

    [Fact]
    public void Every_status_the_core_has_is_mapped()
    {
        var mapped = new[]
        {
            ContactWriteStatus.Idle, ContactWriteStatus.Saving, ContactWriteStatus.Saved,
            ContactWriteStatus.NotSaved, ContactWriteStatus.Unconfirmed, ContactWriteStatus.Invalid,
            ContactWriteStatus.Deleting, ContactWriteStatus.Deleted, ContactWriteStatus.NotDeleted,
            ContactWriteStatus.DeleteUnconfirmed,
        };
        Assert.Equal(mapped, Enum.GetValues<ContactWriteStatus>());
    }
}
