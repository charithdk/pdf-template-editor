package io.github.charithdk.pdftemplate;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import java.math.BigDecimal;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.OffsetDateTime;
import java.time.ZonedDateTime;
import java.util.Arrays;
import java.util.Date;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TimeZone;
import org.junit.jupiter.api.Test;

class JsonTest {
    /** The texts come from {@code JSON.stringify}. */
    @Test
    void writesNumbersLikeJavaScript() {
        assertEquals("0.1", Json.write(0.1));
        assertEquals("0.30000000000000004", Json.write(0.1 + 0.2));
        assertEquals("0.002", Json.write(2e-3));
        assertEquals("1250", Json.write(1250.0));
        assertEquals("-12.5", Json.write(-12.5));
        assertEquals("0", Json.write(-0.0));
        assertEquals("2e+23", Json.write(2e23));
        assertEquals("100000000000000000000", Json.write(1e20));
        assertEquals("1e+21", Json.write(1e21));
        assertEquals("0.000001", Json.write(1e-6));
        assertEquals("1.5e-7", Json.write(1.5e-7));
        assertEquals("9007199254740992", Json.write(0x1p53));
        assertEquals("9.671406556917033e+24", Json.write(0x1p83));
        assertEquals("5e-324", Json.write(Double.MIN_VALUE));
        assertEquals("-1.7976931348623157e+308", Json.write(-Double.MAX_VALUE));
    }

    @Test
    void writesOtherNumbersAsTheyAre() {
        assertEquals("0.1", Json.write(0.1f));
        assertEquals("16777216", Json.write(16777216f));
        assertEquals("-9223372036854775808", Json.write(Long.MIN_VALUE));
        assertEquals("12.50", Json.write(new BigDecimal("12.50")));
        assertEquals("123456789012345678901234567890", Json.write(new BigInteger("123456789012345678901234567890")));
    }

    @Test
    void writesMapsListsAndArrays() {
        assertEquals("{}", Json.write(Map.of()));
        assertEquals("[]", Json.write(Set.of()));
        assertEquals("[null,true,\"a\",\"b\"]", Json.write(Arrays.asList(null, true, 'a', new StringBuilder("b"))));
        assertEquals("[1,2]", Json.write(new int[] {1, 2}));
        assertEquals(
                "{\"items\":[{\"name\":\"A\"},{\"name\":\"B\"}]}",
                Json.write(Map.of("items", new Object[] {Map.of("name", "A"), Map.of("name", "B")})));
    }

    @Test
    void writesAnyText() {
        assertEquals("\"\\\"a\\\\b\\\"\\u000a\\u0000 é日😀\"", Json.write("\"a\\b\"\n\0 é日😀"));
        assertEquals("\"\\ud83d-\\ude00\"", Json.write("\ud83d-\ude00"));
    }

    @Test
    void writesDatesAsTheyAreOnTheClock() {
        assertEquals("\"2026-12-24\"", Json.write(LocalDate.of(2026, 12, 24)));
        assertEquals("\"2026-12-24T14:30\"", Json.write(LocalDateTime.of(2026, 12, 24, 14, 30)));
        assertEquals("\"2026-12-24T14:30:05\"", Json.write(OffsetDateTime.parse("2026-12-24T14:30:05+09:00")));
        assertEquals("\"2026-12-24T14:30\"", Json.write(ZonedDateTime.parse("2026-12-24T14:30+01:00[Europe/Paris]")));
        TimeZone zone = TimeZone.getDefault();
        try {
            TimeZone.setDefault(TimeZone.getTimeZone("America/New_York"));
            Instant moment = Instant.parse("2026-12-24T03:30:00Z");
            assertEquals("\"2026-12-23T22:30\"", Json.write(moment));
            assertEquals("\"2026-12-23T22:30\"", Json.write(Date.from(moment)));
            assertEquals("\"2026-12-23T22:30\"", Json.write(new java.sql.Date(moment.toEpochMilli())));
        } finally {
            TimeZone.setDefault(zone);
        }
    }

    @Test
    void writesFilesAsBase64() {
        assertEquals("{\"logo\":\"iVBORw0=\"}", Json.write(Map.of("logo", new byte[] {(byte) 0x89, 'P', 'N', 'G', 13})));
    }

    /** The engine says what is wrong with these. */
    @Test
    void writesWhatIsNoNumberAsText() {
        assertEquals("[\"NaN\",\"-Infinity\",\"1/3\"]", Json.write(List.of(Double.NaN, Float.NEGATIVE_INFINITY, new Third())));
    }

    private static final class Third extends Number {
        private static final long serialVersionUID = 1;

        @Override
        public int intValue() {
            return 0;
        }

        @Override
        public long longValue() {
            return 0;
        }

        @Override
        public float floatValue() {
            return 1f / 3;
        }

        @Override
        public double doubleValue() {
            return 1.0 / 3;
        }

        @Override
        public String toString() {
            return "1/3";
        }
    }

    @Test
    void saysWhereSomethingUnusableIs() {
        Map<String, Object> data = Map.of("items", List.of(Map.of(), Map.of("price", new Thread())));
        Exception error = assertThrows(IllegalArgumentException.class, () -> Json.write(data));
        assertEquals(
                "items[1].price is a java.lang.Thread. Turn it into text, a number, a date, a map or a list. "
                        + "Files have to be byte arrays.",
                error.getMessage());
        // This would be a list of names otherwise.
        assertThrows(IllegalArgumentException.class, () -> Json.write(Map.of("logo", Path.of("images", "logo.png"))));
    }

    @Test
    void readsWhatItWrites() {
        String json = "{\"a\":[1,-2.50,3E+2,true,false,null],\"b\":{},\"c\":[],\"\\\"\\\\\":\"é\\u000a😀\"}";
        assertEquals(json, Json.write(Json.parse(json.getBytes(StandardCharsets.UTF_8))));
        Object spaced = Json.parse(" { \"a\" : [ 1 , \"\\/\\b\\f\\n\\r\\t\\u00e9\" ] , \"b\" : [ ] } ".getBytes(StandardCharsets.UTF_8));
        assertEquals(Map.of("a", List.of(BigDecimal.ONE, "/\b\f\n\r\té"), "b", List.of()), spaced);
    }
}
