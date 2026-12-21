package dev.jui.dom;

/**
 * Payload delivered to {@code onkeydown} / {@code onkeyup} handlers.
 *
 * <p>The native host encodes structured keyboard events as {@code key|ctrl|shift|alt|meta}
 * (for example {@code "k|1|0|0|0"}). Legacy plain key payloads such as {@code "Enter"}
 * remain supported and decode with all modifiers {@code false}.
 */
public record KeyEvent(String key, boolean ctrl, boolean shift, boolean alt, boolean meta) {

    public KeyEvent(String key) {
        this(key, false, false, false, false);
    }

    /** Alias for {@link #ctrl()} matching DOM's {@code event.ctrlKey}. */
    public boolean control() {
        return ctrl;
    }

    /**
     * Parses either the structured {@code key|ctrl|shift|alt|meta} payload or a legacy plain
     * key name.
     */
    public static KeyEvent fromPayload(String payload) {
        if (payload == null) {
            return new KeyEvent("");
        }
        String[] parts = payload.split("\\|", -1);
        if (parts.length == 5
                && isBooleanToken(parts[1])
                && isBooleanToken(parts[2])
                && isBooleanToken(parts[3])
                && isBooleanToken(parts[4])) {
            return new KeyEvent(
                    parts[0],
                    parseBooleanToken(parts[1]),
                    parseBooleanToken(parts[2]),
                    parseBooleanToken(parts[3]),
                    parseBooleanToken(parts[4]));
        }
        return new KeyEvent(payload);
    }

    private static boolean isBooleanToken(String token) {
        return "1".equals(token)
                || "0".equals(token)
                || "true".equalsIgnoreCase(token)
                || "false".equalsIgnoreCase(token);
    }

    private static boolean parseBooleanToken(String token) {
        return "1".equals(token) || "true".equalsIgnoreCase(token);
    }
}
