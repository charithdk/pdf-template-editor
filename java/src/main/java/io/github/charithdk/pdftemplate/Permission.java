package io.github.charithdk.pdftemplate;

/** Something that people can do with a PDF, in the way that PDF programs offer these rights. */
public enum Permission {
    /** Print it. */
    PRINT("print"),
    /** Print it, but only in low quality. */
    PRINT_DRAFT("print-draft"),
    /** Copy text and images. Screen readers can always read the text. */
    COPY("copy"),
    /** Change everything: what is on the pages, and all that the following rights allow. */
    CHANGE("change"),
    /** Add comments, fill in fields and sign. */
    COMMENT("comment"),
    /** Fill in fields and sign. */
    FILL_IN("fill-in"),
    /** Add, remove and rotate pages. */
    ARRANGE_PAGES("arrange-pages");

    private final String name;

    Permission(String name) {
        this.name = name;
    }

    /** The name that the other libraries use, such as {@code fill-in}. */
    @Override
    public String toString() {
        return name;
    }
}
