using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

// docs/sending.md rule 7. A chord that sends when it should not sends a half-written message
// that cannot be taken back.
public class SendChordTests
{
    private const int KeyEnter = 0x0D;
    private const int KeyZ = 0x5A;

    [Fact]
    public void CtrlEnterSends() =>
        Assert.True(SendChord.Read(KeyEnter, ctrl: true, shift: false, alt: false));

    [Theory]
    [InlineData(false, false, false)]
    [InlineData(true, true, false)]
    [InlineData(true, false, true)]
    [InlineData(false, true, false)]
    public void AnyOtherModifiersDoNotSend(bool ctrl, bool shift, bool alt) =>
        Assert.False(SendChord.Read(KeyEnter, ctrl, shift, alt));

    [Fact]
    public void AnotherKeyDoesNotSend() =>
        Assert.False(SendChord.Read(KeyZ, ctrl: true, shift: false, alt: false));

    [Fact]
    public void TheEditorScriptPostsTheMessageOnTheChordOnly()
    {
        Assert.Contains(SendChord.EditorMessage, SendChord.EditorScript);
        Assert.Contains("!e.ctrlKey||e.shiftKey||e.altKey", SendChord.EditorScript);
    }
}
