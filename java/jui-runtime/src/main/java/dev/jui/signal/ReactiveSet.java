package dev.jui.signal;

import java.util.AbstractSet;
import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.NoSuchElementException;
import java.util.Objects;
import java.util.Set;
import java.util.function.Predicate;

/**
 * Mutable {@link Set} backed by fine-grained reactive signals.
 *
 * <p>Existing elements have per-element presence signals. Missing-element checks and iteration track
 * a coarse {@code version} signal (allocating no per-element signals), and {@code size()} tracks a
 * dedicated {@code size} signal.
 */
public final class ReactiveSet<T> extends AbstractSet<T> {
    private final Set<T> elements = new LinkedHashSet<>();
    private final Map<T, State<Boolean>> presence = new HashMap<>();
    private final State<Long> version = Signal.state(0L);
    private final State<Integer> size = Signal.state(0);

    public ReactiveSet() {}

    public ReactiveSet(Collection<? extends T> initial) {
        Objects.requireNonNull(initial, "initial");
        for (T value : initial) {
            if (elements.add(value)) {
                presence.put(value, Signal.state(true));
            }
        }
        size.set(elements.size());
    }

    @SafeVarargs
    public ReactiveSet(T... initial) {
        Objects.requireNonNull(initial, "initial");
        for (T value : initial) {
            if (elements.add(value)) {
                presence.put(value, Signal.state(true));
            }
        }
        size.set(elements.size());
    }

    // ---- Reads ----

    @Override
    public int size() {
        size.get();
        return elements.size();
    }

    @Override
    public boolean isEmpty() {
        size.get();
        return elements.isEmpty();
    }

    @Override
    public boolean contains(Object o) {
        if (elements.contains(o)) {
            presenceSignal(o).get();
            return true;
        }
        version.get();
        return false;
    }

    @Override
    public Iterator<T> iterator() {
        version.get();
        return new Itr();
    }

    @Override
    public Object[] toArray() {
        version.get();
        return elements.toArray();
    }

    @Override
    public <A> A[] toArray(A[] a) {
        version.get();
        return elements.toArray(a);
    }

    @Override
    public boolean equals(Object o) {
        version.get();
        if (o == this) {
            return true;
        }
        if (!(o instanceof Set<?> other)) {
            return false;
        }
        if (elements.size() != other.size()) {
            return false;
        }
        return elements.equals(other);
    }

    @Override
    public int hashCode() {
        version.get();
        return elements.hashCode();
    }

    @Override
    public String toString() {
        version.get();
        return elements.toString();
    }

    // ---- Mutations ----

    @Override
    public boolean add(T value) {
        if (elements.contains(value)) {
            return false;
        }
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            if (elements.add(value)) {
                presence.put(value, Signal.state(true));
                changed[0] = true;
                bump(true, elements.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean remove(Object o) {
        if (!elements.contains(o)) {
            return false;
        }
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            if (elements.remove(o)) {
                State<Boolean> sig = presence.remove(o);
                if (sig != null) {
                    sig.set(false);
                }
                changed[0] = true;
                bump(true, elements.size());
            }
        });
        return changed[0];
    }

    @Override
    public void clear() {
        Signal.batch(() -> {
            if (elements.isEmpty()) {
                return;
            }
            for (State<Boolean> sig : presence.values()) {
                sig.set(false);
            }
            presence.clear();
            elements.clear();
            bump(true, 0);
        });
    }

    @Override
    public boolean addAll(Collection<? extends T> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            int before = elements.size();
            for (T value : c) {
                if (elements.contains(value)) {
                    continue;
                }
                elements.add(value);
                presence.put(value, Signal.state(true));
            }
            if (elements.size() != before) {
                changed[0] = true;
                bump(true, elements.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean removeAll(Collection<?> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            for (Object value : c) {
                if (!elements.contains(value)) {
                    continue;
                }
                elements.remove(value);
                State<Boolean> sig = presence.remove(value);
                if (sig != null) {
                    sig.set(false);
                }
                changed[0] = true;
            }
            if (changed[0]) {
                bump(true, elements.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean retainAll(Collection<?> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            Iterator<T> it = elements.iterator();
            while (it.hasNext()) {
                T value = it.next();
                if (!c.contains(value)) {
                    it.remove();
                    State<Boolean> sig = presence.remove(value);
                    if (sig != null) {
                        sig.set(false);
                    }
                    changed[0] = true;
                }
            }
            if (changed[0]) {
                bump(true, elements.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean removeIf(Predicate<? super T> filter) {
        Objects.requireNonNull(filter, "filter");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            Iterator<T> it = elements.iterator();
            while (it.hasNext()) {
                T value = it.next();
                if (filter.test(value)) {
                    it.remove();
                    State<Boolean> sig = presence.remove(value);
                    if (sig != null) {
                        sig.set(false);
                    }
                    changed[0] = true;
                }
            }
            if (changed[0]) {
                bump(true, elements.size());
            }
        });
        return changed[0];
    }

    private void bump(boolean sizeChanged, int newSize) {
        version.update(v -> v + 1L);
        if (sizeChanged) {
            size.set(newSize);
        }
    }

    @SuppressWarnings("unchecked")
    private State<Boolean> presenceSignal(Object key) {
        State<Boolean> sig = presence.get(key);
        if (sig == null) {
            sig = Signal.state(true);
            presence.put((T) key, sig);
        }
        return sig;
    }

    private final class Itr implements Iterator<T> {
        private final List<T> snapshot;
        private int cursor;
        private T last;
        private boolean hasLast;

        Itr() {
            version.get();
            this.snapshot = new ArrayList<>(elements);
        }

        @Override
        public boolean hasNext() {
            return cursor < snapshot.size();
        }

        @Override
        public T next() {
            if (cursor >= snapshot.size()) {
                throw new NoSuchElementException();
            }
            last = snapshot.get(cursor++);
            hasLast = true;
            return last;
        }

        @Override
        public void remove() {
            if (!hasLast) {
                throw new IllegalStateException();
            }
            ReactiveSet.this.remove(last);
            hasLast = false;
        }
    }
}
