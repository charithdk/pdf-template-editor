using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace PdfTemplateEngine;

/// <summary>
/// Reads what the engine says, and writes the data for it in the same way as the libraries for the other languages.
/// </summary>
internal static class Json
{
    private static JsonSerializerOptions? options;

    public static JsonElement Read(byte[] json)
    {
        using var document = JsonDocument.Parse(json);
        return document.RootElement.Clone();
    }

    public static IReadOnlyList<T> List<T>(JsonElement array, Func<JsonElement, T> read) =>
        Array.AsReadOnly(array.EnumerateArray().Select(read).ToArray());

    public static JsonArray List<T>(IEnumerable<T> values, Func<T, JsonNode?> write) => new(values.Select(write).ToArray());

    /// <summary>As in the other languages, half of a letter that was cut off isn't printed.</summary>
    public static byte[] Utf8(string text) => Encoding.UTF8.GetBytes(text);

    [RequiresUnreferencedCode("Looks at the properties of the data.")]
    [RequiresDynamicCode("Looks at the properties of the data.")]
    public static byte[] Write(object data)
    {
        ArgumentNullException.ThrowIfNull(data);
        options ??= new()
        {
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
            // This only finds objects that contain themselves. If the data is just nested too deeply, the engine says that.
            MaxDepth = 200,
            Converters = { new JsonStringEnumConverter(), new Doubles(), new Floats() },
        };
        return data switch
        {
            string json => Utf8(json),
            byte[] json => json,
            _ => JsonSerializer.SerializeToUtf8Bytes(data, data.GetType(), options),
        };
    }

    /// <summary>Writes a number with as few digits as it takes to tell it from all others, exactly like JavaScript.</summary>
    private static void WriteNumber(Utf8JsonWriter writer, double value, string text)
    {
        if (!double.IsFinite(value))
        {
            // JSON doesn't have it. As text, the engine says what's wrong with it.
            writer.WriteStringValue(text);
        }
        else
        {
            writer.WriteRawValue(value == 0 ? "0" : Digits(text), skipInputValidation: true);
        }
    }

    private static string Digits(string text)
    {
        if (text.Split('E') is not [var number, var exponent]) return text;
        var sign = number.StartsWith('-') ? "-" : "";
        var digits = number.TrimStart('-').Replace(".", "");
        // Where the decimal point goes, counted from the first digit.
        var point = int.Parse(exponent, CultureInfo.InvariantCulture) + 1;
        if (point is > 0 and <= 21) return sign + digits.PadRight(point, '0');
        if (point is > -6 and <= 0) return $"{sign}0.{new string('0', -point)}{digits}";
        var fraction = digits.Length > 1 ? $".{digits[1..]}" : "";
        return $"{sign}{digits[0]}{fraction}e{(point > 0 ? "+" : "")}{(point - 1).ToString(CultureInfo.InvariantCulture)}";
    }

    private sealed class Doubles : JsonConverter<double>
    {
        public override double Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
            throw new NotSupportedException();

        public override void Write(Utf8JsonWriter writer, double value, JsonSerializerOptions options) =>
            WriteNumber(writer, value, value.ToString("R", CultureInfo.InvariantCulture));
    }

    private sealed class Floats : JsonConverter<float>
    {
        public override float Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
            throw new NotSupportedException();

        public override void Write(Utf8JsonWriter writer, float value, JsonSerializerOptions options) =>
            WriteNumber(writer, value, value.ToString("R", CultureInfo.InvariantCulture));
    }
}
