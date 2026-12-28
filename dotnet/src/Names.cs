using System.Text.Json;

namespace PdfTemplateEngine;

/// <summary>What the engine calls the values of the enums.</summary>
internal static class Names
{
    public static string Of(Standard standard) => standard switch
    {
        Standard.PdfA3a => "PDF/A-3a",
        Standard.PdfA4 => "PDF/A-4",
        Standard.PdfA4f => "PDF/A-4f",
        Standard.PdfUA1 => "PDF/UA-1",
        Standard.PdfUA2 => "PDF/UA-2",
        _ => standard.ToString(),
    };

    public static string Of(PdfVersion version) => version switch
    {
        PdfVersion.Pdf17 => "1.7",
        PdfVersion.Pdf20 => "2.0",
        _ => version.ToString(),
    };

    /// <summary><c>PrintDraft</c> is <c>print-draft</c>.</summary>
    public static string Of(Enum value) => JsonNamingPolicy.KebabCaseLower.ConvertName(value.ToString());

    /// <summary><c>print-draft</c> is <c>PrintDraft</c>, and <c>PDF/A-3a</c> is <c>PdfA3a</c>.</summary>
    public static T Find<T>(JsonElement name)
        where T : struct, Enum => Enum.Parse<T>(name.GetString()!.Replace("-", "").Replace("/", ""), ignoreCase: true);
}
