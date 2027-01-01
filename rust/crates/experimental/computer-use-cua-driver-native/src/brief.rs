//! What an answer says to the model without the parts that say nothing new:
//! each answer is sent again with every later request of the chat.

/// A toolbar's own actions, which every one of its items lists.
const TOOLBAR: &str = "custom_actions=[\"Move previous\",\"Move next\",\"Remove from toolbar\"]";
/// How the driver sent a pointer action. Every answer repeats it, and the
/// skill says what to do when a background action had no effect.
const ROUTES: [&str; 2] = ["(background CGEvent routed to the pid;", "(background: routed to the window's pid,"];
/// An identifier longer than this is made up by the application, such as the
/// one of a Safari window, and names nothing.
const LONGEST_ID: usize = 40;

pub fn brief(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        // The answer names the snapshot that holds; an older token is refused.
        .filter(|line| !line.starts_with("Invalidated snapshots "))
        .map(line)
        .collect();
    lines.join("\n")
}

fn line(line: &str) -> String {
    let mut line = line.to_owned();
    for route in ROUTES {
        while let Some(start) = line.find(route) {
            let rest = &line[start..];
            // A step of a batch is cut with dots inside this remark.
            let end = [rest.find(')').map(|at| at + 1), rest.find("...").map(|at| at + 3)].into_iter().flatten().min();
            line.replace_range(start..start + end.unwrap_or(rest.len()), "(background)");
        }
    }
    if line.starts_with("window_id=") {
        drop_field(&mut line, " ui_tree_revision=", |_| true);
    }
    if line.trim_start().starts_with("- ") {
        line = line.replace(TOOLBAR, "");
        drop_field(&mut line, "[id=", |id| id.starts_with("_NS:") || id.len() > LONGEST_ID);
        line = line.replace("[ ", "[").replace(" ]", "]").replace(" []", "");
    }
    line
}

/// Take out the first `key` with its value, which ends at a space or a
/// bracket, when the value is not worth keeping.
fn drop_field(line: &mut String, key: &str, useless: impl Fn(&str) -> bool) {
    let Some(start) = line.find(key) else { return };
    let value = start + key.len();
    let end = line[value..].find([' ', ']']).map_or(line.len(), |at| value + at);
    if useless(&line[value..end]) {
        let from = start + usize::from(key.starts_with('['));
        line.replace_range(from..end, "");
    }
}

#[cfg(test)]
mod tests {
    use super::brief;

    #[test]
    fn only_what_repeats_goes() {
        for (said, left) in [
            (
                "window_id=11 pid=53 size=1280x842 elements=263 snapshot_id=s2 ui_tree_revision=1798835484320700\n\n- [0] AXWindow \"Desk\" [id=SafariWindow?IsSecure=false&UUID=144AE9C9-8BEF-4740-889A-3282D2C5378B actions=[raise]]",
                "window_id=11 pid=53 size=1280x842 elements=263 snapshot_id=s2\n\n- [0] AXWindow \"Desk\" [actions=[raise]]",
            ),
            ("  - [2] AXMenuBar [id=_NS:1290 actions=[cancel]]", "  - [2] AXMenuBar [actions=[cancel]]"),
            ("  - AXWindow [id=_NS:1290]", "  - AXWindow"),
            ("  - [9] AXButton (New Tab) [id=NewTabButton actions=[press]]", "  - [9] AXButton (New Tab) [id=NewTabButton actions=[press]]"),
            (
                "    - [231] AXGroup [custom_actions=[\"Move previous\",\"Move next\",\"Remove from toolbar\"]]\n    - [243] AXButton (New Tab) [id=NewTabButton custom_actions=[\"Move previous\",\"Move next\",\"Remove from toolbar\"]]",
                "    - [231] AXGroup\n    - [243] AXButton (New Tab) [id=NewTabButton]",
            ),
            (
                "Posted click to pid 5 (background CGEvent routed to the pid; the hardware pointer was not moved, so apps may not receive it; retry with delivery_mode:\"foreground\" if nothing changed). Next.",
                "Posted click to pid 5 (background). Next.",
            ),
            (
                "1. click ok: Posted click to pid 5 (background CGEvent routed to the pid; the hardware pointer was not mov...; 1 check(s) held\n2. drag ok: in 500ms (background: routed to the window's pid, pointer not moved).; 1 check(s) held",
                "1. click ok: Posted click to pid 5 (background); 1 check(s) held\n2. drag ok: in 500ms (background).; 1 check(s) held",
            ),
            ("no change since s1.\nInvalidated snapshots s1: their element_tokens are stale.", "no change since s1."),
            ("The note says: [id=_NS:1]  and more", "The note says: [id=_NS:1]  and more"),
        ] {
            assert_eq!(brief(said), left);
        }
    }
}
