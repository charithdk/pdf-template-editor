package io.github.charithdk.pdftemplate;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Optional;

/** Something in a template that should be better. */
public final class Finding extends Problem {
    private static final long serialVersionUID = 1;

    /** How serious it is. */
    public enum Level {
        /**
         * The template can't make a PDF that meets the {@link Finding#standards()}, or none at all if there are no
         * standards.
         */
        ERROR,
        /**
         * It can, but either not with all data, if there are {@link Finding#standards()}, or some people have trouble
         * with the PDF.
         */
        WARNING
    }

    private final Level level;
    private final List<Standard> standards;
    private final List<String> alsoAt;
    private final String suggestedColor;
    private final String style;

    Finding(Map<String, Object> finding) {
        super(finding);
        level = "error".equals(finding.get("level")) ? Level.ERROR : Level.WARNING;
        standards = Standard.list(finding.get("standards"));
        List<String> paths = new ArrayList<>();
        for (Object path : Json.array(finding.get("alsoAt"))) {
            paths.add((String) path);
        }
        alsoAt = Collections.unmodifiableList(paths);
        suggestedColor = (String) finding.get("suggestedColor");
        style = (String) finding.get("style");
    }

    /** How serious it is. */
    public Level level() {
        return level;
    }

    /** The standards that it's about. If there are none, it's about all PDFs. */
    public List<Standard> standards() {
        return standards;
    }

    /** More places with the same problem. The first one is in {@link #path()}. */
    public List<String> alsoAt() {
        return alsoAt;
    }

    /** For text that is hard to read: the nearest shade of its colour that is easy to read, such as {@code #757575}. */
    public Optional<String> suggestedColor() {
        return Optional.ofNullable(suggestedColor);
    }

    /** The style that this colour comes from, if text in this style is hard to read everywhere. */
    public Optional<String> style() {
        return Optional.ofNullable(style);
    }
}
