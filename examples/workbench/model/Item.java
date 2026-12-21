package workbench.model;

public record Item(int id, String title, String category, boolean done, String notes) {
    public Item toggle() {
        return new Item(id, title, category, !done, notes);
    }

    public Item withNotes(String nextNotes) {
        return new Item(id, title, category, done, nextNotes);
    }

    public String statusBadge() {
        return done ? "[x]" : "[ ]";
    }

    public String summary() {
        return statusBadge() + " " + title;
    }
}
