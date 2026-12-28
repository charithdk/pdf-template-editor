package io.github.charithdk.pdftemplate;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.FutureTask;
import java.util.stream.Collectors;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

class PdfTemplateTest {
    private static final Path INVOICE = Path.of("..", "parity", "out", "invoice.pdftemplate");
    private static final Path CERTIFICATE = INVOICE.resolveSibling("certificate.pdftemplate");
    private static final RenderOptions OPTIONS = RenderOptions.defaults().withDate(Instant.EPOCH);

    private static PdfTemplate template;

    @BeforeAll
    static void load() throws IOException {
        template = PdfTemplate.load(INVOICE);
    }

    @Test
    void describesTheTemplate() {
        assertEquals("Invoice", template.title());
        List<String> names = template.inputs().stream().map(Input::name).collect(Collectors.toList());
        assertEquals(
                List.of(
                        "invoice.number",
                        "invoice.date",
                        "customer.name",
                        "customer.address",
                        "items",
                        "total",
                        "paid",
                        "note"),
                names);
        assertTrue(template.inputs().get(0).required());
        assertFalse(template.inputs().get(3).required());
        Input items = template.inputs().get(4);
        assertEquals(Input.Type.LIST, items.type());
        assertEquals("[description: TEXT, quantity: NUMBER, price: NUMBER, amount: NUMBER]", items.fields().toString());
        assertEquals("Harbour Books Ltd", Json.object(template.sample().get("customer")).get("name"));
    }

    @Test
    void loadsFilesStreamsAndBytes() throws IOException {
        byte[] file = Files.readAllBytes(INVOICE);
        byte[] pdf = template.render(template.sample(), OPTIONS);
        assertEquals("%PDF-1.7", new String(pdf, 0, 8, StandardCharsets.US_ASCII));
        for (PdfTemplate other : List.of(PdfTemplate.load(file), PdfTemplate.load(new ByteArrayInputStream(file)))) {
            assertArrayEquals(pdf, other.render(other.sample(), OPTIONS));
        }
    }

    @Test
    void refusesOtherFiles() {
        PdfTemplateException error =
                assertThrows(PdfTemplateException.class, () -> PdfTemplate.load(new byte[] {1, 2, 3}));
        assertEquals(PdfTemplateException.Code.INVALID_TEMPLATE, error.code());
        assertEquals("This isn't a .pdftemplate file, or it's damaged.", error.getMessage());
        assertTrue(error.problems().isEmpty());
    }

    @Test
    void refusesTemplatesWithDamagedImages() throws IOException {
        ByteArrayOutputStream damaged = new ByteArrayOutputStream();
        try (ZipInputStream in = new ZipInputStream(Files.newInputStream(CERTIFICATE));
                ZipOutputStream out = new ZipOutputStream(damaged)) {
            for (ZipEntry entry = in.getNextEntry(); entry != null; entry = in.getNextEntry()) {
                byte[] content = in.readAllBytes();
                out.putNextEntry(new ZipEntry(entry.getName()));
                out.write(content, 0, entry.getName().startsWith("images/") ? 20 : content.length);
            }
        }
        PdfTemplateException error =
                assertThrows(PdfTemplateException.class, () -> PdfTemplate.load(damaged.toByteArray()));
        assertEquals(PdfTemplateException.Code.INVALID_IMAGE, error.code());
        assertEquals("This PNG image is damaged.", error.getMessage());
    }

    @Test
    void checksDataWithoutMakingAPdf() {
        assertEquals(List.of(), template.check(template.sample()));
        assertEquals("customer.name is missing", template.check(Map.of()).get(2).message());
        assertEquals("invalid-data", template.check("[]").get(0).code());
        Map<String, Object> data = new HashMap<>(template.sample());
        data.put("total", Double.NaN);
        assertEquals("[total must be a number, but it is \"NaN\"]", template.check(data).toString());
    }

    @Test
    void saysWhatMakesPdfsHardToRead() throws IOException {
        Review review = template.review();
        assertEquals(List.of(Standard.values()), review.standards());
        assertTrue(review.findings().isEmpty());

        Review faults = PdfTemplate.load(INVOICE.resolveSibling("faults.pdftemplate")).review();
        assertEquals(List.of(Standard.PDF_A_3A, Standard.PDF_A_4, Standard.PDF_A_4F), faults.standards());
        Finding title = faults.findings().get(0);
        assertEquals("title", title.path());
        assertEquals("missing-title", title.code());
        assertEquals(Finding.Level.ERROR, title.level());
        assertEquals(List.of(Standard.PDF_UA_1, Standard.PDF_UA_2), title.standards());
        List<Finding> faint = faults.findings().stream()
                .filter(finding -> finding.code().equals("low-contrast"))
                .collect(Collectors.toList());
        assertTrue(faint.stream().allMatch(finding -> finding.level() == Finding.Level.WARNING));
        assertTrue(faint.stream().allMatch(finding -> finding.suggestedColor().isPresent()));
        assertTrue(faint.stream().anyMatch(finding -> finding.style().equals(Optional.of("note"))));
    }

    @Test
    void worksAgainAfterAMistake() {
        PdfTemplateException error = assertThrows(PdfTemplateException.class, () -> template.render(Map.of()));
        assertEquals(PdfTemplateException.Code.INVALID_DATA, error.code());
        assertEquals("customer.name", error.problems().get(2).path());
        assertEquals("missing", error.problems().get(2).code());
        assertEquals("customer.name is missing", error.problems().get(2).message());
        assertTrue(template.render(template.sample()).length > 10_000);
    }

    @Test
    void worksInManyThreadsAtOnce() throws Exception {
        PdfTemplate letter = PdfTemplate.load(INVOICE.resolveSibling("letter.pdftemplate"));
        byte[] first = template.render(template.sample(), OPTIONS);
        byte[] second = letter.render(letter.sample(), OPTIONS);
        ExecutorService threads = Executors.newFixedThreadPool(16);
        List<Future<byte[]>> pdfs = new ArrayList<>();
        for (int i = 0; i < 60; i++) {
            PdfTemplate one = i % 2 == 0 ? template : letter;
            pdfs.add(threads.submit(() -> one.render(one.sample(), OPTIONS)));
        }
        threads.shutdown();
        for (int i = 0; i < 60; i++) {
            assertArrayEquals(i % 2 == 0 ? first : second, pdfs.get(i).get());
        }
        assertTrue(EnginePool.idle() <= Runtime.getRuntime().availableProcessors());
    }

    @Test
    void replacesAnEngineThatFailed() throws Exception {
        PdfTemplate sales = PdfTemplate.load(INVOICE.resolveSibling("sales.pdftemplate"));
        // No image can be nested more deeply. How much of the stack this needs depends on what Java has compiled by
        // then. So there is a little less of it each time, until it isn't enough.
        String nested = Files.readString(INVOICE.resolveSibling("nested-chart.json"));
        FutureTask<byte[]> task = new FutureTask<>(() -> {
            for (int calls = 0; ; calls += 50) {
                renderAfterCalls(calls, sales, nested);
            }
        });
        new Thread(null, task, "small stack", 256 * 1024).start();
        Throwable error = assertThrows(ExecutionException.class, task::get).getCause();
        assertEquals(IllegalStateException.class, error.getClass());
        assertTrue(error.getMessage().startsWith("The PDF engine failed."));
        assertTrue(sales.render(nested).length > 10_000);
    }

    /** Calls itself first, which takes up a part of the stack. */
    private static void renderAfterCalls(int calls, PdfTemplate template, String data) {
        if (calls > 0) {
            renderAfterCalls(calls - 1, template, data);
        } else {
            template.render(data);
        }
    }

    @Test
    void locksEachPdfWithAKeyOfItsOwn() {
        RenderOptions locked = OPTIONS.withPassword("secret").withPermissions(Permission.PRINT);
        byte[] pdf = template.render(template.sample(), locked);
        assertTrue(new String(pdf, StandardCharsets.ISO_8859_1).contains("/Encrypt "));
        assertFalse(Arrays.equals(pdf, template.render(template.sample(), locked)));
    }

    @Test
    void optionsNeverChange() {
        RenderOptions plain = RenderOptions.defaults();
        plain.withVersion(RenderOptions.Version.PDF_2_0).withIncludeTemplate(true);
        assertEquals("%PDF-1.7", new String(template.render(template.sample(), plain), 0, 8, StandardCharsets.US_ASCII));
    }
}
