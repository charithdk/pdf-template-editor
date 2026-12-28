package io.github.charithdk.pdftemplate;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/** Something the template needs from the data. */
public final class Input {
    /** What the data has to contain. */
    public enum Type {
        /** Any text or number. */
        TEXT,
        /** A number, or a text such as {@code "1234.50"}. */
        NUMBER,
        /** A date with or without a time, such as a {@link java.time.LocalDate} or the text {@code "2026-12-24"}. */
        DATE,
        /** True or false. */
        BOOLEAN,
        /**
         * The content of a PNG, JPEG or SVG file as a byte array or Base64, the text of an SVG file, or the name of an image
         * in the template.
         */
        IMAGE,
        /** A collection or an array of maps, which have a value for each of the {@link #fields()}. */
        LIST
    }

    private final String name;
    private final Type type;
    private final boolean required;
    private final List<Input> fields;

    private Input(Map<String, Object> input) {
        name = (String) input.get("name");
        type = Type.valueOf(((String) input.get("type")).toUpperCase(Locale.ROOT));
        required = Boolean.TRUE.equals(input.get("required"));
        fields = list(input.get("fields"));
    }

    static List<Input> list(Object inputs) {
        List<Input> list = new ArrayList<>();
        for (Object input : Json.array(inputs)) {
            list.add(new Input(Json.object(input)));
        }
        return Collections.unmodifiableList(list);
    }

    /** Dots group values: {@code customer.name} is the entry {@code name} of the map {@code customer} in the data. */
    public String name() {
        return name;
    }

    /** The type of its value. */
    public Type type() {
        return type;
    }

    /** Whether there has to be a value. A required list needs at least one entry. */
    public boolean required() {
        return required;
    }

    /** What each entry of a list contains. It's empty for other types. */
    public List<Input> fields() {
        return fields;
    }

    @Override
    public String toString() {
        return name + ": " + type + (fields.isEmpty() ? "" : fields);
    }
}
