package dev.jui;

import dev.jui.component.Component;
import dev.jui.dom.AnchorNode;
import dev.jui.dom.Dom;
import dev.jui.dom.Element;
import dev.jui.dom.Node;
import dev.jui.signal.Owner;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.lang.reflect.InvocationTargetException;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Base64;
import java.util.Objects;

/**
 * Persistent JVM host for {@code jui dev} providing true in-window hot reload via
 * {@link URLClassLoader} without closing or recreating the GPUI window.
 *
 * <p>Reads line-delimited commands from {@code System.in}:
 * <ul>
 *   <li>{@code RELOAD\t<classesDir>\t<entryClassName>}</li>
 *   <li>{@code ERROR\t<base64Utf8ErrorMessage>}</li>
 *   <li>{@code QUIT}</li>
 * </ul>
 */
public final class DevRunner {
    private DevRunner() {}

    public static void main(String[] args) {
        if (args.length < 3) {
            System.err.println(
                    "Usage: dev.jui.DevRunner <title> <width> <height> [initialClassesDir entryClass | --error <base64>]"
            );
            System.exit(1);
        }

        String title = args[0];
        int width = Integer.parseInt(args[1]);
        int height = Integer.parseInt(args[2]);

        String initialClassesDir = null;
        String initialEntryClass = null;
        String initialError = null;

        if (args.length >= 5 && "--error".equals(args[3])) {
            initialError = decodeBase64(args[4]);
        } else if (args.length >= 5) {
            initialClassesDir = args[3];
            initialEntryClass = args[4];
        }

        DevSession session = new DevSession();
        final String startClassesDir = initialClassesDir;
        final String startEntryClass = initialEntryClass;
        final String startError = initialError;

        App.run(title, width, height, () -> (parent, anchor) -> {
            session.init(parent, anchor);
            if (startError != null) {
                session.showError(startError);
            } else if (startClassesDir != null && startEntryClass != null) {
                session.reload(Path.of(startClassesDir), startEntryClass);
            }
            startControlThread(session);
        });

        session.disposeAll();
    }

    private static void startControlThread(DevSession session) {
        Thread readerThread = new Thread(() -> {
            try (BufferedReader reader = new BufferedReader(
                    new InputStreamReader(System.in, StandardCharsets.UTF_8))) {
                String line;
                while ((line = reader.readLine()) != null) {
                    handleCommandLine(session, line);
                }
            } catch (IOException ignored) {
                // Stdin closed by parent CLI; allow window to close cleanly or stay alive until quit.
            }
        }, "jui-dev-control");
        readerThread.setDaemon(true);
        readerThread.start();
    }

    static void handleCommandLine(DevSession session, String line) {
        if (line.isEmpty()) {
            return;
        }
        if ("QUIT".equals(line)) {
            App.quit();
            return;
        }
        if (line.startsWith("RELOAD\t")) {
            String rest = line.substring("RELOAD\t".length());
            int tab = rest.indexOf('\t');
            if (tab > 0) {
                Path classesDir = Path.of(rest.substring(0, tab));
                String entryClass = rest.substring(tab + 1);
                App.dispatch(() -> session.reload(classesDir, entryClass));
            }
            return;
        }
        if (line.startsWith("ERROR\t")) {
            String message = decodeBase64(line.substring("ERROR\t".length()));
            App.dispatch(() -> session.showError(message));
        }
    }

    static String decodeBase64(String encoded) {
        byte[] bytes = Base64.getDecoder().decode(encoded.trim());
        return new String(bytes, StandardCharsets.UTF_8);
    }

    /**
     * Manages the active hot-reloaded component tree, its isolated {@link URLClassLoader},
     * and the in-window compile/runtime error overlay.
     */
    public static final class DevSession {
        private Element hostParent;
        private AnchorNode errorAnchor;
        private AnchorNode appAnchor;
        private Owner errorOwner;
        private Owner appOwner;
        private URLClassLoader activeClassLoader;
        private int generation = 0;

        public void init(Element parent, Node anchor) {
            this.hostParent = Objects.requireNonNull(parent, "parent");
            this.errorAnchor = Dom.createAnchor();
            this.appAnchor = Dom.createAnchor();
            parent.insertBefore(errorAnchor, anchor);
            parent.insertBefore(appAnchor, anchor);
        }

        public void reload(Path classesDir, String entryClassName) {
            URLClassLoader nextLoader = null;
            Component nextComponent;
            try {
                URL[] urls = new URL[] { classesDir.toAbsolutePath().toUri().toURL() };
                nextLoader = new URLClassLoader(urls, DevRunner.class.getClassLoader());
                Class<?> cls = Class.forName(entryClassName, true, nextLoader);
                Object instance = cls.getDeclaredConstructor().newInstance();
                if (!(instance instanceof Component comp)) {
                    throw new IllegalStateException(
                            "Entry class `" + entryClassName + "` does not implement dev.jui.component.Component");
                }
                nextComponent = comp;
            } catch (Throwable t) {
                closeQuietly(nextLoader);
                showError("Hot reload failed loading " + entryClassName + ":\n" + formatThrowable(t));
                return;
            }

            // Swap cleanly: clear any previous error overlay and old component tree,
            // then drop stale scoped CSS rules before the new generation registers its own.
            // Error overlay styles are inline attributes and are unaffected.
            clearError();
            disposeApp();
            Dom.clearCssRules();

            this.activeClassLoader = nextLoader;
            this.generation++;

            try {
                this.appOwner = Dom.mountTracked(hostParent, appAnchor, (p, a) -> nextComponent.mount(p, a));
                System.out.println("[jui dev] hot reloaded " + entryClassName + " (gen #" + generation + ")");
            } catch (Throwable t) {
                disposeApp();
                showError("Runtime error mounting " + entryClassName + ":\n" + formatThrowable(t));
            }
        }

        /**
         * Direct component swap helper (useful for unit tests without spawning javac/classloaders).
         */
        public void mountComponent(Component component) {
            Objects.requireNonNull(component, "component");
            clearError();
            disposeApp();
            Dom.clearCssRules();
            this.generation++;
            this.appOwner = Dom.mountTracked(hostParent, appAnchor, (p, a) -> component.mount(p, a));
        }

        public void showError(String message) {
            clearError();
            String safeMessage = (message == null || message.isBlank()) ? "Unknown compilation error" : message;
            this.errorOwner = Dom.mountTracked(hostParent, errorAnchor, (parent, anchor) -> {
                Element banner = Dom.createElement("div");
                banner.setClass("flex flex-col gap-2 p-4 w-full");
                banner.setAttr(
                        "style",
                        "background-color: #2a141c; color: #f38ba8; border-color: #f38ba8; border-width: 1px; border-radius: 8px;"
                );
                parent.insertBefore(banner, anchor);

                Element header = Dom.createElement("div");
                header.setClass("font-bold text-base");
                header.setAttr("style", "color: #f38ba8;");
                banner.appendChild(header);
                header.appendChild(Dom.createText("JUI Compile / Reload Error (fix & save to hot reload)"));

                String[] lines = safeMessage.replace("\r\n", "\n").split("\n");
                int maxLines = Math.min(lines.length, 24);
                for (int i = 0; i < maxLines; i++) {
                    String ln = lines[i];
                    if (ln.isEmpty()) {
                        continue;
                    }
                    Element row = Dom.createElement("p");
                    row.setClass("text-sm");
                    row.setAttr("style", "color: #f9e2af;");
                    banner.appendChild(row);
                    row.appendChild(Dom.createText(ln));
                }
                if (lines.length > maxLines) {
                    Element more = Dom.createElement("p");
                    more.setClass("text-sm");
                    more.setAttr("style", "color: #a6adc8;");
                    banner.appendChild(more);
                    more.appendChild(Dom.createText("... (" + (lines.length - maxLines) + " more lines in terminal)"));
                }
            });
        }

        public void clearError() {
            if (errorOwner != null) {
                errorOwner.dispose();
                errorOwner = null;
            }
        }

        public int generation() {
            return generation;
        }

        public boolean hasError() {
            return errorOwner != null;
        }

        public void disposeAll() {
            clearError();
            disposeApp();
        }

        private void disposeApp() {
            if (appOwner != null) {
                appOwner.dispose();
                appOwner = null;
            }
            closeQuietly(activeClassLoader);
            activeClassLoader = null;
        }

        private static void closeQuietly(URLClassLoader loader) {
            if (loader != null) {
                try {
                    loader.close();
                } catch (IOException ignored) {
                }
            }
        }

        private static String formatThrowable(Throwable t) {
            Throwable cause = (t instanceof InvocationTargetException ite && ite.getTargetException() != null)
                    ? ite.getTargetException()
                    : t;
            StringWriter sw = new StringWriter();
            cause.printStackTrace(new PrintWriter(sw));
            return sw.toString();
        }
    }
}
