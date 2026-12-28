using System.Runtime.CompilerServices;

namespace PdfTemplateEngine.Tests;

/// <summary>What the tests for all languages share. <c>pnpm parity</c> makes the files in <c>out</c>.</summary>
internal static class Files
{
    private static readonly string Repository = Path.GetFullPath("../..", Folder());

    public static string Read(string path) => File.ReadAllText(Path.Combine(Repository, path));

    public static string Parity(string path) => Path.Combine(Repository, "parity", path);

    public static PdfTemplate Template(string name) => PdfTemplate.Load(Parity($"out/{name}.pdftemplate"));

    private static string Folder([CallerFilePath] string path = "") => Path.GetDirectoryName(path)!;
}
