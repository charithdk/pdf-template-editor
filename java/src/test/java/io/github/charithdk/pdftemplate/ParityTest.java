package io.github.charithdk.pdftemplate;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import org.junit.jupiter.api.DynamicTest;
import org.junit.jupiter.api.TestFactory;

/** Every library has to make exactly the same PDFs and messages. {@code pnpm parity} makes the template files. */
class ParityTest {
    private static final Path FOLDER = Path.of("..", "parity");

    @TestFactory
    List<DynamicTest> sameResultAsJavaScript() throws Exception {
        Map<String, Object> list = Json.object(Json.parse(Files.readAllBytes(FOLDER.resolve("cases.json"))));
        Map<String, Object> expected = Json.object(Json.parse(Files.readAllBytes(FOLDER.resolve("expected.json"))));
        Instant date = Instant.parse((String) list.get("date"));
        Map<String, PdfTemplate> templates = new HashMap<>();
        List<DynamicTest> tests = new ArrayList<>();
        for (Object entry : Json.array(list.get("cases"))) {
            Map<String, Object> test = Json.object(entry);
            String name = (String) test.get("name");
            String file = test.get("template") + ".pdftemplate";
            if (!templates.containsKey(file)) {
                templates.put(file, PdfTemplate.load(FOLDER.resolve("out").resolve(file)));
            }
            PdfTemplate template = templates.get(file);
            tests.add(DynamicTest.dynamicTest(name, () -> assertEquals(expected.get(name), run(template, test, date))));
        }
        return tests;
    }

    private static Map<String, Object> run(PdfTemplate template, Map<String, Object> test, Instant date)
            throws Exception {
        if (test.containsKey("review")) {
            return Map.of("review", describe(template.review()));
        }
        RenderOptions options = options(Json.object(test.get("options"))).withDate(date);
        Object data = test.getOrDefault("data", template.sample());
        if (test.containsKey("file")) {
            data = Files.readString(FOLDER.resolve((String) test.get("file")));
        }
        boolean isJson = data instanceof String;
        List<Problem> problems = check(template, data);
        try {
            byte[] pdf = isJson ? template.render((String) data, options) : template.render(Json.object(data), options);
            assertEquals(List.of(), problems);
            return Map.of("sha256", sha256(pdf));
        } catch (PdfTemplateException e) {
            String code = e.code().name().toLowerCase().replace('_', '-');
            if (e.code() == PdfTemplateException.Code.INVALID_DATA && !e.problems().isEmpty()) {
                assertEquals(describe(e.problems()), describe(problems));
            }
            return Map.of(
                    "error", Map.of("code", code, "message", e.getMessage(), "problems", describe(e.problems())));
        }
    }

    private static List<Problem> check(PdfTemplate template, Object data) {
        try {
            return data instanceof String ? template.check((String) data) : template.check(Json.object(data));
        } catch (PdfTemplateException e) {
            return null; // Both refuse templates with a fault.
        }
    }

    private static List<Object> describe(List<Problem> problems) {
        return problems.stream().map(ParityTest::describe).collect(Collectors.toList());
    }

    private static Map<String, Object> describe(Problem problem) {
        return Map.of("path", problem.path(), "code", problem.code(), "message", problem.message());
    }

    private static Map<String, Object> describe(Review review) {
        List<Object> findings = new ArrayList<>();
        for (Finding finding : review.findings()) {
            Map<String, Object> described = new HashMap<>(describe((Problem) finding));
            described.put("level", finding.level().name().toLowerCase());
            described.put("standards", names(finding.standards()));
            if (!finding.alsoAt().isEmpty()) {
                described.put("alsoAt", finding.alsoAt());
            }
            finding.suggestedColor().ifPresent(color -> described.put("suggestedColor", color));
            finding.style().ifPresent(style -> described.put("style", style));
            findings.add(described);
        }
        return Map.of("standards", names(review.standards()), "findings", findings);
    }

    private static List<String> names(List<Standard> standards) {
        return standards.stream().map(Standard::toString).collect(Collectors.toList());
    }

    private static RenderOptions options(Map<String, Object> given) {
        // Locked PDFs need random numbers. Here they are always the same.
        byte[] random = new byte[32];
        Arrays.fill(random, (byte) 7);
        RenderOptions options = RenderOptions.defaults().withRandom(random);
        for (Map.Entry<String, Object> entry : given.entrySet()) {
            switch (entry.getKey()) {
                case "standards":
                    Standard[] standards = Json.array(entry.getValue()).stream()
                            .map(name -> find(Standard.values(), name))
                            .toArray(Standard[]::new);
                    options = options.withStandards(standards);
                    break;
                case "version":
                    options = options.withVersion(find(RenderOptions.Version.values(), entry.getValue()));
                    break;
                case "includeTemplate":
                    options = options.withIncludeTemplate((Boolean) entry.getValue());
                    break;
                case "attachments":
                    Attachment[] attachments = Json.array(entry.getValue()).stream()
                            .map(value -> attachment(Json.object(value)))
                            .toArray(Attachment[]::new);
                    options = options.withAttachments(attachments);
                    break;
                case "password":
                    options = options.withPassword((String) entry.getValue());
                    break;
                case "ownerPassword":
                    options = options.withOwnerPassword((String) entry.getValue());
                    break;
                case "permissions":
                    Permission[] permissions = Json.array(entry.getValue()).stream()
                            .map(name -> find(Permission.values(), name))
                            .toArray(Permission[]::new);
                    options = options.withPermissions(permissions);
                    break;
                default:
                    throw new IllegalArgumentException("The option " + entry.getKey() + " is missing in Java.");
            }
        }
        return options;
    }

    private static Attachment attachment(Map<String, Object> given) {
        byte[] content = ((String) given.get("content")).getBytes(StandardCharsets.UTF_8);
        Attachment attachment = Attachment.of((String) given.get("name"), content);
        if (given.containsKey("description")) {
            attachment = attachment.withDescription((String) given.get("description"));
        }
        if (given.containsKey("relationship")) {
            Attachment.Relationship relationship = find(Attachment.Relationship.values(), given.get("relationship"));
            attachment = attachment.withRelationship(relationship);
        }
        return given.containsKey("type") ? attachment.withType((String) given.get("type")) : attachment;
    }

    private static <T> T find(T[] values, Object name) {
        for (T value : values) {
            if (value.toString().equals(name)) {
                return value;
            }
        }
        throw new IllegalArgumentException(name + " is missing in Java.");
    }

    private static String sha256(byte[] content) throws Exception {
        StringBuilder text = new StringBuilder();
        for (byte b : MessageDigest.getInstance("SHA-256").digest(content)) {
            text.append(String.format("%02x", b));
        }
        return text.toString();
    }
}
