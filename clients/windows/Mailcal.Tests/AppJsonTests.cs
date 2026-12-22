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
        List<string> ids = ["acct-1", "acct-2"];
        var json = JsonSerializer.Serialize(ids, AppJson.Default.ListString);
        Assert.Equal("""["acct-1","acct-2"]""", json);
        Assert.Equal(ids, JsonSerializer.Deserialize(json, AppJson.Default.ListString));
    }

    [Fact]
    public void ACorruptAccountIndexStillThrowsWhatItsReaderCatches() =>
        Assert.Throws<JsonException>(() => JsonSerializer.Deserialize("{not json", AppJson.Default.ListString));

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
