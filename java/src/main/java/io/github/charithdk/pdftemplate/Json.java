package io.github.charithdk.pdftemplate;

import java.lang.reflect.Array;
import java.math.BigDecimal;
import java.math.MathContext;
import java.math.RoundingMode;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.OffsetDateTime;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Predicate;

/**
 * Reads what the engine says, and writes the data for it in the same way as JavaScript. Having this here saves everyone
 * who uses the library a dependency.
 */
final class Json {
    private final String text;
    private int at;

    private Json(String text) {
        this.text = text;
    }

    /** Reads JSON from the engine, which is always valid. Numbers become {@link BigDecimal}s. */
    static Object parse(byte[] json) {
        return new Json(new String(json, StandardCharsets.UTF_8)).value();
    }

    @SuppressWarnings("unchecked")
    static Map<String, Object> object(Object value) {
        return value == null ? Map.of() : (Map<String, Object>) value;
    }

    @SuppressWarnings("unchecked")
    static List<Object> array(Object value) {
        return value == null ? List.of() : (List<Object>) value;
    }

    private char next() {
        while (text.charAt(at) <= ' ') {
            at++;
        }
        return text.charAt(at);
    }

    private Object value() {
        char first = next();
        switch (first) {
            case '{':
                Map<String, Object> object = new LinkedHashMap<>();
                while (more('}')) {
                    next();
                    String key = string();
                    next();
                    at++;
                    object.put(key, value());
                }
                return Collections.unmodifiableMap(object);
            case '[':
                List<Object> array = new ArrayList<>();
                while (more(']')) {
                    array.add(value());
                }
                return Collections.unmodifiableList(array);
            case '"':
                return string();
            case 't':
                at += 4;
                return true;
            case 'f':
                at += 5;
                return false;
            case 'n':
                at += 4;
                return null;
            default:
                int start = at;
                while (at < text.length() && "+-.eE0123456789".indexOf(text.charAt(at)) >= 0) {
                    at++;
                }
                return new BigDecimal(text.substring(start, at));
        }
    }

    /** Skips the bracket or comma in front of the next entry. At the end of the list, it skips that and says no. */
    private boolean more(char end) {
        if (next() != end) {
            at++;
        }
        if (next() != end) {
            return true;
        }
        at++;
        return false;
    }

    private String string() {
        StringBuilder result = new StringBuilder();
        for (at++; text.charAt(at) != '"'; at++) {
            char c = text.charAt(at);
            if (c == '\\') {
                c = text.charAt(++at);
                int control = "bfnrt".indexOf(c);
                if (control >= 0) {
                    c = "\b\f\n\r\t".charAt(control);
                } else if (c == 'u') {
                    c = (char) Integer.parseInt(text.substring(at + 1, at + 5), 16);
                    at += 4;
                }
            }
            result.append(c);
        }
        at++;
        return result.toString();
    }

    /** Writes maps, collections, arrays, text, numbers, booleans, dates, and files as Base64. */
    static String write(Object value) {
        StringBuilder out = new StringBuilder();
        write(value, "", out);
        return out.toString();
    }

    private static void write(Object value, String path, StringBuilder out) {
        if (value == null || value instanceof Boolean) {
            out.append(value);
        } else if (value instanceof CharSequence || value instanceof Character) {
            write(value.toString(), out);
        } else if (value instanceof Number) {
            String number = number((Number) value);
            if (number != null) {
                out.append(number);
            } else {
                // JSON doesn't have it. As text, the engine says what's wrong with it.
                write(value.toString(), out);
            }
        } else if (value instanceof byte[]) {
            write(Base64.getEncoder().encodeToString((byte[]) value), out);
        } else if (value instanceof Map) {
            char separator = '{';
            for (Map.Entry<?, ?> entry : ((Map<?, ?>) value).entrySet()) {
                String key = String.valueOf(entry.getKey());
                write(key, out.append(separator));
                write(entry.getValue(), path.isEmpty() ? key : path + "." + key, out.append(':'));
                separator = ',';
            }
            out.append(separator == '{' ? "{}" : "}");
        } else if (value instanceof Iterable && !(value instanceof Path)) {
            char separator = '[';
            int i = 0;
            for (Object entry : (Iterable<?>) value) {
                write(entry, path + "[" + i++ + "]", out.append(separator));
                separator = ',';
            }
            out.append(separator == '[' ? "[]" : "]");
        } else if (value.getClass().isArray()) {
            List<Object> entries = new ArrayList<>();
            for (int i = 0; i < Array.getLength(value); i++) {
                entries.add(Array.get(value, i));
            }
            write(entries, path, out);
        } else {
            String date = date(value);
            if (date == null) {
                throw new IllegalArgumentException(path + " is a " + value.getClass().getName()
                        + ". Turn it into text, a number, a date, a map or a list. Files have to be byte arrays.");
            }
            write(date, out);
        }
    }

    /**
     * A day or what a clock shows, such as {@code 2026-12-24T14:30}. Moments without a time zone are in that of the
     * computer, as in JavaScript.
     */
    private static String date(Object value) {
        if (value instanceof LocalDate || value instanceof LocalDateTime) {
            return value.toString();
        } else if (value instanceof OffsetDateTime) {
            return ((OffsetDateTime) value).toLocalDateTime().toString();
        } else if (value instanceof ZonedDateTime) {
            return ((ZonedDateTime) value).toLocalDateTime().toString();
        } else if (value instanceof Instant) {
            return LocalDateTime.ofInstant((Instant) value, ZoneId.systemDefault()).toString();
        } else if (value instanceof Date) {
            // Those for databases refuse to be turned into an Instant.
            return date(Instant.ofEpochMilli(((Date) value).getTime()));
        }
        return null;
    }

    private static void write(String text, StringBuilder out) {
        out.append('"');
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            boolean isPair = Character.isHighSurrogate(c)
                    && i + 1 < text.length()
                    && Character.isLowSurrogate(text.charAt(i + 1));
            if (c == '"' || c == '\\') {
                out.append('\\').append(c);
            } else if (isPair) {
                out.append(c).append(text.charAt(++i));
            } else if (c < ' ' || Character.isSurrogate(c)) {
                out.append(String.format("\\u%04x", (int) c));
            } else {
                out.append(c);
            }
        }
        out.append('"');
    }

    /** Writes a number, or returns null if it isn't a decimal number. */
    private static String number(Number number) {
        if (number instanceof Double || number instanceof Float) {
            double value = number.doubleValue();
            if (Double.isNaN(value) || Double.isInfinite(value)) {
                return null;
            }
            if (number instanceof Float) {
                return shortest(value, text -> Float.parseFloat(text) == number.floatValue());
            }
            return shortest(value, text -> Double.parseDouble(text) == value);
        }
        // Others are whole numbers, or decimals that keep their last zeros.
        try {
            return new BigDecimal(number.toString()).toString();
        } catch (NumberFormatException e) {
            return null;
        }
    }

    /**
     * Writes a number with as few digits as it takes to tell it from all others, exactly like JavaScript.
     * {@link Double#toString} can't be used, because it depends on the Java version.
     */
    private static String shortest(double value, Predicate<String> isSame) {
        if (value == 0) {
            return "0";
        }
        BigDecimal rounded = round(new BigDecimal(value), isSame).stripTrailingZeros();
        String digits = rounded.unscaledValue().abs().toString();
        // Where the decimal point goes, counted from the first digit.
        int point = digits.length() - rounded.scale();
        if (point > -6 && point <= 21) {
            return rounded.toPlainString();
        }
        String fraction = digits.length() > 1 ? "." + digits.substring(1) : "";
        return (value < 0 ? "-" : "") + digits.charAt(0) + fraction + "e" + (point > 0 ? "+" : "") + (point - 1);
    }

    private static BigDecimal round(BigDecimal exact, Predicate<String> isSame) {
        for (int precision = 1; ; precision++) {
            // The nearest number comes first. Next to a power of two, only the one on the other side may fit.
            for (RoundingMode mode : List.of(RoundingMode.HALF_EVEN, RoundingMode.UP, RoundingMode.DOWN)) {
                BigDecimal rounded = exact.round(new MathContext(precision, mode));
                if (isSame.test(rounded.toString())) {
                    return rounded;
                }
            }
        }
    }
}
