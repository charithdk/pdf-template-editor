using System.Text.Json;

namespace PdfTemplateEngine;

/// <summary>One thing to fix.</summary>
/// <param name="Path">Where it is: <c>items[2].price</c> in data, <c>body[4].rows[1]</c> in a template.</param>
/// <param name="Code">
/// What is wrong. In data, that is <c>missing</c>, <c>wrong-type</c>, <c>bad-image</c>, <c>missing-letter</c>,
/// <c>bad-barcode</c>, <c>bad-value</c> or <c>too-long</c>.
/// </param>
/// <param name="Message">What is wrong as an English sentence, without a full stop at its end.</param>
public record Problem(string Path, string Code, string Message)
{
    private protected Problem(JsonElement found)
        : this(
            found.GetProperty("path").GetString()!,
            found.GetProperty("code").GetString()!,
            found.GetProperty("message").GetString()!)
    { }

    /// <summary>The message.</summary>
    public override string ToString() => Message;

    internal static IReadOnlyList<Problem> List(JsonElement found) => Json.List(found, problem => new Problem(problem));
}

/// <summary>How bad a <see cref="Finding"/> is.</summary>
public enum FindingLevel
{
    /// <summary>
    /// The template can't make a PDF that meets the <see cref="Finding.Standards"/>, or none at all if there are no
    /// standards.
    /// </summary>
    Error,

    /// <summary>
    /// It can, but either not with all data, if there are <see cref="Finding.Standards"/>, or some people have trouble
    /// with the PDF.
    /// </summary>
    Warning,
}

/// <summary>Something in a template that should be better.</summary>
public sealed record Finding : Problem
{
    internal Finding(JsonElement found)
        : base(found)
    {
        Level = Names.Find<FindingLevel>(found.GetProperty("level"));
        Standards = Json.List(found.GetProperty("standards"), Names.Find<Standard>);
        AlsoAt = found.TryGetProperty("alsoAt", out var more) ? Json.List(more, place => place.GetString()!) : [];
        SuggestedColor = found.TryGetProperty("suggestedColor", out var color) ? color.GetString() : null;
        Style = found.TryGetProperty("style", out var style) ? style.GetString() : null;
    }

    /// <summary>How bad it is.</summary>
    public FindingLevel Level { get; }

    /// <summary>The standards that it's about. If there are none, it's about all PDFs.</summary>
    public IReadOnlyList<Standard> Standards { get; }

    /// <summary>More places with the same problem. The first one is <see cref="Problem.Path"/>.</summary>
    public IReadOnlyList<string> AlsoAt { get; }

    /// <summary>
    /// For text that is hard to read: the nearest shade of its colour that is easy to read, such as <c>#757575</c>.
    /// </summary>
    public string? SuggestedColor { get; }

    /// <summary>The style that this colour comes from, if text in this style is hard to read everywhere.</summary>
    public string? Style { get; }

    /// <summary>The message.</summary>
    public override string ToString() => Message;
}

/// <summary>What the PDFs from a template are like.</summary>
public sealed record Review
{
    internal Review(JsonElement found)
    {
        Standards = Json.List(found.GetProperty("standards"), Names.Find<Standard>);
        Findings = Json.List(found.GetProperty("findings"), finding => new Finding(finding));
    }

    /// <summary>
    /// The standards that they can meet. For <see cref="Standard.PdfA4f"/>, they also need at least one attached file.
    /// </summary>
    public IReadOnlyList<Standard> Standards { get; }

    /// <summary>
    /// What stands in the way of the others, and what makes the PDFs hard to read for some people. The worst is first.
    /// </summary>
    public IReadOnlyList<Finding> Findings { get; }
}
