// A loopback server whose sign-in renews: each request for a token gets a new refresh token, which
// makes the one before it a spent one, and every other request is refused. An account that signs in
// here renews its token at every launch, since an access token is never stored
// (docs/provider-oauth.md rule 4), and that is all a case about storing one needs.
//
// Plain TCP rather than HttpListener, as in NextcloudStandIn.cs.

using System.Net;
using System.Net.Sockets;
using System.Text;

namespace Allodia.Mailcal.UiTests.Driver;

internal sealed class RenewingServer : IDisposable
{
    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly CancellationTokenSource _stop = new();
    private int _renewed;

    internal RenewingServer()
    {
        _listener.Start();
        Base = $"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}";
        _ = Task.Run(ServeAsync);
    }

    /// <summary>The server's root, <c>http://127.0.0.1:port</c>.</summary>
    internal string Base { get; }

    /// <summary>How many tokens it has given out.</summary>
    internal int Renewed => Volatile.Read(ref _renewed);

    /// <summary>The refresh token it gave out as the <paramref name="nth"/>; 0 is the one an account
    /// starts with.</summary>
    internal static string Token(int nth) => $"ui-suite-refresh-{nth}";

    /// <summary>The config of <paramref name="email"/>, signed in here with the first token.</summary>
    internal string Config(string email) => $"""
        [jmap]
        email = "{email}"
        base_url = "{Base}"

        [jmap.oauth]
        client_id = "ui-suite"
        refresh_token = "{Token(0)}"
        authorize_endpoint = "{Base}/authorize"
        token_endpoint = "{Base}/token"
        redirect_uri = "eu.allodia.mailcal://jmap-oauth"
        scopes = ["offline_access"]
        """;

    /// <summary>The id the app stores that account under.</summary>
    internal string AccountId(string email) => $"{email}@jmap:{Base["http://".Length..]}";

    private async Task ServeAsync()
    {
        while (!_stop.IsCancellationRequested)
        {
            TcpClient client;
            try
            {
                client = await _listener.AcceptTcpClientAsync(_stop.Token);
            }
            catch (Exception e) when (e is OperationCanceledException or SocketException or ObjectDisposedException)
            {
                return;
            }
            _ = Task.Run(() => Answer(client));
        }
    }

    private void Answer(TcpClient client)
    {
        using var _ = client;
        try
        {
            using var stream = client.GetStream();
            var asksForToken = ReadRequest(stream).StartsWith("POST /token ", StringComparison.Ordinal);
            var body = asksForToken
                ? $$"""{"access_token":"ui-suite-access","token_type":"Bearer","expires_in":3600,"refresh_token":"{{Token(Interlocked.Increment(ref _renewed))}}"}"""
                : string.Empty;
            var head = $"HTTP/1.1 {(asksForToken ? "200 OK" : "503 Service Unavailable")}\r\n"
                + $"Content-Type: application/json\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n";
            stream.Write(Encoding.ASCII.GetBytes(head + body));
        }
        catch (IOException)
        {
            // The app gave up on the answer.
        }
    }

    // The whole request: closing a socket with some of it unread resets the connection, and the
    // answer is lost with it.
    private static string ReadRequest(NetworkStream stream)
    {
        var request = new StringBuilder();
        var buffer = new byte[4096];
        while (!IsWhole(request.ToString()) && stream.Read(buffer) is var read and > 0)
        {
            request.Append(Encoding.ASCII.GetString(buffer, 0, read));
        }
        return request.ToString();
    }

    private static bool IsWhole(string request)
    {
        var end = request.IndexOf("\r\n\r\n", StringComparison.Ordinal);
        if (end < 0)
        {
            return false;
        }
        const string header = "content-length:";
        var length = request[..end].Split("\r\n")
            .FirstOrDefault(line => line.StartsWith(header, StringComparison.OrdinalIgnoreCase))?[header.Length..];
        return request.Length >= end + 4 + (length is null ? 0 : int.Parse(length, System.Globalization.CultureInfo.InvariantCulture));
    }

    public void Dispose()
    {
        _stop.Cancel();
        _listener.Dispose();
        _stop.Dispose();
    }
}
