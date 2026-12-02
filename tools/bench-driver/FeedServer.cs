using System.Diagnostics;
using System.Net;

namespace BenchDriver;

/// Serves `GET /VirtualRadar/AircraftList.json` (the VRS default URL of both programs) on
/// `http://localhost:<port>/`. The bounding-box query (`fSBnd`, `fNBnd`, `fWBnd`, `fEBnd`) is
/// logged but ignored: every response carries all planes. Records the `Stopwatch` timestamp
/// of the first feed request (startup T2).
public sealed class FeedServer : IDisposable
{
    public const int DefaultPort = 7780;
    public const string FeedPath = "/VirtualRadar/AircraftList.json";

    readonly Feed feed;
    readonly HttpListener listener = new();
    readonly TextWriter? log;
    readonly DateTime start = DateTime.UtcNow;
    readonly object logLock = new();
    string? lastLoggedQuery;
    long firstRequestTs;
    int requests;
    int lastPlanesServed;
    Task? loop;

    public int Port { get; }
    public string Url => $"http://localhost:{Port}{FeedPath}";

    /// `Stopwatch.GetTimestamp()` of the first feed request, 0 while none arrived.
    public long FirstRequestTimestamp => Interlocked.Read(ref firstRequestTs);
    public int Requests => Volatile.Read(ref requests);
    public int LastPlanesServed => Volatile.Read(ref lastPlanesServed);

    public FeedServer(Feed feed, int port, TextWriter? log)
    {
        this.feed = feed;
        this.log = log;
        Port = port;
        listener.Prefixes.Add($"http://localhost:{port}/");
    }

    public void Start()
    {
        listener.Start();
        loop = Task.Run(Loop);
    }

    async Task Loop()
    {
        while (listener.IsListening)
        {
            HttpListenerContext ctx;
            try
            {
                ctx = await listener.GetContextAsync().ConfigureAwait(false);
            }
            catch (Exception) when (!listener.IsListening)
            {
                return;
            }
            catch (HttpListenerException)
            {
                continue;
            }
            _ = Task.Run(() => Handle(ctx));
        }
    }

    void Handle(HttpListenerContext ctx)
    {
        long ts = Stopwatch.GetTimestamp();
        var req = ctx.Request;
        var res = ctx.Response;
        try
        {
            string path = req.Url?.AbsolutePath ?? "";
            bool isFeed = req.HttpMethod == "GET" && string.Equals(path, FeedPath, StringComparison.OrdinalIgnoreCase);
            if (isFeed)
            {
                Interlocked.CompareExchange(ref firstRequestTs, ts, 0);
                Interlocked.Increment(ref requests);
                byte[] body = feed.ToUtf8(start, DateTime.UtcNow);
                Volatile.Write(ref lastPlanesServed, feed.Count);
                res.StatusCode = 200;
                res.ContentType = "application/json; charset=utf-8";
                res.ContentLength64 = body.Length;
                res.OutputStream.Write(body, 0, body.Length);
            }
            else
            {
                res.StatusCode = 404;
            }
            Log(req, isFeed ? feed.Count : -1);
        }
        catch (Exception e)
        {
            log?.WriteLine($"[feed] error: {e.Message}");
        }
        finally
        {
            try { res.Close(); } catch (Exception) { }
        }
    }

    /// One line per change of path or query, so a steady poll does not flood the log.
    void Log(HttpListenerRequest req, int planes)
    {
        if (log == null) return;
        string key = req.HttpMethod + " " + (req.Url?.PathAndQuery ?? "");
        lock (logLock)
        {
            if (key == lastLoggedQuery) return;
            lastLoggedQuery = key;
            double s = (DateTime.UtcNow - start).TotalSeconds;
            string what = planes >= 0 ? $"{planes} planes" : "404";
            log.WriteLine(string.Create(System.Globalization.CultureInfo.InvariantCulture,
                $"[feed] +{s:0.000}s {key} -> {what} (request {Requests})"));
            log.Flush();
        }
    }

    public void Dispose()
    {
        try { listener.Stop(); } catch (Exception) { }
        try { loop?.Wait(2000); } catch (Exception) { }
        listener.Close();
    }
}
