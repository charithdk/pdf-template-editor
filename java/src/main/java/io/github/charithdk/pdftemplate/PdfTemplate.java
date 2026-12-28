package io.github.charithdk.pdftemplate;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

/**
 * A template that can be filled in.
 *
 * <pre>{@code
 * PdfTemplate template = PdfTemplate.load(Path.of("invoice.pdftemplate"));
 * byte[] pdf = template.render(Map.of("customer", Map.of("name", "Harbour Books Ltd")));
 * }</pre>
 *
 * <p>Load a template once and keep it, because the first PDF takes longest. Any number of threads can use it at once.
 */
public final class PdfTemplate {
    private final byte[] file;
    private final String title;
    private final List<Input> inputs;
    private final Map<String, Object> sample;

    private PdfTemplate(byte[] file) {
        this.file = file;
        Map<String, Object> info = Json.object(Json.parse(EnginePool.call(file, "info")));
        title = info.get("title") instanceof String ? (String) info.get("title") : "";
        inputs = Input.list(info.get("inputs"));
        sample = Json.object(info.get("sample"));
    }

    /**
     * Opens a {@code .pdftemplate} file.
     *
     * @throws PdfTemplateException if it isn't a template, is damaged or needs a newer version of this library
     */
    public static PdfTemplate load(Path file) throws IOException {
        return new PdfTemplate(Files.readAllBytes(file));
    }

    /**
     * Opens a template from a stream, such as a resource. It reads the stream to its end but doesn't close it.
     *
     * @throws PdfTemplateException if it isn't a template, is damaged or needs a newer version of this library
     */
    public static PdfTemplate load(InputStream file) throws IOException {
        return new PdfTemplate(file.readAllBytes());
    }

    /**
     * Opens a template from the content of its file.
     *
     * @throws PdfTemplateException if it isn't a template, is damaged or needs a newer version of this library
     */
    public static PdfTemplate load(byte[] file) {
        return new PdfTemplate(file.clone());
    }

    /** The title of the PDFs that it makes. */
    public String title() {
        return title;
    }

    /** What the template needs. */
    public List<Input> inputs() {
        return inputs;
    }

    /** A complete example of the data. Numbers are {@link java.math.BigDecimal}s. */
    public Map<String, Object> sample() {
        return sample;
    }

    /**
     * Fills in the template and returns the PDF.
     *
     * @param data a value for each input. Besides text and numbers, values can be booleans, dates such as a
     *     {@link java.time.LocalDate}, byte arrays with the content of a PNG, JPEG or SVG file, other maps, and collections
     *     or arrays for lists
     * @throws PdfTemplateException if something is missing or wrong. It lists everything that has to be fixed
     */
    public byte[] render(Map<String, ?> data) {
        return render(data, RenderOptions.defaults());
    }

    /** Fills in the template and returns the PDF. */
    public byte[] render(Map<String, ?> data, RenderOptions options) {
        return render(Json.write(data), options);
    }

    /**
     * Fills in the template and returns the PDF.
     *
     * @param json the data as a JSON object
     * @throws PdfTemplateException if something is missing or wrong. It lists everything that has to be fixed
     */
    public byte[] render(String json) {
        return render(json, RenderOptions.defaults());
    }

    /** Fills in the template and returns the PDF. */
    public byte[] render(String json, RenderOptions options) {
        return EnginePool.call(file, "render", bytes(json), bytes(Json.write(options.toMap())));
    }

    /** Lists everything that is missing or wrong in the data, without making a PDF. If nothing is, the list is empty. */
    public List<Problem> check(Map<String, ?> data) {
        return check(Json.write(data));
    }

    /**
     * Lists everything that is missing or wrong in the data, without making a PDF. If nothing is, the list is empty.
     *
     * @param json the data as a JSON object
     */
    public List<Problem> check(String json) {
        return Problem.list(Json.parse(EnginePool.call(file, "check_data", bytes(json))));
    }

    /**
     * Says which standards PDFs from this template can meet, and lists what stands in the way of the others or makes the
     * PDFs hard to read for some people. It looks at the pages with the sample data.
     */
    public Review review() {
        return new Review(Json.object(Json.parse(EnginePool.call(file, "review"))));
    }

    private static byte[] bytes(String json) {
        // As in JavaScript, half of a letter that was cut off isn't printed. Without this, it would be a question mark.
        return json.replaceAll("\\p{Cs}", "\ufffd").getBytes(StandardCharsets.UTF_8);
    }
}
