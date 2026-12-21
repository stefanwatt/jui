package workbench.model;

import dev.jui.context.Context;
import dev.jui.context.ContextKey;
import dev.jui.signal.ReactiveMap;

/** Shared context keys used to pass the Workbench reactive store down the component tree. */
public final class WorkbenchContext {
    public static final ContextKey<ReactiveMap<String, String>> STORE =
            Context.create("workbench.store");

    private WorkbenchContext() {}
}
