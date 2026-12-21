package dev.jui.signal;

import java.util.AbstractList;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Objects;
import java.util.RandomAccess;
import java.util.function.Predicate;
import java.util.function.UnaryOperator;

/**
 * Mutable {@link List} backed by fine-grained reactive signals.
 *
 * <p>Reads track a single coarse {@code version} signal ({@code size()} / {@code isEmpty()} track
 * a dedicated {@code size} signal). Mutations bump the affected signals inside {@link Signal#batch}
 * so dependent effects run once, without allocating per-index signals.
 */
public final class ReactiveList<T> extends AbstractList<T> implements RandomAccess {
    private final List<T> items = new ArrayList<>();
    private final State<Long> version;
    private final State<Integer> size;

    public ReactiveList() {
        this.version = Signal.state(0L);
        this.size = Signal.state(0);
    }

    public ReactiveList(Collection<? extends T> initial) {
        Objects.requireNonNull(initial, "initial");
        this.items.addAll(initial);
        this.version = Signal.state(0L);
        this.size = Signal.state(initial.size());
    }

    @SafeVarargs
    public ReactiveList(T... initial) {
        Objects.requireNonNull(initial, "initial");
        for (T item : initial) {
            this.items.add(item);
        }
        this.version = Signal.state(0L);
        this.size = Signal.state(this.items.size());
    }

    // ---- Reads ----

    @Override
    public T get(int index) {
        version.get();
        return items.get(index);
    }

    @Override
    public int size() {
        size.get();
        return items.size();
    }

    @Override
    public boolean isEmpty() {
        size.get();
        return items.isEmpty();
    }

    @Override
    public Iterator<T> iterator() {
        version.get();
        return new Itr();
    }

    @Override
    public boolean contains(Object o) {
        version.get();
        return items.contains(o);
    }

    @Override
    public int indexOf(Object o) {
        version.get();
        return items.indexOf(o);
    }

    @Override
    public int lastIndexOf(Object o) {
        version.get();
        return items.lastIndexOf(o);
    }

    @Override
    public Object[] toArray() {
        version.get();
        return items.toArray();
    }

    @Override
    public <A> A[] toArray(A[] a) {
        version.get();
        return items.toArray(a);
    }

    @Override
    public boolean equals(Object o) {
        version.get();
        if (o == this) {
            return true;
        }
        if (!(o instanceof List<?> other)) {
            return false;
        }
        if (items.size() != other.size()) {
            return false;
        }
        Iterator<T> mine = items.iterator();
        Iterator<?> theirs = other.iterator();
        while (mine.hasNext() && theirs.hasNext()) {
            if (!Objects.equals(mine.next(), theirs.next())) {
                return false;
            }
        }
        return !mine.hasNext() && !theirs.hasNext();
    }

    @Override
    public int hashCode() {
        version.get();
        return items.hashCode();
    }

    @Override
    public String toString() {
        version.get();
        return items.toString();
    }

    // ---- Mutations ----

    @Override
    public boolean add(T element) {
        Signal.batch(() -> {
            items.add(element);
            bump(true, items.size());
        });
        return true;
    }

    @Override
    public void add(int index, T element) {
        Signal.batch(() -> {
            items.add(index, element);
            bump(true, items.size());
        });
    }

    @Override
    public T set(int index, T element) {
        T[] previous = uncheckedArray(1);
        Signal.batch(() -> {
            previous[0] = items.set(index, element);
            bump(true, items.size());
        });
        return previous[0];
    }

    @Override
    public T remove(int index) {
        T[] removed = uncheckedArray(1);
        Signal.batch(() -> {
            removed[0] = items.remove(index);
            bump(true, items.size());
        });
        return removed[0];
    }

    @Override
    public boolean remove(Object o) {
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            boolean removed = items.remove(o);
            if (removed) {
                changed[0] = true;
                bump(true, items.size());
            }
        });
        return changed[0];
    }

    @Override
    public void clear() {
        Signal.batch(() -> {
            if (!items.isEmpty()) {
                items.clear();
                bump(true, 0);
            }
        });
    }

    @Override
    public boolean addAll(Collection<? extends T> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            if (items.addAll(c)) {
                changed[0] = true;
                bump(true, items.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean addAll(int index, Collection<? extends T> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            if (items.addAll(index, c)) {
                changed[0] = true;
                bump(true, items.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean removeAll(Collection<?> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            int oldSize = items.size();
            if (items.removeAll(c)) {
                changed[0] = true;
                bump(oldSize != items.size(), items.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean retainAll(Collection<?> c) {
        Objects.requireNonNull(c, "c");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            int oldSize = items.size();
            if (items.retainAll(c)) {
                changed[0] = true;
                bump(oldSize != items.size(), items.size());
            }
        });
        return changed[0];
    }

    @Override
    public boolean removeIf(Predicate<? super T> filter) {
        Objects.requireNonNull(filter, "filter");
        boolean[] changed = new boolean[1];
        Signal.batch(() -> {
            int oldSize = items.size();
            if (items.removeIf(filter)) {
                changed[0] = true;
                bump(oldSize != items.size(), items.size());
            }
        });
        return changed[0];
    }

    @Override
    public void replaceAll(UnaryOperator<T> operator) {
        Objects.requireNonNull(operator, "operator");
        Signal.batch(() -> {
            items.replaceAll(operator);
            bump(true, items.size());
        });
    }

    @Override
    public void sort(Comparator<? super T> c) {
        Signal.batch(() -> {
            items.sort(c);
            bump(true, items.size());
        });
    }

    @Override
    protected void removeRange(int fromIndex, int toIndex) {
        Signal.batch(() -> {
            if (fromIndex < toIndex) {
                items.subList(fromIndex, toIndex).clear();
                bump(true, items.size());
            }
        });
    }

    @Override
    public List<T> subList(int fromIndex, int toIndex) {
        version.get();
        return super.subList(fromIndex, toIndex);
    }

    private void bump(boolean sizeChanged, int newSize) {
        version.update(v -> v + 1L);
        if (sizeChanged) {
            size.set(newSize);
        }
    }

    @SuppressWarnings("unchecked")
    private T[] uncheckedArray(int length) {
        return (T[]) new Object[length];
    }

    private final class Itr implements Iterator<T> {
        private int cursor;
        private int lastRet = -1;

        @Override
        public boolean hasNext() {
            version.get();
            return cursor < items.size();
        }

        @Override
        public T next() {
            version.get();
            if (cursor >= items.size()) {
                throw new NoSuchElementException();
            }
            T value = items.get(cursor);
            lastRet = cursor++;
            return value;
        }

        @Override
        public void remove() {
            if (lastRet < 0) {
                throw new IllegalStateException();
            }
            ReactiveList.this.remove(lastRet);
            cursor = lastRet;
            lastRet = -1;
        }
    }
}
