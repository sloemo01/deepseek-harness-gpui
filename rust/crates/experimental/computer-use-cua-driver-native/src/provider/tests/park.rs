//! A window on the hidden display: asked about each time, brought back when
//! the turn ends.
use super::places::{Calls, Person, ids, mac};
use super::session_apps::{act, begin_turn};
use super::*;
use crate::modelling::tests::Folder;

fn moves(calls: &Calls) -> Vec<Value> {
    let parks = |call: &&Value| call["method"] == "park";
    calls.lock().unwrap().iter().filter(parks).map(|call| call["action"].clone()).collect()
}

/// A chat asks for the window to come back in a task of its own.
async fn until(done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the window did not come back");
}

#[tokio::test]
async fn parking_is_offered_asked_about_each_time_and_undone_at_the_end_of_the_turn() {
    let _live = LIVE.lock().await;
    let (provider, calls, asked) = mac("Allow");
    assert_eq!(provider.capabilities("test-park").await["parkWindows"], true);
    let agent = live_session("test-park");
    begin_turn(&agent, 1);
    let window = json!({ "pid": 7, "window_id": 5 });
    for _ in 0..2 {
        let result = act(&provider, &agent, "park_window", window.clone()).await;
        assert!(!result.is_error, "{:?}", result.content);
    }
    assert_eq!(ids(&asked), ["cua-app-access", "cua-park-window", "cua-park-window"]);
    let card = asked.lock().unwrap()[1].clone();
    assert_eq!((&card["intent"]["kind"], &card["intent"]["approve"]), (&json!("approval"), &json!("Allow")));
    assert_eq!(moves(&calls), ["park", "park"]);
    agent.end_driver_turn(1);
    until(|| moves(&calls).iter().any(|action| action == "restore")).await;
}

#[tokio::test]
async fn a_window_the_person_wants_to_keep_stays_where_it_is() {
    let _live = LIVE.lock().await;
    let (provider, calls, asked) = mac("Deny");
    let agent = live_session("test-park-refused");
    begin_turn(&agent, 1);
    let result = act(&provider, &agent, "park_window", json!({ "pid": 7, "window_id": 5 })).await;
    let said = format!("{:?}", result.content);
    assert!(result.is_error && said.contains("Work in it where it is"), "{said}");
    assert_eq!(ids(&asked), ["cua-app-access", "cua-park-window"]);
    assert!(moves(&calls).is_empty());
}

/// The same with the helper itself. `DSH_COMPUTER_USE_PROGRAM` is the helper,
/// `DSH_TEST_WINDOW` a process and its window with a button "Add 3", such as
/// `91 4021`. Whoever runs this looks where the window is afterwards.
#[tokio::test]
#[ignore = "moves a window of this Mac"]
async fn the_helper_parks_a_window_works_in_it_and_brings_it_back() {
    let _live = LIVE.lock().await;
    let named = std::env::var("DSH_TEST_WINDOW").expect("DSH_TEST_WINDOW names a window");
    let (pid, window) = named.split_once(' ').expect("a process and a window");
    let of = |more: Value| {
        let mut arguments = json!({ "pid": pid.parse::<i64>().unwrap(), "window_id": window.parse::<i64>().unwrap() });
        arguments.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        arguments
    };
    let home = Folder::new();
    let helper = Helper::new(crate::helper::program(), home.0.join("home"));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let asked = Calls::default();
    let provider = Arc::new(ComputerUse::new(helper, access, Arc::new(Person { answer: "Allow", asked: asked.clone() })));
    provider.permitted.store(true, Ordering::Relaxed);
    let agent = live_session("test-park-helper");
    begin_turn(&agent, 1);
    let press = json!({ "steps": [{ "tool": "click", "args": { "role": "button", "name": "Add 3" }, "times": 2, "expect": { "text": "Total: 6" } }] });
    for (tool, arguments) in [("park_window", json!({})), ("get_window_state", json!({ "include_screenshot": false })), ("run_steps", press)] {
        let result = act(&provider, &agent, tool, of(arguments)).await;
        let said = format!("{:?}", result.content);
        println!("{tool}: {}", said.chars().take(700).collect::<String>());
        assert!(!result.is_error, "{tool}: {said}");
    }
    assert_eq!(ids(&asked), ["cua-app-access", "cua-park-window"]);
    agent.end_driver_turn(1);
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    provider.helper.stop().await;
}

/// A drag from one parked window into another with the helper itself.
/// `DSH_TEST_DRAG` is `pid window x y` for where something to drag is, then
/// the same for where it can be dropped, in points of each window. Whoever
/// runs this looks whether it arrived.
#[tokio::test]
#[ignore = "moves windows of this Mac"]
async fn the_helper_drops_from_one_parked_window_into_another() {
    let _live = LIVE.lock().await;
    let named = std::env::var("DSH_TEST_DRAG").expect("DSH_TEST_DRAG names two places");
    let n: Vec<i64> = named.split(' ').map(|part| part.parse().unwrap()).collect();
    let [pid, window, x, y, other_pid, other, to_x, to_y] = n[..] else { panic!("eight numbers") };
    let home = Folder::new();
    let helper = Helper::new(crate::helper::program(), home.0.join("home"));
    let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
    let asked = Calls::default();
    let provider = Arc::new(ComputerUse::new(helper, access, Arc::new(Person { answer: "Allow", asked: asked.clone() })));
    provider.permitted.store(true, Ordering::Relaxed);
    let agent = live_session("test-drag-helper");
    begin_turn(&agent, 1);
    for (pid, window) in [(pid, window), (other_pid, other)] {
        let at = json!({ "pid": pid, "window_id": window });
        let parked = act(&provider, &agent, "park_window", at.clone()).await;
        assert!(!parked.is_error, "{:?}", parked.content);
        let info = provider.helper.request(json!({ "method": "window_info", "windows": [window] })).await.unwrap();
        let bounds: Vec<f64> = info["windows"][window.to_string()]["bounds"].as_array().unwrap().iter().map(|part| part.as_f64().unwrap()).collect();
        let frame = Frame { picture: (bounds[2], bounds[3]), bounds: Some([bounds[0], bounds[1], bounds[2], bounds[3]]) };
        provider.frames.lock().unwrap().insert(window, frame);
    }
    let drag = json!({ "pid": pid, "window_id": window, "picture": false, "events": [
        { "do": "down", "x": x, "y": y },
        { "do": "move", "x": to_x, "y": to_y, "window_id": other },
        { "do": "up" },
    ] });
    let result = act(&provider, &agent, "gesture", drag).await;
    println!("{:?}", result.content);
    assert!(!result.is_error);
    assert!(ids(&asked).iter().all(|id| ["cua-app-access", "cua-park-window"].contains(&id.as_str())), "{:?}", ids(&asked));
    agent.end_driver_turn(1);
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    provider.helper.stop().await;
}
