// Fills in a template and writes the PDF.
using System.Globalization;
using PdfTemplateEngine;

if (args.Length is < 3 or > 4)
{
    Console.Error.WriteLine("Give it a template, the data as JSON, the PDF to write and, if you like, its date.");
    return 2;
}
try
{
    var template = PdfTemplate.Load(args[0]);
    var data = File.ReadAllText(args[1]);
    var options = new RenderOptions();
    if (args.Length == 4)
    {
        options.Date = DateTimeOffset.Parse(args[3], CultureInfo.InvariantCulture);
    }
    File.WriteAllBytes(args[2], template.Render(data, options));
    return 0;
}
catch (PdfTemplateException e)
{
    Console.Error.WriteLine(e.Message);
    return 1;
}
