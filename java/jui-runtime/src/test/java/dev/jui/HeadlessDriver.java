package dev.jui;

import dev.jui.component.Component;
import dev.jui.component.MountHandle;
import dev.jui.dom.Dom;
import dev.jui.dom.EventRegistry;
import dev.jui.ffi.CommandSink;
import dev.jui.signal.Signal;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HexFormat;
import java.util.List;
import java.util.Queue;
import java.util.concurrent.ConcurrentLinkedQueue;

/**
 * Headless line-protocol driver used by the Rust E2E harness.
 *
 * <p>Mounts a compiled entry component into {@link Dom} with a capturing {@link CommandSink},
 * emits each flushed binary command buffer as a {@code BATCH <hex>} line, and accepts
 * synthetic event lines ({@code CLICK <cbId>}, {@code INPUT <cbId> <text>},
 * {@code CHANGE <cbId> <value>}, {@code KEYDOWN <cbId> <key>},
 * {@code MOUSEENTER <cbId>}, {@code MOUSELEAVE <cbId>}, {@code MOUSEDOWN <cbId>},
 * {@code MOUSEUP <cbId>}, {@code DISPOSE}, {@code COUNT}, {@code QUIT}) on stdin.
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
        Queue<Runnable> dispatched = new ConcurrentLinkedQueue<>();
        App.setDispatcher(dispatched::add);
        MountHandle rootHandle;
        long mountNanos = 0L;
        try {
            if (args.length < 1) {
                throw new IllegalArgumentException("usage: dev.jui.HeadlessDriver <entry-fqn>");
            }
            String entryFqn = args[0];
            Dom.resetForTesting(sink);
            App.setDispatcher(dispatched::add);
            Class<?> cls = Class.forName(entryFqn);
            Object instance = cls.getDeclaredConstructor().newInstance();
            if (!(instance instanceof Component component)) {
                throw new IllegalArgumentException(entryFqn + " does not implement dev.jui.component.Component");
            }
            long mountStart = System.nanoTime();
            rootHandle = Dom.mountTracked(Dom.root(), null, (parent, anchor) -> component.mount(parent, anchor));
            Dom.flush();
            drainDispatched(dispatched);
            mountNanos = System.nanoTime() - mountStart;
        } catch (Throwable t) {
            t.printStackTrace(System.err);
            protocol.println("ERROR " + HEX.formatHex(t.toString().getBytes(StandardCharsets.UTF_8)));
            protocol.flush();
            return;
        }

        emitBatches(protocol, sink);
        protocol.println("TIMING_MOUNT " + mountNanos);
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
                    long t0 = System.nanoTime();
                    if (trimmed.equals("DISPOSE")) {
                        rootHandle.unmount();
                        Dom.flush();
                    } else if (trimmed.equals("COUNT") || trimmed.equals("PUMP")) {
                        // Query-only command; PUMP also drains any queued App.dispatch tasks below.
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
                            EventRegistry.dispatch(
                                    cbId,
                                    EventRegistry.EVENT_INPUT,
                                    unescapePayload(rest.substring(sep + 1)));
                        }
                    } else if (trimmed.startsWith("CHANGE ")) {
                        String rest = trimmed.substring("CHANGE ".length());
                        int sep = rest.indexOf(' ');
                        if (sep < 0) {
                            EventRegistry.dispatch(Integer.parseInt(rest), EventRegistry.EVENT_CHANGE, "");
                        } else {
                            int cbId = Integer.parseInt(rest.substring(0, sep));
                            EventRegistry.dispatch(
                                    cbId,
                                    EventRegistry.EVENT_CHANGE,
                                    unescapePayload(rest.substring(sep + 1)));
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
                    } else if (trimmed.startsWith("MOUSEENTER ")) {
                        EventRegistry.dispatch(
                                Integer.parseInt(trimmed.substring("MOUSEENTER ".length()).trim()),
                                EventRegistry.EVENT_MOUSEENTER,
                                "");
                    } else if (trimmed.startsWith("MOUSELEAVE ")) {
                        EventRegistry.dispatch(
                                Integer.parseInt(trimmed.substring("MOUSELEAVE ".length()).trim()),
                                EventRegistry.EVENT_MOUSELEAVE,
                                "");
                    } else if (trimmed.startsWith("MOUSEDOWN ")) {
                        EventRegistry.dispatch(
                                Integer.parseInt(trimmed.substring("MOUSEDOWN ".length()).trim()),
                                EventRegistry.EVENT_MOUSEDOWN,
                                "");
                    } else if (trimmed.startsWith("MOUSEUP ")) {
                        EventRegistry.dispatch(
                                Integer.parseInt(trimmed.substring("MOUSEUP ".length()).trim()),
                                EventRegistry.EVENT_MOUSEUP,
                                "");
                    } else {
                        throw new IllegalArgumentException("unknown command: " + trimmed);
                    }
                    drainDispatched(dispatched);
                    long elapsedNanos = System.nanoTime() - t0;
                    emitBatches(protocol, sink);
                    protocol.println("TIMING " + elapsedNanos);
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

    private static String unescapePayload(String raw) {
        if (raw.indexOf('\\') < 0) {
            return raw;
        }
        StringBuilder out = new StringBuilder(raw.length());
        for (int i = 0; i < raw.length(); i++) {
            char ch = raw.charAt(i);
            if (ch == '\\' && i + 1 < raw.length()) {
                char next = raw.charAt(i + 1);
                if (next == 'n') {
                    out.append('\n');
                    i++;
                    continue;
                }
                if (next == 'r') {
                    out.append('\r');
                    i++;
                    continue;
                }
                if (next == '\\') {
                    out.append('\\');
                    i++;
                    continue;
                }
            }
            out.append(ch);
        }
        return out.toString();
    }

    private static void drainDispatched(Queue<Runnable> dispatched) {
        int guard = 0;
        Runnable task;
        while ((task = dispatched.poll()) != null) {
            if (++guard > 10_000) {
                throw new IllegalStateException("Infinite App.dispatch loop detected in headless driver");
            }
            Signal.batch(task);
            Dom.flush();
        }
    }

    private static void emitBatches(PrintStream protocol, CapturingSink sink) {
        for (byte[] batch : sink.drain()) {
            protocol.println("BATCH " + HEX.formatHex(batch));
        }
    }
}
