namespace BenchDriver;

/// Pure decision rules of the driver (unit-tested; no Win32 here).
public static class Rules
{
    public const int ScreenWidth = 1920, ScreenHeight = 1080;
    public const int RegionWidth = 60, RegionHeight = 24;
    public const string PlayNoEffectNote = "play click had no visible effect";

    /// Main-window title prefix per side; hidden helper windows (winit) have other titles.
    public static string TitlePrefix(string side) =>
        side == "csharp" ? "AirScout - Aircraft Scatter Prediction" : "AirScout-RS";

    /// A main window has the side's title prefix and a rect of non-zero width and height.
    public static bool IsMainWindow(string title, int w, int h, string prefix) =>
        title != null && w > 0 && h > 0 && title.StartsWith(prefix, StringComparison.Ordinal);

    /// Screen position of the Play button at 1920x1080, maximized.
    public static (int X, int Y) PlayClick(string side) => side == "csharp" ? (1706, 995) : (1844, 995);

    /// The program polls every 60 s by default; allow one missed poll. Never below 0.
    public static int MinFeedRequests(double measureS) => Math.Max(0, (int)Math.Floor(measureS / 60) - 1);

    public static bool LoadValid(int feedRequests, double measureS) => feedRequests >= MinFeedRequests(measureS);

    public static bool PixelsDiffer(int[] before, int[] after)
    {
        if (before.Length != after.Length) return true;
        for (int i = 0; i < before.Length; i++)
            if (before[i] != after[i]) return true;
        return false;
    }
}
