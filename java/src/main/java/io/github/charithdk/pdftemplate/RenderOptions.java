package io.github.charithdk.pdftemplate;

import java.security.SecureRandom;
import java.time.Instant;
import java.time.temporal.ChronoUnit;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/**
 * How to write a PDF. Options never change. Each method returns a copy with something set:
 *
 * <pre>{@code
 * RenderOptions.defaults().withStandards(Standard.PDF_A_3A, Standard.PDF_UA_1)
 * }</pre>
 */
public final class RenderOptions {
    /** PDF versions that can be written. */
    public enum Version {
        /** What almost all programs write and can open. */
        PDF_1_7("1.7"),
        /** The newest version. */
        PDF_2_0("2.0");

        private final String number;

        Version(String number) {
            this.number = number;
        }

        /** The number of the version, such as {@code 1.7}. */
        @Override
        public String toString() {
            return number;
        }
    }

    private static final RenderOptions DEFAULTS = new RenderOptions(Map.of());

    private static final SecureRandom RANDOM = new SecureRandom();

    /** In the form that the engine reads. */
    private final Map<String, Object> values;

    private RenderOptions(Map<String, Object> values) {
        this.values = values;
    }

    /** PDF 1.7 made now, without the template. */
    public static RenderOptions defaults() {
        return DEFAULTS;
    }

    /**
     * When the PDF says it was made. Without it, that is now. Everything else being equal, the same date gives the same
     * file, byte for byte, unless it's locked. Fractions of a second are left out.
     */
    public RenderOptions withDate(Instant date) {
        return with("date", date.truncatedTo(ChronoUnit.SECONDS).toString());
    }

    /** Standards that the PDF has to meet. */
    public RenderOptions withStandards(Standard... standards) {
        List<Object> names = new ArrayList<>();
        for (Standard standard : standards) {
            names.add(standard.toString());
        }
        return with("standards", names);
    }

    /** The PDF version. Without it, 1.7, or what the standards need. */
    public RenderOptions withVersion(Version version) {
        return with("version", version.toString());
    }

    /** Attaches the template file to the PDF. To change the template later, open the PDF in the editor. */
    public RenderOptions withIncludeTemplate(boolean includeTemplate) {
        return with("includeTemplate", includeTemplate);
    }

    /** Files that only this PDF gets, such as the data of an invoice as XML. PDF/A-4 allows none, but PDF/A-4f does. */
    public RenderOptions withAttachments(Attachment... attachments) {
        List<Object> files = new ArrayList<>();
        for (Attachment attachment : attachments) {
            files.add(attachment.toMap());
        }
        return with("attachments", files);
    }

    /** People need this password to open the PDF, which is encrypted with AES-256. PDF/A doesn't allow passwords. */
    public RenderOptions withPassword(String password) {
        return with("password", Objects.requireNonNull(password, "password"));
    }

    /**
     * What people can do with the PDF. Without this option, that is everything. PDF programs follow it, but it's no
     * protection against somebody who writes a program of their own.
     */
    public RenderOptions withPermissions(Permission... permissions) {
        List<Object> names = new ArrayList<>();
        for (Permission permission : permissions) {
            names.add(permission.toString());
        }
        return with("permissions", names);
    }

    /**
     * People who open the PDF with this password can do everything with it, whatever {@link #withPermissions} says.
     * Without it, nobody can.
     */
    public RenderOptions withOwnerPassword(String ownerPassword) {
        return with("ownerPassword", Objects.requireNonNull(ownerPassword, "ownerPassword"));
    }

    /** Only for tests: a PDF that is locked with random numbers that everybody knows isn't safe. */
    RenderOptions withRandom(byte[] random) {
        return with("random", random);
    }

    private RenderOptions with(String name, Object value) {
        Map<String, Object> copy = new LinkedHashMap<>(values);
        copy.put(name, value);
        return new RenderOptions(copy);
    }

    Map<String, Object> toMap() {
        RenderOptions all = values.containsKey("date") ? this : withDate(Instant.now());
        boolean isLocked = List.of("password", "permissions", "ownerPassword").stream().anyMatch(values::containsKey);
        if (isLocked && !values.containsKey("random")) {
            byte[] random = new byte[32];
            RANDOM.nextBytes(random);
            all = all.with("random", random);
        }
        return all.values;
    }
}
