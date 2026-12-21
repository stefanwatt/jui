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
        // Parse the 4 trailing `|`-delimited modifier flags from the right so literal `|`
        // keys (encoded as `||0|1|0|0`) preserve `key == "|"`.
        int p4 = payload.lastIndexOf('|');
        int p3 = p4 > 0 ? payload.lastIndexOf('|', p4 - 1) : -1;
        int p2 = p3 > 0 ? payload.lastIndexOf('|', p3 - 1) : -1;
        int p1 = p2 > 0 ? payload.lastIndexOf('|', p2 - 1) : -1;
        if (p1 >= 0) {
            String tCtrl = payload.substring(p1 + 1, p2);
            String tShift = payload.substring(p2 + 1, p3);
            String tAlt = payload.substring(p3 + 1, p4);
            String tMeta = payload.substring(p4 + 1);
            if (isBooleanToken(tCtrl)
                    && isBooleanToken(tShift)
                    && isBooleanToken(tAlt)
                    && isBooleanToken(tMeta)) {
                return new KeyEvent(
                        payload.substring(0, p1),
                        parseBooleanToken(tCtrl),
                        parseBooleanToken(tShift),
                        parseBooleanToken(tAlt),
                        parseBooleanToken(tMeta));
            }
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
