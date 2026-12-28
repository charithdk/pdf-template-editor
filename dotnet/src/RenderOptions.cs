using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text.Json.Nodes;

namespace PdfTemplateEngine;

/// <summary>Standards that a PDF can meet: PDF/A for archives, PDF/UA for people who use screen readers.</summary>
public enum Standard
{
    /// <summary>PDF/A-3a, for PDF 1.7.</summary>
    PdfA3a,

    /// <summary>PDF/A-4, for PDF 2.0.</summary>
    PdfA4,

    /// <summary>PDF/A-4f, which is what PDF/A-4 is called with attached files.</summary>
    PdfA4f,

    /// <summary>PDF/UA-1, for PDF 1.7.</summary>
    PdfUA1,

    /// <summary>PDF/UA-2, for PDF 2.0.</summary>
    PdfUA2,
}

/// <summary>PDF versions that can be written.</summary>
public enum PdfVersion
{
    /// <summary>1.7, which almost all programs write and can open.</summary>
    Pdf17,

    /// <summary>2.0, the newest version.</summary>
    Pdf20,
}

/// <summary>What people can do with a PDF.</summary>
public enum Permission
{
    /// <summary>Print it.</summary>
    Print,

    /// <summary>Print it, but only in low quality.</summary>
    PrintDraft,

    /// <summary>Copy text and images.</summary>
    Copy,

    /// <summary>Change the document.</summary>
    Change,

    /// <summary>Add comments.</summary>
    Comment,

    /// <summary>Fill in and sign fields.</summary>
    FillIn,

    /// <summary>Insert, delete and turn pages.</summary>
    ArrangePages,
}

/// <summary>How to write a PDF.</summary>
/// <example>
/// <code>new RenderOptions { Standards = [Standard.PdfA3a, Standard.PdfUA1] }</code>
/// </example>
public sealed class RenderOptions
{
    private string? password;
    private string? ownerPassword;

    /// <summary>Standards that the PDF has to meet.</summary>
    public IReadOnlyCollection<Standard> Standards { get; set; } = [];

    /// <summary>The PDF version. Without it, 1.7, or what the standards need.</summary>
    public PdfVersion? Version { get; set; }

    /// <summary>
    /// When the PDF says it was made. Without it, that is now. Everything else being equal, the same date gives the same
    /// file, byte for byte, unless it's locked. Fractions of a second are left out.
    /// </summary>
    public DateTimeOffset? Date { get; set; }

    /// <summary>
    /// Attaches the template file to the PDF. To change the template later, open the PDF in the editor.
    /// </summary>
    public bool IncludeTemplate { get; set; }

    /// <summary>
    /// Files that only this PDF gets, such as the data of an invoice as XML. PDF/A-4 allows none, but PDF/A-4f does.
    /// </summary>
    public IReadOnlyCollection<Attachment> Attachments { get; set; } = [];

    /// <summary>
    /// People need this password to open the PDF, which is encrypted with AES-256. PDF/A doesn't allow passwords.
    /// </summary>
    /// <exception cref="ArgumentNullException">
    /// It is null, which often means that somebody forgot a setting. That must not lead to a PDF that everybody can open.
    /// Leave it out if the PDF doesn't need one.
    /// </exception>
    [DisallowNull]
    public string? Password
    {
        get => password;
        set => password = Given(value);
    }

    /// <summary>
    /// What people can do with the PDF. Without this option, that is everything. PDF programs follow it, but it's no
    /// protection against somebody who writes a program of their own.
    /// </summary>
    public IReadOnlyCollection<Permission>? Permissions { get; set; }

    /// <summary>
    /// People who open the PDF with this password can do everything with it, whatever <see cref="Permissions"/> says.
    /// Without it, nobody can.
    /// </summary>
    /// <exception cref="ArgumentNullException">It is null. Leave it out if the PDF doesn't need one.</exception>
    [DisallowNull]
    public string? OwnerPassword
    {
        get => ownerPassword;
        set => ownerPassword = Given(value);
    }

    /// <summary>
    /// Only for tests: a PDF that is locked with random numbers that everybody knows isn't safe.
    /// </summary>
    internal byte[]? Random { get; set; }

    private static string Given(string? password, [CallerMemberName] string name = "") =>
        password ?? throw new ArgumentNullException(name, "Leave the password out if the PDF doesn't need one.");

    internal byte[] ToJson()
    {
        var date = (Date ?? DateTimeOffset.UtcNow).UtcDateTime;
        var isLocked = Password is not null || Permissions is not null || OwnerPassword is not null;
        var options = new JsonObject
        {
            ["date"] = date.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture),
            ["standards"] = Json.List(Standards, standard => Names.Of(standard)),
            ["version"] = Version is { } version ? Names.Of(version) : null,
            ["includeTemplate"] = IncludeTemplate,
            ["attachments"] = Json.List(Attachments, attachment => attachment.ToJson()),
            ["password"] = Password,
            ["permissions"] = Permissions is null ? null : Json.List(Permissions, permission => Names.Of(permission)),
            ["ownerPassword"] = OwnerPassword,
            // The engine has no source of random numbers.
            ["random"] = isLocked ? Convert.ToBase64String(Random ?? RandomNumberGenerator.GetBytes(32)) : null,
        };
        return Json.Utf8(options.ToJsonString());
    }
}
