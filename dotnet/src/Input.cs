using System.Text.Json;

namespace PdfTemplateEngine;

/// <summary>What the data has to contain for an input.</summary>
public enum InputType
{
    /// <summary>Any text or number.</summary>
    Text,

    /// <summary>A number, or a text such as <c>1234.50</c>.</summary>
    Number,

    /// <summary>A date with or without a time, or a text such as <c>2026-12-24</c>.</summary>
    Date,

    /// <summary>True or false.</summary>
    Boolean,

    /// <summary>
    /// The content of a PNG, JPEG or SVG file as a byte array or Base64, the text of an SVG file, or the name of an image
    /// in the template.
    /// </summary>
    Image,

    /// <summary>A list of objects, which have a value for each of the <see cref="Input.Fields"/>.</summary>
    List,
}

/// <summary>Something the template needs from the data.</summary>
/// <param name="Name">
/// Dots group values: <c>customer.name</c> is the property <c>name</c> of the object <c>customer</c> in the data.
/// </param>
/// <param name="Type">The type of its value.</param>
/// <param name="Required">Whether there has to be a value. A required list needs at least one entry.</param>
/// <param name="Fields">What each entry of a list contains. It's empty for other types.</param>
public sealed record Input(string Name, InputType Type, bool Required, IReadOnlyList<Input> Fields)
{
    internal static IReadOnlyList<Input> List(JsonElement found) => Json.List(found, input => new Input(
        input.GetProperty("name").GetString()!,
        Names.Find<InputType>(input.GetProperty("type")),
        input.TryGetProperty("required", out var required) && required.GetBoolean(),
        input.TryGetProperty("fields", out var fields) ? List(fields) : []));
}
