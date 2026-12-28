package io.github.charithdk.pdftemplate;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Collectors;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;

/** What the README and the demo show has to work. */
class ReadmeTest {
    private static final Path PARITY = Path.of("..", "parity");
    private static final Pattern CODE = Pattern.compile("```java\\R(.*?)```", Pattern.DOTALL);

    @TempDir
    private Path folder;

    @Test
    void makesAPdf() throws Exception {
        run(codeInReadme().get(0));
        PdfTemplate template = PdfTemplate.load(folder.resolve("invoice.pdftemplate"));
        // The sample is the same data. The two PDFs only differ near their ends, where the time is.
        assertArrayEquals(
                Arrays.copyOf(template.render(template.sample()), 20_000),
                Arrays.copyOf(Files.readAllBytes(folder.resolve("invoice.pdf")), 20_000));
    }

    @Test
    void listsProblems() throws Exception {
        String code = codeInReadme().get(1);
        String output = run("PdfTemplate template = PdfTemplate.load(Path.of(\"invoice.pdftemplate\"));\n"
                + "Map<String, Object> data = Map.of(\"customer\", Map.of(\"name\", \"Ada Lovelace\"), \"items\", List.of(\n"
                + "    Map.of(\"name\", \"Pen\", \"price\", 1), Map.of(\"name\", \"Ink\", \"price\", 2), Map.of(\"name\", \"Paper\")));\n"
                + code);
        assertTrue(code.contains("// " + output.strip()), output);
    }

    /** This code is on the demo's page "Use elsewhere". */
    @ParameterizedTest
    @ValueSource(strings = {"open", "locked"})
    void runsTheCodeOfTheDemo(String name) throws Exception {
        Path code = PARITY.resolve("out/code").resolve(name);
        for (String file : List.of("invoice.pdftemplate", "invoice.json")) {
            Files.copy(code.resolve(file), folder.resolve(file));
        }
        run(Files.readString(code.resolve("code.java")));
        byte[] pdf = Files.readAllBytes(folder.resolve("invoice.pdf"));
        if (name.equals("open")) {
            assertArrayEquals(Files.readAllBytes(code.resolve("invoice.pdf")), pdf);
        } else {
            // Locked PDFs are different every time.
            assertTrue(new String(pdf, StandardCharsets.ISO_8859_1).contains("/Encrypt"));
        }
    }

    /** Returns the parts with code, and puts the files that they use into the folder. */
    private List<String> codeInReadme() throws IOException {
        Files.copy(PARITY.resolve("out/readme.pdftemplate"), folder.resolve("invoice.pdftemplate"));
        Files.copy(PARITY.resolve("images/logo.png"), folder.resolve("logo.png"));
        Matcher found = CODE.matcher(Files.readString(Path.of("README.md")));
        List<String> parts = found.results().map(part -> part.group(1)).collect(Collectors.toList());
        assertEquals(2, parts.size());
        return parts;
    }

    /** Runs the code as a program in the folder, and returns what it prints. */
    private String run(String code) throws Exception {
        Map<Boolean, List<String>> lines = code.lines().collect(Collectors.partitioningBy(line -> line.startsWith("import ")));
        String program = String.join("\n", lines.get(true))
                + "\nimport io.github.charithdk.pdftemplate.*;\n"
                + "import java.math.BigDecimal;\n"
                + "import java.nio.file.*;\n"
                + "import java.time.LocalDate;\n"
                + "import java.util.*;\n"
                + "class Main {\n"
                + "public static void main(String[] args) throws Exception {\n"
                + String.join("\n", lines.get(false))
                + "\n}\n}\n";
        Files.writeString(folder.resolve("Main.java"), program);
        // Relative paths, such as the one of the classes, would be wrong in the other folder.
        String classes = Arrays.stream(System.getProperty("java.class.path").split(Pattern.quote(File.pathSeparator)))
                .map(path -> Path.of(path).toAbsolutePath().toString())
                .collect(Collectors.joining(File.pathSeparator));
        ProcessBuilder builder = new ProcessBuilder(
                        Path.of(System.getProperty("java.home"), "bin", "java").toString(), "-cp", classes, "Main.java")
                .directory(folder.toFile())
                .redirectError(ProcessBuilder.Redirect.INHERIT);
        builder.environment().put("PDF_PASSWORD", "secret");
        Process process = builder.start();
        String output = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
        assertEquals(0, process.waitFor(), output);
        return output;
    }
}
