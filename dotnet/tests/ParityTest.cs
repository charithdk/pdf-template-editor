using System.Collections.Concurrent;
using System.Globalization;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace PdfTemplateEngine.Tests;

/// <summary>Every library has to make exactly the same PDFs and messages.</summary>
public class ParityTest
{
    private static readonly JsonElement List = JsonDocument.Parse(Files.Read("parity/cases.json")).RootElement;
    private static readonly JsonObject Expected = JsonNode.Parse(Files.Read("parity/expected.json"))!.AsObject();
    private static readonly ConcurrentDictionary<string, PdfTemplate> Templates = new();

    private static IEnumerable<JsonElement> Cases => List.GetProperty("cases").EnumerateArray();

    public static TheoryData<string> Names => new(Cases.Select(one => Text(one, "name")!));

    [Theory]
    [MemberData(nameof(Names))]
    public void Same_result_as_JavaScript(string name)
    {
        var one = Cases.Single(one => Text(one, "name") == name);
        var template = Templates.GetOrAdd(Text(one, "template")!, Files.Template);
        var found = one.TryGetProperty("review", out _) ? Describe(template.Review()) : Run(template, one);
        Assert.True(JsonNode.DeepEquals(Expected[name], found), $"Expected {Expected[name]}, but got {found}");
    }

    private static string? Text(JsonElement given, string name) =>
        given.TryGetProperty(name, out var value) ? value.GetString() : null;

    private static JsonObject Run(PdfTemplate template, JsonElement one)
    {
        var json = Text(one, "file") is { } file ? Files.Read($"parity/{file}")
            : one.TryGetProperty("data", out var data) ? DataOf(data)
            : template.Sample.ToJsonString();
        IReadOnlyList<Problem>? problems = null;
        try
        {
            problems = template.Check(json);
        }
        catch (PdfTemplateException)
        {
            // Both refuse templates with a fault.
        }
        try
        {
            var pdf = template.Render(json, Options(one));
            Assert.Equal([], problems!);
            return new() { ["sha256"] = Convert.ToHexString(SHA256.HashData(pdf)).ToLowerInvariant() };
        }
        catch (PdfTemplateException e)
        {
            if (e.Code == ErrorCode.InvalidData && e.Problems.Count > 0) Assert.Equal(e.Problems, problems);
            return new()
            {
                ["error"] = new JsonObject
                {
                    ["code"] = PdfTemplateEngine.Names.Of(e.Code),
                    ["message"] = e.Message,
                    ["problems"] = Json.List(e.Problems, Describe),
                },
            };
        }
    }

    private static string DataOf(JsonElement data)
    {
        var json = data.GetRawText();
        // A text is JSON itself. One has half of a letter, which GetString doesn't take.
        return data.ValueKind == JsonValueKind.String ? Regex.Unescape(json[1..^1]) : json;
    }

    private static RenderOptions Options(JsonElement one)
    {
        // Locked PDFs need random numbers. Here they are always the same.
        var random = new byte[32];
        Array.Fill<byte>(random, 7);
        var options = new RenderOptions
        {
            Date = DateTimeOffset.Parse(Text(List, "date")!, CultureInfo.InvariantCulture),
            Random = random,
        };
        if (!one.TryGetProperty("options", out var given)) return options;
        foreach (var option in given.EnumerateObject())
        {
            var value = option.Value;
            switch (option.Name)
            {
                case "version":
                    options.Version = value.GetString() == "2.0" ? PdfVersion.Pdf20 : PdfVersion.Pdf17;
                    break;
                case "standards":
                    options.Standards = All<Standard>(value);
                    break;
                case "includeTemplate":
                    options.IncludeTemplate = value.GetBoolean();
                    break;
                case "attachments":
                    options.Attachments = value.EnumerateArray().Select(Attachment).ToArray();
                    break;
                case "password":
                    options.Password = value.GetString()!;
                    break;
                case "permissions":
                    options.Permissions = All<Permission>(value);
                    break;
                case "ownerPassword":
                    options.OwnerPassword = value.GetString()!;
                    break;
                default:
                    throw new NotSupportedException(option.Name);
            }
        }
        return options;
    }

    private static Attachment Attachment(JsonElement given)
    {
        var file = new Attachment(Text(given, "name")!, Text(given, "content")!)
        {
            Description = Text(given, "description"),
            Type = Text(given, "type"),
        };
        if (given.TryGetProperty("relationship", out var relationship))
        {
            file.Relationship = PdfTemplateEngine.Names.Find<Relationship>(relationship);
        }
        return file;
    }

    private static T[] All<T>(JsonElement names)
        where T : struct, Enum => names.EnumerateArray().Select(PdfTemplateEngine.Names.Find<T>).ToArray();

    private static JsonObject Describe(Problem problem) => new()
    {
        ["path"] = problem.Path,
        ["code"] = problem.Code,
        ["message"] = problem.Message,
    };

    private static JsonObject Describe(Review review)
    {
        static JsonArray Names(IEnumerable<Standard> standards) =>
            Json.List(standards, standard => PdfTemplateEngine.Names.Of(standard));
        var findings = Json.List(review.Findings, finding =>
        {
            var found = Describe((Problem)finding);
            found["level"] = PdfTemplateEngine.Names.Of(finding.Level);
            found["standards"] = Names(finding.Standards);
            // The others only say something if there is something to say.
            if (finding.AlsoAt.Count > 0) found["alsoAt"] = Json.List(finding.AlsoAt, place => place);
            if (finding.SuggestedColor is { } color) found["suggestedColor"] = color;
            if (finding.Style is { } style) found["style"] = style;
            return found;
        });
        return new() { ["review"] = new JsonObject { ["standards"] = Names(review.Standards), ["findings"] = findings } };
    }
}
