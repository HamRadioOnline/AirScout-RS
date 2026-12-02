using BenchDriver;
using Xunit;

namespace BenchDriver.Tests;

public class RulesTests
{
    [Theory]
    [InlineData("AirScout-RS", 1920, 1080, "AirScout-RS", true)]
    [InlineData("AirScout-RS v1.4.5.1.003", 800, 600, "AirScout-RS", true)]
    [InlineData("Winit Thread Event Target", 1, 1, "AirScout-RS", false)]
    [InlineData("AirScout-RS", 0, 100, "AirScout-RS", false)]
    [InlineData("AirScout-RS", 100, 0, "AirScout-RS", false)]
    [InlineData("AirScout-RS", -5, 10, "AirScout-RS", false)]
    [InlineData("", 100, 100, "AirScout-RS", false)]
    [InlineData("My AirScout-RS", 100, 100, "AirScout-RS", false)]
    [InlineData("airscout-rs", 100, 100, "AirScout-RS", false)]
    [InlineData("AirScout - Aircraft Scatter Prediction - DL2ALF", 640, 480,
        "AirScout - Aircraft Scatter Prediction", true)]
    [InlineData("AirScout", 640, 480, "AirScout - Aircraft Scatter Prediction", false)]
    public void IsMainWindow(string title, int w, int h, string prefix, bool expected) =>
        Assert.Equal(expected, Rules.IsMainWindow(title, w, h, prefix));

    [Fact]
    public void IsMainWindowNullTitle() => Assert.False(Rules.IsMainWindow(null!, 10, 10, "x"));

    [Fact]
    public void TitlePrefixPerSide()
    {
        Assert.Equal("AirScout-RS", Rules.TitlePrefix("rust"));
        Assert.Equal("AirScout - Aircraft Scatter Prediction", Rules.TitlePrefix("csharp"));
    }

    [Fact]
    public void PlayClickPerSide()
    {
        Assert.Equal((1706, 995), Rules.PlayClick("csharp"));
        Assert.Equal((1844, 995), Rules.PlayClick("rust"));
    }

    [Theory]
    [InlineData(300, 4)]
    [InlineData(60, 0)]
    [InlineData(119, 0)]
    [InlineData(120, 1)]
    [InlineData(600, 9)]
    [InlineData(30, 0)]
    public void MinFeedRequests(double measureS, int expected) =>
        Assert.Equal(expected, Rules.MinFeedRequests(measureS));

    [Theory]
    [InlineData(4, 300, true)]
    [InlineData(5, 300, true)]
    [InlineData(3, 300, false)]
    [InlineData(0, 300, false)]
    [InlineData(0, 60, true)]
    [InlineData(1, 120, true)]
    [InlineData(0, 120, false)]
    public void LoadValid(int k, double measureS, bool expected) =>
        Assert.Equal(expected, Rules.LoadValid(k, measureS));

    [Fact]
    public void ClickVerifyDetectsChange()
    {
        Assert.False(Rules.PixelsDiffer(new[] { 1, 2, 3 }, new[] { 1, 2, 3 }));
        Assert.True(Rules.PixelsDiffer(new[] { 1, 2, 3 }, new[] { 1, 9, 3 }));
    }
}
