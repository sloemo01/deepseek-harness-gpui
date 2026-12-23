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
