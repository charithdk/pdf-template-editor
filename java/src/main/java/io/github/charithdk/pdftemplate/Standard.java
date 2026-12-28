package io.github.charithdk.pdftemplate;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * Standards that a PDF can meet. Those for PDF 1.7 ({@link #PDF_A_3A}, {@link #PDF_UA_1}) and PDF 2.0 (the others)
 * can't be mixed.
 */
public enum Standard {
    /** Archiving, with everything needed to read the text out loud or copy it. */
    PDF_A_3A("PDF/A-3a"),
    /** Archiving. */
    PDF_A_4("PDF/A-4"),
    /** Archiving with attached files, such as the template. */
    PDF_A_4F("PDF/A-4f"),
    /** Accessibility. */
    PDF_UA_1("PDF/UA-1"),
    /** Accessibility. */
    PDF_UA_2("PDF/UA-2");

    private final String name;

    Standard(String name) {
        this.name = name;
    }

    static List<Standard> list(Object names) {
        List<Standard> list = new ArrayList<>();
        for (Object name : Json.array(names)) {
            for (Standard standard : values()) {
                if (standard.name.equals(name)) {
                    list.add(standard);
                }
            }
        }
        return Collections.unmodifiableList(list);
    }

    /** The usual name, such as {@code PDF/A-3a}. */
    @Override
    public String toString() {
        return name;
    }
}
