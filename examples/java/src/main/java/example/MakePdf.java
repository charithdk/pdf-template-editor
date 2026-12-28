package example;

import io.github.charithdk.pdftemplate.PdfTemplate;
import io.github.charithdk.pdftemplate.PdfTemplateException;
import io.github.charithdk.pdftemplate.RenderOptions;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;

/** Fills in a template and writes the PDF. */
public class MakePdf {
    public static void main(String[] args) throws IOException {
        if (args.length < 3 || args.length > 4) {
            System.err.println("Give it a template, the data as JSON, the PDF to write and, if you like, its date.");
            System.exit(2);
        }
        PdfTemplate template = PdfTemplate.load(Path.of(args[0]));
        String data = Files.readString(Path.of(args[1]));
        RenderOptions options = RenderOptions.defaults();
        if (args.length == 4) {
            options = options.withDate(Instant.parse(args[3]));
        }
        try {
            Files.write(Path.of(args[2]), template.render(data, options));
        } catch (PdfTemplateException e) {
            System.err.println(e.getMessage());
            System.exit(1);
        }
    }
}
