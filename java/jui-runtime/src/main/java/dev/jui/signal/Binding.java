package dev.jui.signal;

import java.util.Objects;
import java.util.function.Consumer;
import java.util.function.Supplier;
import java.util.function.UnaryOperator;

/**
 * Two-way reactive binding used for {@code bind:*} directives and {@code $bindable} component props.
 *
 * <p>A binding exposes a getter ({@link #get()}), a setter ({@link #set(Object)}), and an atomic
 * updater ({@link #update(UnaryOperator)}). Typical bindings wrap an existing {@link State}
 * ({@link #ofState(State)}), a getter/setter pair ({@link #of(Supplier, Consumer)}), a local
 * state owned by the component ({@link #local(Object)}), or a one-way parent property that
 * allows local overrides until the parent supplies a new value ({@link #fromReadOnly}).
 */
public final class Binding<T> implements Supplier<T> {
    private final State<T> state;
    private final Supplier<T> getter;
    private final Consumer<T> setter;
    private final Supplier<T> parentGetter;
    private final Supplier<T> fallback;
    private T lastParent;
    private boolean hasParent;

    private Binding(
            State<T> state,
            Supplier<T> getter,
            Consumer<T> setter,
            Supplier<T> parentGetter,
            Supplier<T> fallback) {
        this.state = state;
        this.getter = getter;
        this.setter = setter;
        this.parentGetter = parentGetter;
        this.fallback = fallback;
    }

    /**
     * Reads the current value and subscribes the active observer (if any).
     */
    @Override
    public T get() {
        if (parentGetter != null) {
            T rawParent = parentGetter.get();
            if (!hasParent || !Objects.equals(rawParent, lastParent)) {
                lastParent = rawParent;
                hasParent = true;
                T resolved = rawParent != null
                        ? rawParent
                        : (fallback != null ? Signal.untracked(fallback) : null);
                if (state != null) {
                    state.syncExternal(resolved);
                }
            }
        }
        if (state != null) {
            return state.get();
        }
        return getter.get();
    }

    /**
     * Writes a new value, notifying any observers/subscribers.
     */
    public void set(T value) {
        ReactiveRuntime.checkUiThread();
        if (state != null) {
            state.set(value);
        } else {
            setter.accept(value);
        }
    }

    /**
     * Computes and stores a new value from the current value.
     *
     * @return the new value
     */
    public T update(UnaryOperator<T> updater) {
        ReactiveRuntime.checkUiThread();
        Objects.requireNonNull(updater, "updater");
        T current = Signal.untracked(this::get);
        T next = updater.apply(current);
        set(next);
        return next;
    }

    /**
     * Creates a binding backed by arbitrary getter/setter functions.
     */
    public static <T> Binding<T> of(Supplier<T> getter, Consumer<T> setter) {
        Objects.requireNonNull(getter, "getter");
        Objects.requireNonNull(setter, "setter");
        return new Binding<>(null, getter, setter, null, null);
    }

    /**
     * Creates a binding backed directly by a {@link State} signal.
     */
    public static <T> Binding<T> ofState(State<T> state) {
        Objects.requireNonNull(state, "state");
        return new Binding<>(state, state::get, state::set, null, null);
    }

    /**
     * Creates a standalone local binding backed by an internal {@link State}.
     * Used when a {@code $bindable} prop is omitted by its parent.
     */
    public static <T> Binding<T> local(T initial) {
        return ofState(Signal.state(initial));
    }

    /**
     * Creates a binding from a one-way parent supplier. Local writes override the parent value and
     * automatically reset whenever the parent supplies a different value. The optional
     * {@code fallback} supplies the value when the parent getter is absent or yields {@code null}.
     */
    public static <T> Binding<T> fromReadOnly(Supplier<T> parentGetter, Supplier<T> fallback) {
        Objects.requireNonNull(parentGetter, "parentGetter");
        Objects.requireNonNull(fallback, "fallback");
        T rawParent = Signal.untracked(parentGetter);
        T initial = rawParent != null ? rawParent : Signal.untracked(fallback);
        State<T> local = Signal.state(initial);
        Binding<T> binding = new Binding<>(local, local::get, local::set, parentGetter, fallback);
        binding.lastParent = rawParent;
        binding.hasParent = true;
        return binding;
    }
}
