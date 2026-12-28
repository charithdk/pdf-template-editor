using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace PdfTemplateEngine.Tests;

public class JsonTest
{
    private static string Write(object data) => Encoding.UTF8.GetString(Json.Write(data));

    /// <summary>The texts come from <c>JSON.stringify</c>.</summary>
    [Theory]
    [InlineData(0.1, "0.1")]
    [InlineData(0.1 + 0.2, "0.30000000000000004")]
    [InlineData(2e-3, "0.002")]
    [InlineData(1250.0, "1250")]
    [InlineData(-12.5, "-12.5")]
    [InlineData(-0.0, "0")]
    [InlineData(2e23, "2e+23")]
    [InlineData(1e15, "1000000000000000")]
    [InlineData(1e20, "100000000000000000000")]
    [InlineData(-1.2345e20, "-123450000000000000000")]
    [InlineData(1e21, "1e+21")]
    [InlineData(1e-6, "0.000001")]
    [InlineData(-1.25e-5, "-0.0000125")]
    [InlineData(1.5e-7, "1.5e-7")]
    [InlineData(9007199254740992.0, "9007199254740992")]
    [InlineData(9671406556917033397649408.0, "9.671406556917033e+24")]
    [InlineData(double.Epsilon, "5e-324")]
    [InlineData(-double.MaxValue, "-1.7976931348623157e+308")]
    public void Writes_numbers_like_JavaScript(double number, string json) => Assert.Equal(json, Write(number));

    [Fact]
    public void Writes_other_numbers_as_they_are()
    {
        Assert.Equal("[0.1,16777216,0.00001]", Write(new[] { 0.1f, 16777216f, 1e-5f }));
        Assert.Equal("-9223372036854775808", Write(long.MinValue));
        Assert.Equal("[12.50,-0.10,79228162514264337593543950335]", Write(new[] { 12.50m, -0.10m, decimal.MaxValue }));
    }

    [Fact]
    public void Follows_neither_the_language_nor_the_country()
    {
        var before = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = new("de-DE");
            Assert.Equal("[-0.5,1e-7,12.50]", Write(new object[] { -0.5, 1e-7, 12.50m }));
        }
        finally
        {
            CultureInfo.CurrentCulture = before;
        }
    }

    private enum Size { Small, ExtraLarge }

    private sealed record Item(string Name, decimal? UnitPrice, Size Size);

    [Fact]
    public void Writes_objects_dictionaries_and_lists()
    {
        Assert.Equal("{}", Write(new { }));
        Assert.Equal("[]", Write(new List<int>()));
        Assert.Equal("""{"dueDate":null,"paid":true}""", Write(new { DueDate = (DateTime?)null, Paid = true }));
        // The keys of a dictionary are names already.
        var data = new Dictionary<string, object?> { ["Items"] = new[] { new Item("A", 1.50m, Size.ExtraLarge) }, ["b"] = null };
        Assert.Equal("""{"Items":[{"name":"A","unitPrice":1.50,"size":"ExtraLarge"}],"b":null}""", Write(data));
        Assert.Equal("""{"A":[1.50,true]}""", Write(JsonNode.Parse("""{ "A": [1.50, true] }""")!));
        Assert.Equal("""{"A":1.50}""", Write(JsonDocument.Parse("""{"A":1.50}""")));
    }

    [Fact]
    public void Takes_JSON_as_it_is()
    {
        object text = """{ "a": 1.50 }""";
        Assert.Equal(text, Write(text));
        Assert.Equal(text, Write("""{ "a": 1.50 }"""u8.ToArray()));
        Assert.Throws<ArgumentNullException>(() => Write(null!));
    }

    [Fact]
    public void Writes_any_text()
    {
        const string text = "\"a\\b\"\n\0 é日😀";
        Assert.Equal(text, JsonDocument.Parse(Write(new[] { text })).RootElement[0].GetString());
        // Half of a letter that was cut off.
        Assert.Equal("\ufffd-\ufffd", JsonDocument.Parse(Write(new[] { "\ud83d-\ude00" })).RootElement[0].GetString());
    }

    [Fact]
    public void Writes_dates_as_they_are_on_the_clock()
    {
        var evening = new DateTime(2026, 12, 24, 18, 30, 5);
        Assert.Equal("\"2026-12-24\"", Write(new DateOnly(2026, 12, 24)));
        Assert.Equal("\"2026-12-24T18:30:05\"", Write(evening));
        Assert.StartsWith("\"2026-12-24T18:30:05", Write(DateTime.SpecifyKind(evening, DateTimeKind.Local)));
        Assert.Equal("\"2026-12-24T18:30:05Z\"", Write(DateTime.SpecifyKind(evening, DateTimeKind.Utc)));
        Assert.Equal("\"2026-12-24T18:30:05+09:00\"", Write(new DateTimeOffset(evening, TimeSpan.FromHours(9))));
    }

    [Fact]
    public void Writes_files_as_Base64()
    {
        byte[] file = [0x89, (byte)'P', (byte)'N', (byte)'G', 13];
        Assert.Equal("""{"logo":"iVBORw0="}""", Write(new { logo = file }));
        Assert.Equal("""{"logo":"iVBORw0="}""", Write(new { logo = file.AsMemory() }));
    }

    /// <summary>The engine says what is wrong with these.</summary>
    [Fact]
    public void Writes_what_is_no_number_as_text() =>
        Assert.Equal("""["NaN","-Infinity","Infinity"]""", Write(new object[] { double.NaN, float.NegativeInfinity, double.PositiveInfinity }));

    [Fact]
    public void Refuses_objects_that_contain_themselves()
    {
        var data = new Dictionary<string, object>();
        data["again"] = data;
        Assert.Throws<JsonException>(() => Write(data));
    }
}
