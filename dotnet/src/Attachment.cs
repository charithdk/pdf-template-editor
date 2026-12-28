using System.Text.Json.Nodes;

namespace PdfTemplateEngine;

/// <summary>What a file has to do with the document that it's attached to.</summary>
public enum Relationship
{
    /// <summary>Nothing is said about it.</summary>
    Unspecified,

    /// <summary>The document was made from the file.</summary>
    Source,

    /// <summary>The file has the data that the document shows.</summary>
    Data,

    /// <summary>The file says the same in another form, such as an electronic invoice.</summary>
    Alternative,

    /// <summary>The file adds something.</summary>
    Supplement,
}

/// <summary>A file that a PDF carries along, without showing it on its pages.</summary>
/// <example>
/// <code>new Attachment("invoice.xml", xml) { Relationship = Relationship.Alternative }</code>
/// </example>
/// <param name="name">The name that people see, such as <c>invoice.xml</c>.</param>
/// <param name="content">What is in the file.</param>
public sealed class Attachment(string name, byte[] content)
{
    /// <summary>A file with this text, written as UTF-8.</summary>
    /// <param name="name">The name that people see, such as <c>invoice.xml</c>.</param>
    /// <param name="text">What is in the file.</param>
    public Attachment(string name, string text)
        : this(name, Json.Utf8(text)) { }

    /// <summary>The name that people see.</summary>
    public string Name { get; } = name;

    /// <summary>What the file is, for people who see it in a list.</summary>
    public string? Description { get; set; }

    /// <summary>What the file has to do with the document.</summary>
    public Relationship Relationship { get; set; }

    /// <summary>
    /// What kind of file it is, such as <c>application/pdf</c>. Without it, the ending of the name decides.
    /// </summary>
    public string? Type { get; set; }

    internal JsonNode ToJson() => new JsonObject
    {
        ["name"] = Name,
        ["content"] = Convert.ToBase64String(content),
        ["description"] = Description,
        ["relationship"] = Names.Of(Relationship),
        ["type"] = Type,
    };
}
