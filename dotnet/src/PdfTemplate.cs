using System.Diagnostics.CodeAnalysis;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace PdfTemplateEngine;

/// <summary>A template that can be filled in.</summary>
/// <remarks>
/// Load a template once and keep it, because the first PDF takes longest. Any number of threads can use it at once.
/// </remarks>
/// <example>
/// <code>
/// var template = PdfTemplate.Load("invoice.pdftemplate");
/// var pdf = template.Render(new { customer = new { name = "Harbour Books Ltd" } });
/// </code>
/// </example>
public sealed class PdfTemplate
{
    private const string Reflection = "This looks at the properties of the data. After trimming, or with native AOT, pass JSON.";

    private readonly byte[] file;
    private readonly string sample;

    private PdfTemplate(byte[] file)
    {
        this.file = file;
        var info = Json.Read(EnginePool.Use(file, engine => engine.Info()));
        Title = info.GetProperty("title").GetString() ?? "";
        Inputs = Input.List(info.GetProperty("inputs"));
        sample = info.GetProperty("sample").GetRawText();
    }

    /// <summary>Opens a <c>.pdftemplate</c> file.</summary>
    /// <exception cref="PdfTemplateException">
    /// It isn't a template, is damaged or needs a newer version of this library.
    /// </exception>
    public static PdfTemplate Load(string path) => new(File.ReadAllBytes(path));

    /// <summary>Opens a template from the content of its file.</summary>
    /// <inheritdoc cref="Load(string)" path="/exception"/>
    public static PdfTemplate Load(byte[] file) => new([.. file]);

    /// <summary>Opens a template from a stream. It reads the stream to its end but doesn't close it.</summary>
    /// <inheritdoc cref="Load(string)" path="/exception"/>
    public static PdfTemplate Load(Stream file)
    {
        using var content = new MemoryStream();
        file.CopyTo(content);
        return new(content.ToArray());
    }

    /// <summary>The title of the PDFs that it makes.</summary>
    public string Title { get; }

    /// <summary>What the template needs.</summary>
    public IReadOnlyList<Input> Inputs { get; }

    /// <summary>A complete example of the data. Each time, this is a new copy, which you can change.</summary>
    public JsonObject Sample => JsonNode.Parse(sample)!.AsObject();

    /// <summary>Fills in the template and returns the PDF.</summary>
    /// <param name="data">
    /// Has a property or an entry for each input. That can be an object of any class, a dictionary, or JSON as a
    /// <see cref="JsonNode"/> or UTF-8. The name of the property <c>DueDate</c> is <c>dueDate</c> in the template. Besides
    /// text and numbers, values can be booleans, dates, byte arrays with the content of a PNG, JPEG or SVG file, other
    /// objects, and lists.
    /// </param>
    /// <param name="options">How to write the PDF.</param>
    /// <exception cref="PdfTemplateException">
    /// Something is missing or wrong. The exception lists everything that has to be fixed.
    /// </exception>
    [RequiresUnreferencedCode(Reflection)]
    [RequiresDynamicCode(Reflection)]
    public byte[] Render(object data, RenderOptions? options = null) => Render(Json.Write(data), options);

    /// <inheritdoc cref="Render(object, RenderOptions?)"/>
    /// <param name="json">The data as a JSON object.</param>
    /// <param name="options">How to write the PDF.</param>
    public byte[] Render(string json, RenderOptions? options = null) => Render(Json.Utf8(json), options);

    /// <summary>Lists everything that is missing or wrong in the data, without making a PDF.</summary>
    /// <returns>If nothing is wrong, the list is empty.</returns>
    /// <inheritdoc cref="Render(object, RenderOptions?)" path="/param[@name='data']"/>
    [RequiresUnreferencedCode(Reflection)]
    [RequiresDynamicCode(Reflection)]
    public IReadOnlyList<Problem> Check(object data) => Check(Json.Write(data));

    /// <inheritdoc cref="Check(object)"/>
    /// <param name="json">The data as a JSON object.</param>
    public IReadOnlyList<Problem> Check(string json) => Check(Json.Utf8(json));

    /// <summary>
    /// Says which standards PDFs from this template can meet, and lists what stands in the way of the others or makes the
    /// PDFs hard to read for some people. It looks at the pages with the sample data.
    /// </summary>
    public Review Review() => new(Json.Read(EnginePool.Use(file, engine => engine.Review())));

    private byte[] Render(byte[] json, RenderOptions? options)
    {
        var choices = (options ?? new()).ToJson();
        return EnginePool.Use(file, engine => engine.Render(json, choices));
    }

    private IReadOnlyList<Problem> Check(byte[] json) =>
        Problem.List(Json.Read(EnginePool.Use(file, engine => engine.CheckData(json))));
}
