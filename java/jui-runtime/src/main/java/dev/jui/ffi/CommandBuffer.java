package dev.jui.ffi;

import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Objects;

/**
 * Little-endian binary command buffer encoder implementing the JUI v0.2 DOM mutation protocol (opcodes 0x01..0x0F).
 */
public final class CommandBuffer {
    public static final byte OP_CREATE_ELEMENT = 0x01;
    public static final byte OP_CREATE_TEXT = 0x02;
    public static final byte OP_REMOVE_NODE = 0x03;
    public static final byte OP_APPEND_CHILD = 0x04;
    public static final byte OP_INSERT_BEFORE = 0x05;
    public static final byte OP_SET_TEXT = 0x06;
    public static final byte OP_SET_CLASS = 0x07;
    public static final byte OP_SET_ATTR = 0x08;
    public static final byte OP_REGISTER_EVENT = 0x09;
    public static final byte OP_UNREGISTER_EVENT = 0x0A;
    public static final byte OP_REGISTER_CSS_RULE = 0x0B;
    public static final byte OP_CREATE_ANCHOR = 0x0C;
    public static final byte OP_REMOVE_ATTR = 0x0D;
    public static final byte OP_CLEAR_CHILDREN = 0x0E;
    public static final byte OP_CLEAR_CSS_RULES = 0x0F;

    private static final int INITIAL_CAPACITY = 4096;

    private byte[] buf;
    private int pos;

    public CommandBuffer() {
        this(INITIAL_CAPACITY);
    }

    public CommandBuffer(int initialCapacity) {
        this.buf = new byte[Math.max(64, initialCapacity)];
    }

    /**
     * 0x01 CREATE_ELEMENT: node_id: u32, tag_len: u16, tag_utf8: [u8; tag_len]
     */
    public void createElement(int nodeId, String tag) {
        Objects.requireNonNull(tag, "tag");
        byte[] tagBytes = tag.getBytes(StandardCharsets.UTF_8);
        checkU16Length(tagBytes.length, "tag");
        ensureCapacity(1 + 4 + 2 + tagBytes.length);
        writeU8(OP_CREATE_ELEMENT);
        writeU32(nodeId);
        writeU16(tagBytes.length);
        writeBytes(tagBytes);
    }

    /**
     * 0x02 CREATE_TEXT: node_id: u32, text_len: u32, text_utf8: [u8; text_len]
     */
    public void createText(int nodeId, String text) {
        byte[] textBytes = utf8(text);
        ensureCapacity(1 + 4 + 4 + textBytes.length);
        writeU8(OP_CREATE_TEXT);
        writeU32(nodeId);
        writeU32(textBytes.length);
        writeBytes(textBytes);
    }

    /**
     * 0x03 REMOVE_NODE: node_id: u32
     */
    public void removeNode(int nodeId) {
        ensureCapacity(1 + 4);
        writeU8(OP_REMOVE_NODE);
        writeU32(nodeId);
    }

    /**
     * 0x04 APPEND_CHILD: parent_id: u32, child_id: u32
     */
    public void appendChild(int parentId, int childId) {
        ensureCapacity(1 + 4 + 4);
        writeU8(OP_APPEND_CHILD);
        writeU32(parentId);
        writeU32(childId);
    }

    /**
     * 0x05 INSERT_BEFORE: parent_id: u32, child_id: u32, anchor_id: u32 (anchor_id == 0 => append at end)
     */
    public void insertBefore(int parentId, int childId, int anchorId) {
        ensureCapacity(1 + 4 + 4 + 4);
        writeU8(OP_INSERT_BEFORE);
        writeU32(parentId);
        writeU32(childId);
        writeU32(anchorId);
    }

    /**
     * 0x06 SET_TEXT: node_id: u32, text_len: u32, text_utf8: [u8; text_len]
     */
    public void setText(int nodeId, String text) {
        byte[] textBytes = utf8(text);
        ensureCapacity(1 + 4 + 4 + textBytes.length);
        writeU8(OP_SET_TEXT);
        writeU32(nodeId);
        writeU32(textBytes.length);
        writeBytes(textBytes);
    }

    /**
     * 0x07 SET_CLASS: node_id: u32, class_len: u32, class_utf8: [u8; class_len]
     */
    public void setClass(int nodeId, String className) {
        byte[] classBytes = utf8(className);
        ensureCapacity(1 + 4 + 4 + classBytes.length);
        writeU8(OP_SET_CLASS);
        writeU32(nodeId);
        writeU32(classBytes.length);
        writeBytes(classBytes);
    }

    /**
     * 0x08 SET_ATTR: node_id: u32, key_len: u16, key_utf8, val_len: u32, val_utf8
     */
    public void setAttr(int nodeId, String key, String value) {
        Objects.requireNonNull(key, "key");
        byte[] keyBytes = key.getBytes(StandardCharsets.UTF_8);
        checkU16Length(keyBytes.length, "key");
        byte[] valBytes = utf8(value);
        ensureCapacity(1 + 4 + 2 + keyBytes.length + 4 + valBytes.length);
        writeU8(OP_SET_ATTR);
        writeU32(nodeId);
        writeU16(keyBytes.length);
        writeBytes(keyBytes);
        writeU32(valBytes.length);
        writeBytes(valBytes);
    }

    /**
     * 0x09 REGISTER_EVENT: node_id: u32, event_type: u8, callback_id: u32
     */
    public void registerEvent(int nodeId, byte eventType, int callbackId) {
        ensureCapacity(1 + 4 + 1 + 4);
        writeU8(OP_REGISTER_EVENT);
        writeU32(nodeId);
        writeU8(eventType);
        writeU32(callbackId);
    }

    /**
     * 0x0A UNREGISTER_EVENT: node_id: u32, event_type: u8
     */
    public void unregisterEvent(int nodeId, byte eventType) {
        ensureCapacity(1 + 4 + 1);
        writeU8(OP_UNREGISTER_EVENT);
        writeU32(nodeId);
        writeU8(eventType);
    }

    /**
     * 0x0B REGISTER_CSS_RULE: selector_len: u16, selector_utf8, props_len: u32, props_utf8
     */
    public void registerCssRule(String selector, String declarations) {
        Objects.requireNonNull(selector, "selector");
        byte[] selBytes = selector.getBytes(StandardCharsets.UTF_8);
        checkU16Length(selBytes.length, "selector");
        byte[] propsBytes = utf8(declarations);
        ensureCapacity(1 + 2 + selBytes.length + 4 + propsBytes.length);
        writeU8(OP_REGISTER_CSS_RULE);
        writeU16(selBytes.length);
        writeBytes(selBytes);
        writeU32(propsBytes.length);
        writeBytes(propsBytes);
    }

    /**
     * 0x0C CREATE_ANCHOR: node_id: u32
     */
    public void createAnchor(int nodeId) {
        ensureCapacity(1 + 4);
        writeU8(OP_CREATE_ANCHOR);
        writeU32(nodeId);
    }

    /**
     * 0x0D REMOVE_ATTR: node_id: u32, key_len: u16, key_utf8: [u8; key_len]
     */
    public void removeAttr(int nodeId, String key) {
        Objects.requireNonNull(key, "key");
        byte[] keyBytes = key.getBytes(StandardCharsets.UTF_8);
        checkU16Length(keyBytes.length, "key");
        ensureCapacity(1 + 4 + 2 + keyBytes.length);
        writeU8(OP_REMOVE_ATTR);
        writeU32(nodeId);
        writeU16(keyBytes.length);
        writeBytes(keyBytes);
    }

    /**
     * 0x0E CLEAR_CHILDREN: parent_id: u32
     */
    public void clearChildren(int parentId) {
        ensureCapacity(1 + 4);
        writeU8(OP_CLEAR_CHILDREN);
        writeU32(parentId);
    }

    /**
     * 0x0F CLEAR_CSS_RULES: no payload
     */
    public void clearCssRules() {
        ensureCapacity(1);
        writeU8(OP_CLEAR_CSS_RULES);
    }

    public int size() {
        return pos;
    }

    public boolean isEmpty() {
        return pos == 0;
    }

    public void clear() {
        pos = 0;
    }

    public byte[] toByteArray() {
        return Arrays.copyOf(buf, pos);
    }

    /**
     * Flushes all buffered bytes to {@code sink} and clears the buffer.
     * No-op if the buffer is empty. Safe under re-entrancy because bytes are copied before invoking {@code sink}.
     */
    public void flushTo(CommandSink sink) {
        Objects.requireNonNull(sink, "sink");
        if (pos == 0) {
            return;
        }
        byte[] payload = Arrays.copyOf(buf, pos);
        pos = 0;
        sink.flush(payload, payload.length);
    }

    private static byte[] utf8(String s) {
        return s == null ? new byte[0] : s.getBytes(StandardCharsets.UTF_8);
    }

    private static void checkU16Length(int len, String fieldName) {
        if (len > 0xFFFF) {
            throw new IllegalArgumentException(fieldName + " UTF-8 length exceeds u16 max (65535): " + len);
        }
    }

    private void ensureCapacity(int additional) {
        int needed = pos + additional;
        if (needed <= buf.length) {
            return;
        }
        int nextCap = buf.length;
        while (nextCap < needed) {
            nextCap = nextCap << 1;
        }
        buf = Arrays.copyOf(buf, nextCap);
    }

    private void writeU8(int v) {
        buf[pos++] = (byte) (v & 0xFF);
    }

    private void writeU16(int v) {
        buf[pos++] = (byte) (v & 0xFF);
        buf[pos++] = (byte) ((v >>> 8) & 0xFF);
    }

    private void writeU32(int v) {
        buf[pos++] = (byte) (v & 0xFF);
        buf[pos++] = (byte) ((v >>> 8) & 0xFF);
        buf[pos++] = (byte) ((v >>> 16) & 0xFF);
        buf[pos++] = (byte) ((v >>> 24) & 0xFF);
    }

    private void writeBytes(byte[] bytes) {
        if (bytes.length == 0) {
            return;
        }
        System.arraycopy(bytes, 0, buf, pos, bytes.length);
        pos += bytes.length;
    }
}
