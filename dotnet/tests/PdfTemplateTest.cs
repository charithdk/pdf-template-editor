using System.IO.Compression;
using System.Text;
using System.Text.Json.Nodes;

namespace PdfTemplateEngine.Tests;

public class PdfTemplateTest
{
    private static readonly PdfTemplate Template = Files.Template("invoice");
    private static readonly DateTimeOffset Date = new(2026, 12, 24, 12, 0, 0, TimeSpan.Zero);
    private static readonly RenderOptions Options = new() { Date = Date };

    private static string Text(byte[] pdf) => Encoding.Latin1.GetString(pdf);

    [Fact]
    public void Describes_the_template()
    {
        Assert.Equal("Invoice", Template.Title);
        Assert.Equal(
            ["invoice.number", "invoice.date", "customer.name", "customer.address", "items", "total", "paid", "note"],
            Template.Inputs.Select(input => input.Name));
        Assert.True(Template.Inputs[0].Required);
        Assert.False(Template.Inputs[3].Required);
        var items = Template.Inputs[4];
        Assert.Equal(InputType.List, items.Type);
        Assert.Equal(
            "description: Text, quantity: Number, price: Number, amount: Number",
            string.Join(", ", items.Fields.Select(field => $"{field.Name}: {field.Type}")));
        Assert.Equal("Harbour Books Ltd", (string?)Template.Sample["customer"]!["name"]);
    }

    [Fact]
    public void The_sample_can_be_changed()
    {
        Template.Sample["customer"]!["name"] = "Somebody else";
        Assert.Equal("Harbour Books Ltd", (string?)Template.Sample["customer"]!["name"]);
    }

    [Fact]
    public void Loads_files_streams_and_bytes()
    {
        var file = File.ReadAllBytes(Files.Parity("out/invoice.pdftemplate"));
        var pdf = Template.Render(Template.Sample, Options);
        Assert.StartsWith("%PDF-1.7", Text(pdf));
        foreach (var other in new[] { PdfTemplate.Load(file), PdfTemplate.Load(new MemoryStream(file)) })
        {
            Assert.Equal(pdf, other.Render(other.Sample, Options));
        }
        Assert.Throws<FileNotFoundException>(() => PdfTemplate.Load("there-is-no-such.pdftemplate"));
    }

    [Fact]
    public void Refuses_other_files()
    {
        var error = Assert.Throws<PdfTemplateException>(() => PdfTemplate.Load([1, 2, 3]));
        Assert.Equal(ErrorCode.InvalidTemplate, error.Code);
        Assert.Equal("This isn't a .pdftemplate file, or it's damaged.", error.Message);
        Assert.Empty(error.Problems);
    }

    [Fact]
    public void Refuses_templates_with_damaged_images()
    {
        var damaged = new MemoryStream();
        using (var before = ZipFile.OpenRead(Files.Parity("out/certificate.pdftemplate")))
        using (var after = new ZipArchive(damaged, ZipArchiveMode.Create, leaveOpen: true))
        {
            foreach (var entry in before.Entries)
            {
                using var from = new BinaryReader(entry.Open());
                using var to = after.CreateEntry(entry.FullName).Open();
                to.Write(from.ReadBytes(entry.FullName.StartsWith("images/") ? 20 : (int)entry.Length));
            }
        }
        var error = Assert.Throws<PdfTemplateException>(() => PdfTemplate.Load(damaged.ToArray()));
        Assert.Equal(ErrorCode.InvalidImage, error.Code);
        Assert.Equal("This PNG image is damaged.", error.Message);
    }

    private sealed record Customer(string Name);

    private sealed record Line(string Description, int Quantity, decimal Price, decimal Amount);

    [Fact]
    public void Takes_objects_and_JSON()
    {
        var data = new
        {
            Invoice = new { Number = "2026-0142", Date = new DateOnly(2026, 12, 22) },
            Customer = new Customer("Harbour Books Ltd"),
            Items = new[] { new Line("Poster, A2", 12, 9.50m, 114m) },
            Total = 114m,
            Paid = false,
        };
        const string json = """
            {
              "invoice": { "number": "2026-0142", "date": "2026-12-22" }, "customer": { "name": "Harbour Books Ltd" },
              "items": [{ "description": "Poster, A2", "quantity": 12, "price": 9.50, "amount": 114 }], "total": 114, "paid": false
            }
            """;
        Assert.Equal(Template.Render(json, Options), Template.Render(data, Options));
        Assert.Equal(Template.Render(json, Options), Template.Render(JsonNode.Parse(json)!, Options));
    }

    [Fact]
    public void Checks_data_without_making_a_PDF()
    {
        Assert.Empty(Template.Check(Template.Sample));
        Assert.Equal("customer.name is missing", Template.Check(new { })[2].ToString());
        Assert.Equal("invalid-data", Template.Check("[]")[0].Code);
        var problem = Assert.Single(Template.Check(new { Template.Sample }), problem => problem.Path == "total");
        Assert.Equal(new Problem("total", "missing", "total is missing"), problem);
        Assert.Contains("total must be a number, but it is \"NaN\"", Template.Check(new { total = double.NaN }).Select(found => found.Message));
    }

    [Fact]
    public void Says_what_makes_PDFs_hard_to_read()
    {
        var review = Template.Review();
        Assert.Equal(Enum.GetValues<Standard>(), review.Standards);
        Assert.Empty(review.Findings);

        var faults = Files.Template("faults").Review();
        Assert.Equal([Standard.PdfA3a, Standard.PdfA4, Standard.PdfA4f], faults.Standards);
        var title = faults.Findings[0];
        Assert.Equal(("title", "missing-title", FindingLevel.Error), (title.Path, title.Code, title.Level));
        Assert.Equal([Standard.PdfUA1, Standard.PdfUA2], title.Standards);
        var faint = faults.Findings.Where(finding => finding.Code == "low-contrast").ToList();
        Assert.All(faint, finding => Assert.True(finding is { Level: FindingLevel.Warning, SuggestedColor: not null }));
        Assert.Contains(faint, finding => finding.Style == "note");
    }

    [Fact]
    public void Works_again_after_a_mistake()
    {
        var error = Assert.Throws<PdfTemplateException>(() => Template.Render(new { }));
        Assert.Equal(ErrorCode.InvalidData, error.Code);
        Assert.Equal(new Problem("customer.name", "missing", "customer.name is missing"), error.Problems[2]);
        Assert.True(Template.Render(Template.Sample).Length > 10_000);
    }

    [Fact]
    public void Works_in_many_threads_at_once()
    {
        var letter = Files.Template("letter");
        var expected = new[] { Template, letter }.Select(one => one.Render(one.Sample, Options)).ToArray();
        Parallel.For(0, 60, new() { MaxDegreeOfParallelism = 16 }, i =>
        {
            var one = i % 2 == 0 ? Template : letter;
            Assert.Equal(expected[i % 2], one.Render(one.Sample, Options));
        });
        Assert.InRange(EnginePool.Idle.Count, 0, Environment.ProcessorCount);
    }

    [Fact]
    public void Locks_each_PDF_with_a_key_of_its_own()
    {
        var options = new RenderOptions { Date = Date, Password = "secret", Permissions = [Permission.Print] };
        var pdf = Template.Render(Template.Sample, options);
        Assert.Contains("/Encrypt ", Text(pdf));
        Assert.NotEqual(pdf, Template.Render(Template.Sample, options));
    }

    [Fact]
    public void Refuses_passwords_that_somebody_forgot()
    {
        Assert.Throws<ArgumentNullException>("Password", () => new RenderOptions { Password = null! });
        var error = Assert.Throws<ArgumentNullException>("OwnerPassword", () => new RenderOptions { OwnerPassword = null! });
        Assert.StartsWith("Leave the password out if the PDF doesn't need one.", error.Message);
    }

    [Fact]
    public void Attaches_files()
    {
        byte[] Render(Attachment file) => Template.Render(Template.Sample, new() { Date = Date, Attachments = [file] });
        var pdf = Render(new("invoice.xml", "<invoice/>") { Relationship = Relationship.Alternative });
        Assert.Contains("stream\n<invoice/>\nendstream", Text(pdf));
        Assert.Equal(pdf, Render(new("invoice.xml", "<invoice/>"u8.ToArray()) { Relationship = Relationship.Alternative }));
        Assert.NotEqual(pdf, Render(new("invoice.xml", "<invoice/>")));
    }

    [Fact]
    public void Dates_can_have_any_time_zone()
    {
        var pdf = Template.Render(Template.Sample, Options);
        Assert.Equal(pdf, Template.Render(Template.Sample, new() { Date = Date.ToOffset(TimeSpan.FromHours(9)) }));
        Assert.Equal(pdf, Template.Render(Template.Sample, new() { Date = Date.LocalDateTime.AddMilliseconds(3) }));
    }

    [Fact]
    public void Replaces_an_engine_that_failed()
    {
        var file = File.ReadAllBytes(Files.Parity("out/invoice.pdftemplate"));
        Engine? used = null;
        var error = Assert.Throws<InvalidOperationException>(() => EnginePool.Use(file, engine =>
        {
            used = engine;
            // There is no reply at this address.
            return engine.Call(() => 0);
        }));
        Assert.StartsWith("The PDF engine failed.", error.Message);
        Assert.NotNull(error.InnerException);
        // The tests of the other classes run at the same time.
        lock (EnginePool.Idle) Assert.DoesNotContain(used, EnginePool.Idle);
        Assert.StartsWith("%PDF", Text(Template.Render(Template.Sample)));
    }
}
