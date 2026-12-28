using System.Text;
using System.Text.RegularExpressions;

namespace PdfTemplateEngine.Tests;

/// <summary>What the README and the demo show has to work. The same code is in this file.</summary>
[Collection("Changes the current folder")]
public sealed class ReadmeTest : IDisposable
{
    private readonly string before = Directory.GetCurrentDirectory();
    private readonly DirectoryInfo folder = Directory.CreateTempSubdirectory();
    private readonly TextWriter console = Console.Out;

    public ReadmeTest()
    {
        File.Copy(Files.Parity("out/readme.pdftemplate"), Path.Combine(folder.FullName, "invoice.pdftemplate"));
        File.Copy(Files.Parity("images/logo.png"), Path.Combine(folder.FullName, "logo.png"));
        Directory.SetCurrentDirectory(folder.FullName);
    }

    public void Dispose()
    {
        Console.SetOut(console);
        Directory.SetCurrentDirectory(before);
        folder.Delete(recursive: true);
    }

    [Fact]
    public void Shows_the_code_of_the_other_tests()
    {
        static string Squeeze(string code) => Regex.Replace(code, @"\s+", " ");
        var here = Squeeze(Files.Read("dotnet/tests/ReadmeTest.cs"));
        var shown = Regex.Matches(Squeeze(Files.Read("dotnet/README.md")), "```csharp (using PdfTemplateEngine; )?(.*?) ```");
        Assert.Equal(2, shown.Count);
        Assert.All(shown, code => Assert.Contains(code.Groups[2].Value, here));
        foreach (var name in new[] { "open", "locked" })
        {
            var code = Squeeze(Files.Read($"parity/out/code/{name}/code.cs"));
            Assert.StartsWith("using PdfTemplateEngine; ", code);
            Assert.Contains(code["using PdfTemplateEngine; ".Length..], here);
        }
    }

    [Fact]
    public void Makes_a_PDF()
    {
        var template = PdfTemplate.Load("invoice.pdftemplate");
        var pdf = template.Render(new
        {
            Customer = new { Name = "Ada Lovelace" },
            Due = new DateOnly(2027, 1, 15),
            Paid = false,
            Logo = File.ReadAllBytes("logo.png"),
            Items = new[] { new { Name = "Pen", Price = 12.50m } },
        });
        File.WriteAllBytes("invoice.pdf", pdf);

        // The sample is the same data. The two PDFs only differ near their ends, where the time is.
        Assert.Equal(template.Render(template.Sample).Take(20_000), File.ReadAllBytes("invoice.pdf").Take(20_000));
    }

    [Fact]
    public void Lists_problems()
    {
        var template = PdfTemplate.Load("invoice.pdftemplate");
        var data = new Dictionary<string, object>
        {
            ["customer"] = new { name = "Ada Lovelace" },
            ["items"] = new object[] { new { name = "Pen", price = 1 }, new { name = "Ink", price = 2 }, new { name = "Paper" } },
        };
        var output = new StringWriter();
        Console.SetOut(output);

        foreach (var problem in template.Check(data))
        {
            Console.WriteLine($"{problem.Path}, {problem.Code}: {problem.Message}");
            // items[2].price, missing: items[2].price is missing
        }

        Assert.Contains($"// {output.ToString().TrimEnd()}\n", Files.Read("dotnet/README.md").ReplaceLineEndings("\n"));
    }

    /// <summary>This code is on the demo's page "Use elsewhere".</summary>
    [Fact]
    public void Makes_the_PDF_of_the_demo()
    {
        CopyCode("open");

        var template = PdfTemplate.Load("invoice.pdftemplate");
        var data = File.ReadAllBytes("invoice.json");
        var pdf = template.Render(data, new RenderOptions
        {
            Version = PdfVersion.Pdf20,
            Standards = [Standard.PdfA4f, Standard.PdfUA2],
            Date = new DateTimeOffset(2026, 12, 23, 10, 0, 0, TimeSpan.Zero),
            IncludeTemplate = true,
            Attachments = [new Attachment("data.json", data) { Relationship = Relationship.Data }],
        });
        File.WriteAllBytes("invoice.pdf", pdf);

        Assert.Equal(File.ReadAllBytes(Files.Parity("out/code/open/invoice.pdf")), File.ReadAllBytes("invoice.pdf"));
    }

    [Fact]
    public void Makes_the_locked_PDF_of_the_demo()
    {
        CopyCode("locked");
        Environment.SetEnvironmentVariable("PDF_PASSWORD", "secret");

        var template = PdfTemplate.Load("invoice.pdftemplate");
        var data = File.ReadAllBytes("invoice.json");
        var pdf = template.Render(data, new RenderOptions
        {
            Version = PdfVersion.Pdf17,
            Standards = [Standard.PdfUA1],
            Date = new DateTimeOffset(2026, 12, 23, 10, 0, 0, TimeSpan.Zero),
            Password = Environment.GetEnvironmentVariable("PDF_PASSWORD")!,
            Permissions = [Permission.Print, Permission.FillIn],
        });
        File.WriteAllBytes("invoice.pdf", pdf);

        // Locked PDFs are different every time.
        Assert.Contains("/Encrypt", Encoding.Latin1.GetString(File.ReadAllBytes("invoice.pdf")));
    }

    private static void CopyCode(string name)
    {
        foreach (var file in new[] { "invoice.pdftemplate", "invoice.json" })
        {
            File.Copy(Files.Parity($"out/code/{name}/{file}"), file, overwrite: true);
        }
    }
}

[CollectionDefinition("Changes the current folder", DisableParallelization = true)]
public class ChangesTheCurrentFolder;
