package io.github.charithdk.pdftemplate;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * A file that a PDF carries along, without showing it on its pages. Like {@link RenderOptions}, it never changes. Each
 * method returns a copy with something set:
 *
 * <pre>{@code
 * Attachment.of("invoice.xml", xml).withRelationship(Attachment.Relationship.ALTERNATIVE)
 * }</pre>
 */
public final class Attachment {
    /** What a file has to do with the document. */
    public enum Relationship {
        /** Nothing is said about it. */
        UNSPECIFIED("unspecified"),
        /** The document was made from the file. */
        SOURCE("source"),
        /** The file has the data that the document shows. */
        DATA("data"),
        /** The file says the same in another form, such as an electronic invoice. */
        ALTERNATIVE("alternative"),
        /** The file adds something. */
        SUPPLEMENT("supplement");

        private final String name;

        Relationship(String name) {
            this.name = name;
        }

        /** The name that templates use, such as {@code alternative}. */
        @Override
        public String toString() {
            return name;
        }
    }

    /** In the form that the engine reads. */
    private final Map<String, Object> values;

    private Attachment(Map<String, Object> values) {
        this.values = values;
    }

    /** A file with this name, such as {@code invoice.xml}. */
    public static Attachment of(String name, byte[] content) {
        Map<String, Object> values = new LinkedHashMap<>();
        values.put("name", name);
        values.put("content", content.clone());
        return new Attachment(values);
    }

    /** A file from the disk, under the name that it has there. */
    public static Attachment of(Path file) throws IOException {
        return of(file.getFileName().toString(), Files.readAllBytes(file));
    }

    /** What the file is, for people who see it in a list. */
    public Attachment withDescription(String description) {
        return with("description", description);
    }

    /** What the file has to do with the document. Without it, that is {@link Relationship#UNSPECIFIED}. */
    public Attachment withRelationship(Relationship relationship) {
        return with("relationship", relationship.toString());
    }

    /** What kind of file it is, such as {@code application/pdf}. Without it, the ending of the name decides. */
    public Attachment withType(String type) {
        return with("type", type);
    }

    private Attachment with(String name, Object value) {
        Map<String, Object> copy = new LinkedHashMap<>(values);
        copy.put(name, value);
        return new Attachment(copy);
    }

    Map<String, Object> toMap() {
        return values;
    }
}
