use super::*;

#[test]
fn live_mode_retries_do_not_duplicate_events() {
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;

    let projections = SessionProjectionRuntime::new();
    projections.register_projection(Arc::new(TeamProjectionUnit)).unwrap();
    let header = SessionHeader::new(SessionId::from("team-test"), 0);
    let session = LiveSession::new(header, vec![]).unwrap();
    let _attached = projections.attach(&session);
    let agent = Agent::compose(session, AgentOptions::default()).unwrap();
    let before = agent.event_count();
    select_mode(&agent, &projections, false).unwrap();
    assert_eq!(agent.event_count(), before);
    select_mode(&agent, &projections, true).unwrap();
    select_mode(&agent, &projections, true).unwrap();
    assert_eq!(agent.event_count(), before + 1);
    assert_eq!(root_state(&agent, &projections).enabled, Some(true));
    select_mode(&agent, &projections, false).unwrap();
    assert_eq!(agent.event_count(), before + 2);
    assert_eq!(root_state(&agent, &projections).enabled, Some(false));
}

#[test]
fn a_new_root_session_starts_with_the_default() {
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::{SessionHeader, SessionOrigin};
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;

    let projections = SessionProjectionRuntime::new();
    projections.register_projection(Arc::new(TeamProjectionUnit)).unwrap();
    let open = |id: &str, origin: Option<SessionOrigin>, stored| {
        let header = SessionHeader { origin, ..SessionHeader::new(SessionId::from(id), 0) };
        let agent = Agent::compose(LiveSession::new(header, stored).unwrap(), AgentOptions::default()).unwrap();
        select_default(&agent, &projections);
        agent
    };
    let modes = |agent: &Arc<Agent>| agent.events_from(0).into_iter().filter(|event| event.kind == "team/mode").count();
    let new = open("new", None, vec![]);
    assert_eq!(modes(&new), 1);
    select_mode(&new, &projections, false).unwrap();
    // A stored session keeps what it has, and a subagent follows its root.
    let stored: Vec<_> = new.events_from(0);
    let before = stored.len();
    assert_eq!(open("new", None, stored).event_count(), before);
    assert_eq!(modes(&open("child", Some(SessionOrigin::Subagent), vec![])), 0);
}
