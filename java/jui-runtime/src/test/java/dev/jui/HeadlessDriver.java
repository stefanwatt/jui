package dev.jui;

import dev.jui.component.Component;
import dev.jui.component.MountHandle;
import dev.jui.dom.Dom;
import dev.jui.dom.EventRegistry;
import dev.jui.ffi.CommandSink;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HexFormat;
import java.util.List;

/**
 * Headless line-protocol driver used by the Rust E2E harness.
 *
 * <p>Mounts a compiled entry component into {@link Dom} with a capturing {@link CommandSink},
 * emits each flushed binary command buffer as a {@code BATCH <hex>} line, and accepts
 * synthetic event lines ({@code CLICK <cbId>}, {@code INPUT <cbId> <text>},
 * {@code KEYDOWN <cbId> <key>}, {@code DISPOSE}, {@code COUNT}, {@code QUIT}) on stdin.
 *
 * <p>The actual process stdout is reserved for the protocol; {@code System.out} is redirected
 * to stderr so component effects (such as {@code System.out.println}) cannot corrupt it.
 */
public final class HeadlessDriver {
    private static final HexFormat HEX = HexFormat.of();

    private HeadlessDriver() {}

    private static final class CapturingSink implements CommandSink {
        private final List<byte[]> batches = new ArrayList<>();

        @Override
        public void flush(byte[] bytes, int length) {
            batches.add(Arrays.copyOf(bytes, length));
        }

        List<byte[]> drain() {
            List<byte[]> out = new ArrayList<>(batches);
            batches.clear();
            return out;
        }
    }

    public static void main(String[] args) {
        PrintStream protocol = System.out;
        System.setOut(System.err);

        CapturingSink sink = new CapturingSink();
        MountHandle rootHandle;
        try {
            if (args.length < 1) {
                throw new IllegalArgumentException("usage: dev.jui.HeadlessDriver <entry-fqn>");
            }
            String entryFqn = args[0];
            Dom.resetForTesting(sink);
            Class<?> cls = Class.forName(entryFqn);
            Object instance = cls.getDeclaredConstructor().newInstance();
            if (!(instance instanceof Component component)) {
                throw new IllegalArgumentException(entryFqn + " does not implement dev.jui.component.Component");
            }
            rootHandle = Dom.mountTracked(Dom.root(), null, (parent, anchor) -> component.mount(parent, anchor));
            Dom.flush();
        } catch (Throwable t) {
            t.printStackTrace(System.err);
            protocol.println("ERROR " + HEX.formatHex(t.toString().getBytes(StandardCharsets.UTF_8)));
            protocol.flush();
            return;
        }

        emitBatches(protocol, sink);
        protocol.println("READY " + EventRegistry.registeredCount());
        protocol.flush();

        try (BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8))) {
            String line;
            while ((line = in.readLine()) != null) {
                String trimmed = line.trim();
                if (trimmed.isEmpty()) {
                    continue;
                }
                if (trimmed.equals("QUIT")) {
                    protocol.println("BYE");
                    protocol.flush();
                    return;
                }
                try {
                    if (trimmed.equals("DISPOSE")) {
                        rootHandle.unmount();
                        Dom.flush();
                    } else if (trimmed.equals("COUNT")) {
                        // Query-only command; no DOM mutation.
                    } else if (trimmed.startsWith("CLICK ")) {
                        int cbId = Integer.parseInt(trimmed.substring("CLICK ".length()).trim());
                        EventRegistry.dispatch(cbId, EventRegistry.EVENT_CLICK, "");
                    } else if (trimmed.startsWith("INPUT ")) {
                        String rest = trimmed.substring("INPUT ".length());
                        int sep = rest.indexOf(' ');
                        if (sep < 0) {
                            EventRegistry.dispatch(Integer.parseInt(rest), EventRegistry.EVENT_INPUT, "");
                        } else {
                            int cbId = Integer.parseInt(rest.substring(0, sep));
                            EventRegistry.dispatch(cbId, EventRegistry.EVENT_INPUT, rest.substring(sep + 1));
                        }
                    } else if (trimmed.startsWith("KEYDOWN ")) {
                        String rest = trimmed.substring("KEYDOWN ".length());
                        int sep = rest.indexOf(' ');
                        if (sep < 0) {
                            EventRegistry.dispatch(Integer.parseInt(rest), EventRegistry.EVENT_KEYDOWN, "");
                        } else {
                            int cbId = Integer.parseInt(rest.substring(0, sep));
                            EventRegistry.dispatch(cbId, EventRegistry.EVENT_KEYDOWN, rest.substring(sep + 1));
                        }
                    } else {
                        throw new IllegalArgumentException("unknown command: " + trimmed);
                    }
                    emitBatches(protocol, sink);
                    protocol.println("OK " + EventRegistry.registeredCount());
                    protocol.flush();
                } catch (Throwable t) {
                    t.printStackTrace(System.err);
                    protocol.println("ERROR " + HEX.formatHex(t.toString().getBytes(StandardCharsets.UTF_8)));
                    protocol.flush();
                }
            }
        } catch (Throwable t) {
            t.printStackTrace(System.err);
        }
    }

    private static void emitBatches(PrintStream protocol, CapturingSink sink) {
        for (byte[] batch : sink.drain()) {
            protocol.println("BATCH " + HEX.formatHex(batch));
        }
    }
}
