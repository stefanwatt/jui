package dev.jui.signal;

import java.util.AbstractCollection;
import java.util.AbstractMap;
import java.util.AbstractSet;
import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.NoSuchElementException;
import java.util.Objects;
import java.util.Set;

/**
 * Mutable {@link Map} backed by SvelteMap-style fine-grained signals.
 *
 * <p>Per-key {@link State} signals are lazily created only for existing keys. Reading a missing key
 * tracks a coarse {@code version} signal and allocates no per-key signal. Updating an existing key
 * only notifies observers of that key (plus coarse iteration observers), not observers of sibling
 * keys. {@code size()} tracks a dedicated {@code size} signal.
 */
public final class ReactiveMap<K, V> extends AbstractMap<K, V> {
    private static final Object ABSENT = new Object();

    private final Map<K, V> values = new LinkedHashMap<>();
    private final Map<K, State<Object>> keySignals = new HashMap<>();
    private final State<Long> version = Signal.state(0L);
    private final State<Integer> size = Signal.state(0);

    public ReactiveMap() {}

    public ReactiveMap(Map<? extends K, ? extends V> initial) {
        Objects.requireNonNull(initial, "initial");
        for (Map.Entry<? extends K, ? extends V> entry : initial.entrySet()) {
            K key = entry.getKey();
            V value = entry.getValue();
            values.put(key, value);
            keySignals.put(key, Signal.state(value));
        }
        size.set(values.size());
    }

    // ---- Reads ----

    @Override
    public int size() {
        size.get();
        return values.size();
    }

    @Override
    public boolean isEmpty() {
        size.get();
        return values.isEmpty();
    }

    @Override
    public boolean containsKey(Object key) {
        if (values.containsKey(key)) {
            signalForExisting(key).get();
            return true;
        }
        version.get();
        return false;
    }

    @Override
    @SuppressWarnings("unchecked")
    public V get(Object key) {
        if (values.containsKey(key)) {
            return (V) signalForExisting(key).get();
        }
        version.get();
        return null;
    }

    @Override
    public boolean containsValue(Object value) {
        version.get();
        return values.containsValue(value);
    }

    @Override
    public Set<Map.Entry<K, V>> entrySet() {
        return new EntrySetView();
    }

    @Override
    public Set<K> keySet() {
        return new KeySetView();
    }

    @Override
    public Collection<V> values() {
        return new ValuesView();
    }

    @Override
    public boolean equals(Object o) {
        version.get();
        return super.equals(o);
    }

    @Override
    public int hashCode() {
        version.get();
        return values.hashCode();
    }

    @Override
    public String toString() {
        version.get();
        return values.toString();
    }

    // ---- Mutations ----

    @Override
    @SuppressWarnings("unchecked")
    public V put(K key, V value) {
        Object[] previous = new Object[1];
        Signal.batch(() -> {
            boolean existed = values.containsKey(key);
            previous[0] = existed ? values.get(key) : null;
            if (existed && Objects.equals(previous[0], value)) {
                return;
            }
            values.put(key, value);
            if (existed) {
                State<Object> sig = keySignals.get(key);
                if (sig == null) {
                    keySignals.put(key, Signal.state(value));
                } else {
                    sig.set(value);
                }
            } else {
                keySignals.put(key, Signal.state(value));
                size.set(values.size());
                version.update(v -> v + 1L);
            }
        });
        return (V) previous[0];
    }

    @Override
    public void putAll(Map<? extends K, ? extends V> m) {
        Objects.requireNonNull(m, "m");
        Signal.batch(() -> {
            for (Map.Entry<? extends K, ? extends V> entry : m.entrySet()) {
                put(entry.getKey(), entry.getValue());
            }
        });
    }

    @Override
    @SuppressWarnings("unchecked")
    public V remove(Object key) {
        Object[] previous = new Object[1];
        boolean[] existed = new boolean[1];
        Signal.batch(() -> {
            if (!values.containsKey(key)) {
                return;
            }
            existed[0] = true;
            previous[0] = values.get(key);
            State<Object> sig = keySignals.remove(key);
            if (sig != null) {
                sig.set(ABSENT);
            }
            values.remove(key);
            size.set(values.size());
            version.update(v -> v + 1L);
        });
        return existed[0] ? (V) previous[0] : null;
    }

    @Override
    public void clear() {
        Signal.batch(() -> {
            if (values.isEmpty()) {
                return;
            }
            for (State<Object> sig : keySignals.values()) {
                sig.set(ABSENT);
            }
            keySignals.clear();
            values.clear();
            size.set(0);
            version.update(v -> v + 1L);
        });
    }

    @Override
    public boolean remove(Object key, Object value) {
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            if (!values.containsKey(key)) {
                return;
            }
            V current = values.get(key);
            if (Objects.equals(current, value)) {
                remove(key);
                changed[0] = true;
            }
        });
        return changed[0];
    }

    @Override
    public boolean replace(K key, V oldValue, V newValue) {
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            if (!values.containsKey(key)) {
                return;
            }
            V current = values.get(key);
            if (Objects.equals(current, oldValue)) {
                put(key, newValue);
                changed[0] = true;
            }
        });
        return changed[0];
    }

    @Override
    public V replace(K key, V value) {
        Object[] previous = new Object[1];
        boolean[] existed = new boolean[1];
        Signal.batch(() -> {
            if (values.containsKey(key)) {
                existed[0] = true;
                previous[0] = values.get(key);
                put(key, value);
            }
        });
        return existed[0] ? (V) previous[0] : null;
    }

    @SuppressWarnings("unchecked")
    private State<Object> signalForExisting(Object key) {
        K typedKey = (K) key;
        State<Object> sig = keySignals.get(typedKey);
        if (sig == null) {
            sig = Signal.state(values.get(typedKey));
            keySignals.put(typedKey, sig);
        }
        return sig;
    }

    // ---- Views ----

    private final class EntryView implements Map.Entry<K, V> {
        private final K key;

        EntryView(K key) {
            this.key = key;
        }

        @Override
        public K getKey() {
            return key;
        }

        @Override
        public V getValue() {
            return ReactiveMap.this.get(key);
        }

        @Override
        public V setValue(V value) {
            return ReactiveMap.this.put(key, value);
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Map.Entry<?, ?> other)) {
                return false;
            }
            return Objects.equals(key, other.getKey()) && Objects.equals(getValue(), other.getValue());
        }

        @Override
        public int hashCode() {
            V value = getValue();
            return Objects.hashCode(key) ^ Objects.hashCode(value);
        }

        @Override
        public String toString() {
            return key + "=" + getValue();
        }
    }

    private final class EntrySetView extends AbstractSet<Map.Entry<K, V>> {
        @Override
        public int size() {
            return ReactiveMap.this.size();
        }

        @Override
        public boolean isEmpty() {
            return ReactiveMap.this.isEmpty();
        }

        @Override
        public Iterator<Map.Entry<K, V>> iterator() {
            version.get();
            List<K> keys = new ArrayList<>(values.keySet());
            return new Iterator<>() {
                private int cursor;
                private K last;
                private boolean hasLast;

                @Override
                public boolean hasNext() {
                    return cursor < keys.size();
                }

                @Override
                public Map.Entry<K, V> next() {
                    if (cursor >= keys.size()) {
                        throw new NoSuchElementException();
                    }
                    last = keys.get(cursor++);
                    hasLast = true;
                    return new EntryView(last);
                }

                @Override
                public void remove() {
                    if (!hasLast) {
                        throw new IllegalStateException();
                    }
                    ReactiveMap.this.remove(last);
                    hasLast = false;
                }
            };
        }

        @Override
        public boolean contains(Object o) {
            if (!(o instanceof Map.Entry<?, ?> entry)) {
                return false;
            }
            version.get();
            if (!values.containsKey(entry.getKey())) {
                return false;
            }
            return Objects.equals(get(entry.getKey()), entry.getValue());
        }

        @Override
        public boolean remove(Object o) {
            if (!(o instanceof Map.Entry<?, ?> entry)) {
                return false;
            }
            if (!values.containsKey(entry.getKey())) {
                return false;
            }
            if (!Objects.equals(values.get(entry.getKey()), entry.getValue())) {
                return false;
            }
            ReactiveMap.this.remove(entry.getKey());
            return true;
        }

        @Override
        public void clear() {
            ReactiveMap.this.clear();
        }
    }

    private final class KeySetView extends AbstractSet<K> {
        @Override
        public int size() {
            return ReactiveMap.this.size();
        }

        @Override
        public boolean isEmpty() {
            return ReactiveMap.this.isEmpty();
        }

        @Override
        public Iterator<K> iterator() {
            version.get();
            List<K> keys = new ArrayList<>(values.keySet());
            return new Iterator<>() {
                private int cursor;
                private K last;
                private boolean hasLast;

                @Override
                public boolean hasNext() {
                    return cursor < keys.size();
                }

                @Override
                public K next() {
                    if (cursor >= keys.size()) {
                        throw new NoSuchElementException();
                    }
                    last = keys.get(cursor++);
                    hasLast = true;
                    return last;
                }

                @Override
                public void remove() {
                    if (!hasLast) {
                        throw new IllegalStateException();
                    }
                    ReactiveMap.this.remove(last);
                    hasLast = false;
                }
            };
        }

        @Override
        public boolean contains(Object o) {
            return ReactiveMap.this.containsKey(o);
        }

        @Override
        public boolean remove(Object o) {
            if (!values.containsKey(o)) {
                return false;
            }
            ReactiveMap.this.remove(o);
            return true;
        }

        @Override
        public void clear() {
            ReactiveMap.this.clear();
        }
    }

    private final class ValuesView extends AbstractCollection<V> {
        @Override
        public int size() {
            return ReactiveMap.this.size();
        }

        @Override
        public boolean isEmpty() {
            return ReactiveMap.this.isEmpty();
        }

        @Override
        public Iterator<V> iterator() {
            version.get();
            List<K> keys = new ArrayList<>(values.keySet());
            return new Iterator<>() {
                private int cursor;
                private K last;
                private boolean hasLast;

                @Override
                public boolean hasNext() {
                    return cursor < keys.size();
                }

                @Override
                public V next() {
                    if (cursor >= keys.size()) {
                        throw new NoSuchElementException();
                    }
                    last = keys.get(cursor++);
                    hasLast = true;
                    return ReactiveMap.this.get(last);
                }

                @Override
                public void remove() {
                    if (!hasLast) {
                        throw new IllegalStateException();
                    }
                    ReactiveMap.this.remove(last);
                    hasLast = false;
                }
            };
        }

        @Override
        public boolean contains(Object o) {
            return ReactiveMap.this.containsValue(o);
        }

        @Override
        public void clear() {
            ReactiveMap.this.clear();
        }
    }
}
