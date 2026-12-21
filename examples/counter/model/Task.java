package counter.model;

/**
 * Plain Java record model used directly by JUI components.
 */
public record Task(int id, String title, boolean done) {
    public Task toggle() {
        return new Task(id, title, !done);
    }

    public String statusBadge() {
        return done ? "[x]" : "[ ]";
    }
}
