//! Migration unit `u100a`: shared `dsh` core profile bundle.
//!
//! The TypeScript module intentionally exports no runtime API. Its substance is
//! the package-adjacent `cordis.patch.yml`, which the native profile composer
//! resolves through the bundle manifest's `dsh.bundle.patch` field. Keeping this
//! unit empty is therefore the behaviorally correct port rather than a missing
//! implementation: there is no JavaScript function, class, service, or side
//! effect in the oracle module to reproduce.
//!
//! Native integration must not invent a second composition source here. It
//! should load the declarative patch at profile-composition time and treat this
//! crate as the stable Rust home for any future runtime glue explicitly added
//! to the upstream bundle contract.

pub const NAME: &str = "@deepseek-ai/dsh-base";

pub const PATCHES: &[(&str, &str)] = &[(
    "cordis.patch.yml",
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/oracle/cordis.patch.yml"
    )),
)];

#[cfg(test)]
mod tests {
    #[test]
    fn notes_do_not_hide_a_repeated_call_and_waiting_does_not_count() {
        let row = super::PATCHES[0].1.split("- id: repeat-tool-reminder").nth(1).expect("row");
        let row = row.split("\n    - id: ").next().expect("row end");
        assert!(row.contains("\n        exclude: [todo_write, team_task_update, update_goal]\n"));
        assert!(row.contains("\n        restartCountAfter: [wait_agent, job_output, ask_user_question]\n"));
    }
}
