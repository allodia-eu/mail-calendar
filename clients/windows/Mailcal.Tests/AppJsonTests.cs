// The build-time serialisers write what the reflection ones wrote: the account index in Credential
// Manager outlives an update, and the editor page parses the rest.

using System.Text.Json;
using Allodia.Mailcal.Services;
using Xunit;

namespace Allodia.Mailcal.Tests;

public class AppJsonTests
{
    private const string Awkward = "a \"quote\", a \\ slash, </script>, é and \u2028";

    [Fact]
    public void TheAccountIndexIsWrittenAndReadAsBefore()
    {
        IReadOnlyList<string> ids = ["acct-1", "é@dav:127.0.0.1", Awkward];
        var json = JsonSerializer.SerializeToUtf8Bytes(ids, AppJson.Default.IReadOnlyListString);
        Assert.Equal(JsonSerializer.SerializeToUtf8Bytes(ids), json);
        Assert.Equal(ids, JsonSerializer.Deserialize(json, AppJson.Default.IReadOnlyListString));
        Assert.Equal("""["a","b"]"""u8.ToArray(), JsonSerializer.SerializeToUtf8Bytes(["a", "b"], AppJson.Default.IReadOnlyListString));
    }

    [Fact]
    public void AnAccountIndexHoldingANullIsReadRatherThanRefused() =>
        Assert.Equal(["a", null], JsonSerializer.Deserialize("""["a",null]""", AppJson.Default.IReadOnlyListString)!);

    [Fact]
    public void ACorruptAccountIndexStillThrowsWhatItsReaderCatches() =>
        Assert.Throws<JsonException>(() => JsonSerializer.Deserialize("{not json", AppJson.Default.IReadOnlyListString));

    [Fact]
    public void TextForTheEditorPageIsEscapedAsBefore()
    {
        Assert.Equal(JsonSerializer.Serialize(Awkward), JsonSerializer.Serialize(Awkward, AppJson.Default.String));
        var map = new Dictionary<string, string> { ["html"] = Awkward, ["text"] = "" };
        Assert.Equal(JsonSerializer.Serialize(map), JsonSerializer.Serialize(map, AppJson.Default.DictionaryStringString));
    }

    [Fact]
    public void ASignatureKeepsTheNamesTheEditorReads() =>
        Assert.Equal(
            """{"body_html":"h","body_plain":"p"}""",
            JsonSerializer.Serialize(new ComposerSignatures.SignatureSeed("h", "p"), AppJson.Default.SignatureSeed));
}
