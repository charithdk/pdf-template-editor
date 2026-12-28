package io.github.charithdk.pdftemplate;

import java.io.Serializable;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

/** One thing to fix. */
public class Problem implements Serializable {
    private static final long serialVersionUID = 1;

    private final String path;
    private final String code;
    private final String message;

    Problem(Map<String, Object> problem) {
        path = (String) problem.get("path");
        code = (String) problem.get("code");
        message = (String) problem.get("message");
    }

    static List<Problem> list(Object problems) {
        List<Problem> list = new ArrayList<>();
        for (Object problem : Json.array(problems)) {
            list.add(new Problem(Json.object(problem)));
        }
        return Collections.unmodifiableList(list);
    }

    /** Where it is: {@code items[2].price} in data, {@code body[4].rows[1]} in a template. */
    public final String path() {
        return path;
    }

    /**
     * What is wrong. In data, that is {@code missing}, {@code wrong-type}, {@code bad-image}, {@code missing-letter},
     * {@code bad-barcode}, {@code bad-value} or {@code too-long}.
     */
    public final String code() {
        return code;
    }

    /** What is wrong as an English sentence, without a full stop at its end. */
    public final String message() {
        return message;
    }

    @Override
    public String toString() {
        return message;
    }
}
