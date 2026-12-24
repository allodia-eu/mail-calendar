// The half of SidebarItem that needs WinRT, apart from the rest so that file stays linkable into
// Mailcal.Tests. The sidebar's templates reach these properties by name ({Binding}), and a native
// build keeps a property reachable by name only on a type marked for it.

namespace Allodia.Mailcal.ViewModels;

[WinRT.GeneratedBindableCustomProperty]
public sealed partial class SidebarItem;
