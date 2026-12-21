package dev.jui.ffi;

/**
 * Destination for flushed binary DOM command buffers.
 * Production code uses {@link NativeHost#flushCommands(byte[], int)}; unit tests can plug in a recording sink.
 */
@FunctionalInterface
public interface CommandSink {
    void flush(byte[] bytes, int length);
}
