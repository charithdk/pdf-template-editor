using System.Text.Json;

namespace PdfTemplateEngine;

/// <summary>What kind of thing is wrong.</summary>
public enum ErrorCode
{
    /// <summary>The file isn't a usable template.</summary>
    InvalidTemplate,

    /// <summary>The template needs a newer version of this library.</summary>
    UnsupportedTemplate,

    /// <summary>The data doesn't fit the template's inputs.</summary>
    InvalidData,

    /// <summary>A font can't be used.</summary>
    InvalidFont,

    /// <summary>An image in the template can't be used.</summary>
    InvalidImage,

    /// <summary>The options don't make sense.</summary>
    InvalidOptions,
}

/// <summary>
/// Something is wrong with a template, its data or the options. The message says everything a log file needs.
/// </summary>
public sealed class PdfTemplateException : Exception
{
    internal PdfTemplateException(JsonElement error)
        : base(error.GetProperty("message").GetString())
    {
        Code = Names.Find<ErrorCode>(error.GetProperty("code"));
        Problems = error.TryGetProperty("problems", out var problems) ? Problem.List(problems) : [];
    }

    /// <summary>What kind of thing is wrong.</summary>
    public ErrorCode Code { get; }

    /// <summary>
    /// Everything that has to be fixed, for example to show each message next to a field. It's empty if the message is
    /// about the whole file or all of the data.
    /// </summary>
    public IReadOnlyList<Problem> Problems { get; }
}
