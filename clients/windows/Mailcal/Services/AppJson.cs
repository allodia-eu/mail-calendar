// The JSON this app writes and reads itself: what it hands its own editor page, and the account
// index in Credential Manager. The serialisers are generated at build time, because a native build
// carries no reflection to build one while running.

using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace Allodia.Mailcal.Services;

/// <summary>The build-time serialisers for every shape the app passes to <c>JsonSerializer</c>.</summary>
[JsonSerializable(typeof(string))]
[JsonSerializable(typeof(double[]))]
[JsonSerializable(typeof(IReadOnlyList<string>))]
[JsonSerializable(typeof(Dictionary<string, string>))]
[JsonSerializable(typeof(IReadOnlyDictionary<string, string>))]
[JsonSerializable(typeof(ComposerSignatures.SignatureSeed))]
internal sealed partial class AppJson : JsonSerializerContext;
