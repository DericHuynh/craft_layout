//! UI copy. Project names, issue titles, and comments come from the records.

use crate::model::{Priority, Status};
use craft_ui::messages;

#[messages]
pub enum StatusText {
    #[text("Backlog")] Backlog,
    #[text("Todo")] Todo,
    #[text("In progress")] InProgress,
    #[text("In review")] Review,
    #[text("Done")] Done,
}
craft_ui::messages_for! { Status => StatusText { Backlog, Todo, InProgress, Review, Done } }

#[messages]
pub enum PriorityText {
    #[text("Urgent")] Urgent,
    #[text("High")] High,
    #[text("Medium")] Medium,
    #[text("Low")] Low,
}
craft_ui::messages_for! { Priority => PriorityText { Urgent, High, Medium, Low } }

#[messages(namespace = "Tracker")]
pub enum Msg {
    #[text("Tracker")] Tracker,
    #[text("Dashboard")] Dashboard,
    #[text("Issues")] Issues,
    #[text("Board")] Board,
    #[text("Projects")] Projects,
    #[text("Settings")] Settings,
    #[text("Issue #{0}")] Issue(u32),
    #[text("←")] Left,
    #[text("→")] Right,
    #[text("New issue")] NewIssue,
    #[text("Title")] Title,
    #[text("What needs doing?")] TitleHint,
    #[text("Project")] Project,
    #[text("Cancel")] Cancel,
    #[text("Create")] Create,
    #[text("Created issue #{0}")] CreatedIssue(u32),

    #[text("Activity")] Activity,
    #[text("Retry")] Retry,
    #[text("Loading…")] Loading,
    #[text("The server didn't answer")] ServerUnavailable,
    #[text("Open")] Open,
    #[text("Unassigned")] Unassigned,
    #[text("My open issues")] MyOpenIssues,
    #[text("Recently updated")] RecentlyUpdated,

    #[text("Search issues")] SearchIssues,
    #[text("Any status")] AnyStatus,
    #[text("Anyone")] Anyone,
    #[text("{0} issues")] IssueCount(usize),
    #[text("{0} selected")] Selected(usize),
    #[text("Mark done")] MarkDone,
    #[text("{0} issues marked done")] MarkedDone(usize),
    #[text("Assign to me")] AssignToMe,
    #[text("Select")] Select,
    #[text("#{0} · {1}")] CardPriority(u32, PriorityText),

    #[text("No such issue")] MissingIssue,
    #[text("Back")] Back,
    #[text("Open in window")] OpenWindow,
    #[text("Edit")] Edit,
    #[text("Done")] FinishEditing,
    #[text("Status")] Status,
    #[text("Priority")] Priority,
    #[text("Assignee")] Assignee,
    #[text("Comments")] Comments,
    #[text("Add a comment")] AddComment,
    #[text("Comment")] Comment,
    #[text("A title can't be empty")] EmptyTitle,
    #[text("{0} · {1}")] StatusAndPriority(StatusText, PriorityText),
    #[text("{0} comments")] CommentCount(usize),

    #[text("New project")] NewProject,
    #[text("Name")] Name,
    #[text("Key")] Key,
    #[text("ABC")] KeyExample,
    #[text("Three capital letters, used in issue ids")] KeyHint,
    #[text("A project needs a name")] MissingProjectName,
    #[text("The key is three capital letters")] InvalidKey,
    #[text("That key is taken")] DuplicateKey,
    #[text("{0} open")] OpenCount(usize),
    #[text("Created {0}")] CreatedProject(String),

    #[text("Blue")] Blue,
    #[text("Green")] Green,
    #[text("Purple")] Purple,
    #[text("Orange")] Orange,
    #[text("Dark mode")] DarkMode,
    #[text("Follow the theme's dark colors")] DarkModeHint,
    #[text("Compact rows")] CompactRows,
    #[text("Tighter lists")] CompactRowsHint,
    #[text("Accent")] Accent,
}
