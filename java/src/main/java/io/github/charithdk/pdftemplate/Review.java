package io.github.charithdk.pdftemplate;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

/** What the PDFs from a template are like. */
public final class Review {
    private final List<Standard> standards;
    private final List<Finding> findings;

    Review(Map<String, Object> review) {
        standards = Standard.list(review.get("standards"));
        List<Finding> list = new ArrayList<>();
        for (Object finding : Json.array(review.get("findings"))) {
            list.add(new Finding(Json.object(finding)));
        }
        findings = Collections.unmodifiableList(list);
    }

    /** The standards that they can meet. For {@link Standard#PDF_A_4F}, they also need at least one attached file. */
    public List<Standard> standards() {
        return standards;
    }

    /**
     * What stands in the way of the others, and what makes the PDFs hard to read for some people. The worst is first.
     */
    public List<Finding> findings() {
        return findings;
    }
}
