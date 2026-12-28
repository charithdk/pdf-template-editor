package io.github.charithdk.pdftemplate;

import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * Something is wrong with a template, its data or the options. The message says everything a log file needs.
 * {@link #problems()} has the same as a list, for example to show each message next to a field.
 */
public final class PdfTemplateException extends RuntimeException {
    private static final long serialVersionUID = 1;

    /** What kind of thing is wrong. */
    public enum Code {
        /** The file isn't a usable template. */
        INVALID_TEMPLATE,
        /** The template needs a newer version of this library. */
        UNSUPPORTED_TEMPLATE,
        /** The data doesn't fit the template's inputs. */
        INVALID_DATA,
        /** A font can't be used. */
        INVALID_FONT,
        /** An image in the template can't be used. */
        INVALID_IMAGE,
        /** The options don't make sense. */
        INVALID_OPTIONS
    }

    private final Code code;
    private final List<Problem> problems;

    PdfTemplateException(Map<String, Object> error) {
        super((String) error.get("message"));
        code = Code.valueOf(((String) error.get("code")).toUpperCase(Locale.ROOT).replace('-', '_'));
        problems = Problem.list(error.get("problems"));
    }

    /** What kind of thing is wrong. */
    public Code code() {
        return code;
    }

    /** Everything that has to be fixed. It's empty if the message is about the whole file or all of the data. */
    public List<Problem> problems() {
        return problems;
    }
}
