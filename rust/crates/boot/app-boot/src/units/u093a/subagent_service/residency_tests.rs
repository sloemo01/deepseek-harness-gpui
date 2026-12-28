//! Finished children leave memory, and more children than places wait.

use super::tests::{HoldModel, service_with_model, settlement_notice};
use super::*;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Default)]
struct Residency {
    keeps: AtomicBool,
    short: AtomicBool,
    unloaded: Mutex<Vec<String>>,
    service: OnceLock<std::sync::Weak<NativeSubagentService>>,
    /// Each child told of before it left, and whether it was still loaded.
    unloading: Mutex<Vec<(String, bool)>>,
}

struct Shared(Arc<Residency>);

#[async_trait]
impl ChildResidency for Shared {
    fn keeps(&self, _child: &Agent) -> bool {
        self.0.keeps.load(Ordering::SeqCst)
    }
    async fn unloading(&self, child: &SessionId) {
        let service = self
            .0
            .service
            .get()
            .and_then(std::sync::Weak::upgrade)
            .unwrap();
        let seen = (child.to_string(), loaded(&service, child.as_str()));
        self.0.unloading.lock().unwrap().push(seen);
    }
    fn unloaded(&self, child: &SessionId) {
        self.0.unloaded.lock().unwrap().push(child.to_string());
    }
    fn short_of_memory(&self) -> bool {
        self.0.short.load(Ordering::SeqCst)
    }
}

async fn until(what: impl Fn() -> bool) {
    for _ in 0..1000 {
        if what() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("it never happened");
}

async fn service(
    root: &std::path::Path,
) -> (Arc<NativeSubagentService>, Arc<Agent>, Arc<Residency>) {
    let (service, parent) = service_with_model(root, Arc::new(HoldModel)).await;
    let residency = Arc::<Residency>::default();
    residency.service.set(Arc::downgrade(&service)).unwrap();
    service.bind_residency(Box::new(Shared(residency.clone())));
    (service, parent, residency)
}

fn task(prompt: &str, label: &str) -> Value {
    json!({ "prompt": prompt, "label": label, "name": label, "delivery": "parent" })
}

fn loaded(service: &NativeSubagentService, id: &str) -> bool {
    service.agents.get(&SessionId::from(id)).is_some()
}

/// Waits for the child's turn and stops it. One about to start cannot be stopped.
async fn stop(service: &NativeSubagentService, id: &str) {
    let child = service.exact_live_by_id(id).unwrap();
    until(|| child.status() == AgentRuntimeStatus::Running && !child.inbox_state().has_pending())
        .await;
    service.interrupt_child(id).unwrap();
}

fn id_of(receipt: &Value) -> String {
    receipt["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_finished_child_leaves_memory_and_a_message_brings_it_back() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, residency) = service(root.path()).await;
    let receipt = service
        .start_activation(parent.clone(), task("go", "one"))
        .await
        .unwrap();
    let id = id_of(&receipt);
    let child = Arc::downgrade(&service.exact_live_by_id(&id).unwrap());
    let notice = settlement_notice(&parent).await;
    until(|| residency.unloaded.lock().unwrap().contains(&id)).await;

    assert_eq!(*residency.unloading.lock().unwrap(), [(id.clone(), true)]);
    assert!(!loaded(&service, &id));
    until(|| child.upgrade().is_none()).await;
    assert!(
        service
            .persistence
            .materialized_session(&SessionId::from(id.as_str()))
            .is_none()
    );
    assert!(service.children_snapshot().is_empty());
    // It is still a member of the tree, and its result can be read.
    let listed = service.list_descendants("parent").await.unwrap();
    assert_eq!(listed[0]["id"], json!(id), "{listed}");
    let result = service.activation_result(&id).await.unwrap();
    assert_eq!(result["stopReason"], "completed");
    assert!(notice.to_string().contains("one"), "{notice}");

    let more = json!([{ "type": "text", "text": "HOLD" }]);
    service
        .send_message(parent.clone(), &id, more)
        .await
        .unwrap();
    until(|| service.child_works(&id)).await;
    let read = || {
        format!(
            "{:?}",
            service
                .exact_live_by_id(&id)
                .unwrap()
                .session()
                .derive_messages()
                .unwrap()
        )
    };
    until(|| read().contains("HOLD")).await;
    assert!(
        read().contains("go"),
        "its earlier work came back: {}",
        read()
    );
    stop(&service, &id).await;
    until(|| !loaded(&service, &id)).await;
}

#[tokio::test]
async fn a_child_whose_chat_is_open_stays_until_it_closes() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, residency) = service(root.path()).await;
    residency.keeps.store(true, Ordering::SeqCst);
    let id = id_of(
        &service
            .start_activation(parent.clone(), task("go", "one"))
            .await
            .unwrap(),
    );
    settlement_notice(&parent).await;
    service.unload_finished().await;
    assert!(loaded(&service, &id));

    residency.keeps.store(false, Ordering::SeqCst);
    service.unload_finished().await;
    assert!(!loaded(&service, &id));
}

#[tokio::test]
async fn a_child_stays_while_its_own_children_do() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, _) = service(root.path()).await;
    let upper = id_of(
        &service
            .start_activation(parent.clone(), task("HOLD", "upper"))
            .await
            .unwrap(),
    );
    let upper_agent = service.exact_live_by_id(&upper).unwrap();
    let lower = id_of(
        &service
            .start_activation(upper_agent, task("HOLD", "lower"))
            .await
            .unwrap(),
    );
    stop(&service, &upper).await;
    settlement_notice(&parent).await;
    service.unload_finished().await;
    assert!(loaded(&service, &upper) && loaded(&service, &lower));

    stop(&service, &lower).await;
    until(|| !loaded(&service, &lower)).await;
}

/// Starts `label` in the background, as one of several tool calls of a step.
fn call(
    service: &Arc<NativeSubagentService>,
    parent: &Arc<Agent>,
    label: &str,
) -> dsh_prelude::tokio::task::JoinHandle<Result<Value, String>> {
    let (service, parent, request) = (service.clone(), parent.clone(), task("HOLD", label));
    dsh_prelude::tokio::spawn(async move { service.start_when_free(parent, request).await })
}

/// Gives the chat a turn that lasts, as while it waits for its tool calls.
async fn in_turn(
    service: &Arc<NativeSubagentService>,
    parent: &Arc<Agent>,
) -> Arc<AgentTurnComposer> {
    let composer = service.install_composer(parent);
    parent
        .followup(UserMessage::new_text("HOLD", "user"))
        .unwrap();
    until(|| parent.status() == AgentRuntimeStatus::Running && !parent.inbox_state().has_pending())
        .await;
    composer
}

#[tokio::test]
async fn calls_beyond_the_limit_wait_for_a_place() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, _) = service(root.path()).await;
    service.set_limits(3, 1);
    let _turn = in_turn(&service, &parent).await;
    let first = id_of(&call(&service, &parent, "one").await.unwrap().unwrap());
    let second = call(&service, &parent, "two");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!second.is_finished());
    assert_eq!(service.capacity(&parent.id())["running"], 1);

    stop(&service, &first).await;
    let second = id_of(&second.await.unwrap().unwrap());
    assert!(service.child_works(&second));

    // A child holds the place it would wait for.
    let child = service.exact_live_by_id(&second).unwrap();
    let refused = service
        .start_when_free(child, task("go", "below"))
        .await
        .unwrap_err();
    assert!(refused.contains("subagent limit reached"), "{refused}");
    // Who asks for the result itself decides what to do about the limit.
    let request = json!({ "prompt": "go", "label": "own", "delivery": "caller" });
    let refused = service
        .start_when_free(parent.clone(), request)
        .await
        .unwrap_err();
    assert!(refused.contains("subagent limit reached"), "{refused}");
}

#[tokio::test]
async fn only_some_children_start_at_the_same_time() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, _) = service(root.path()).await;
    service.set_limits(3, 5000);
    let _turn = in_turn(&service, &parent).await;
    for child in 0..places::STARTING {
        let label = format!("child-{child}");
        call(&service, &parent, &label).await.unwrap().unwrap();
    }
    let records: Vec<_> = service.children.lock().unwrap().values().cloned().collect();
    // Each one has its place in this line only until it asks its model.
    until(|| {
        records
            .iter()
            .all(|record| record.begun.load(Ordering::SeqCst))
    })
    .await;
    assert!(service.has_place(&parent));

    for record in &records {
        record.begun.store(false, Ordering::SeqCst);
    }
    let next = call(&service, &parent, "next");
    // The message does not end this wait, which is short.
    parent
        .steer(UserMessage::new_text("Are you there?", "user"))
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!next.is_finished() && !service.has_place(&parent) && service.may_grow(&parent));
    records[0].begun.store(true, Ordering::SeqCst);
    service.announce_places();
    let next = id_of(&next.await.unwrap().unwrap());
    assert!(service.child_works(&next));
}

#[tokio::test]
async fn a_message_of_the_person_ends_the_wait() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, _) = service(root.path()).await;
    service.set_limits(3, 1);
    let _turn = in_turn(&service, &parent).await;
    call(&service, &parent, "one").await.unwrap().unwrap();
    let waiting = call(&service, &parent, "two");
    parent
        .steer(UserMessage::new_text("a report", "subagent-settled"))
        .unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(!waiting.is_finished());

    parent
        .steer(UserMessage::new_text("Are you there?", "user"))
        .unwrap();
    let refused = waiting.await.unwrap().unwrap_err();
    assert!(refused.contains("the user sent a message"), "{refused}");
}

#[tokio::test]
async fn stopping_the_chat_drops_the_starts_that_wait() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, _) = service(root.path()).await;
    service.set_limits(3, 1);
    let _turn = in_turn(&service, &parent).await;
    let first = id_of(&call(&service, &parent, "one").await.unwrap().unwrap());
    let waiting = ["two", "three"].map(|label| call(&service, &parent, label));
    tokio::time::sleep(Duration::from_millis(50)).await;

    parent
        .cancel(dsh_core_agent::CancelCause::User, true)
        .unwrap();
    parent.when_idle().await;
    stop(&service, &first).await;
    for start in waiting {
        let refused = start.await.unwrap().unwrap_err();
        assert!(refused.contains("has ended"), "{refused}");
    }
    assert_eq!(service.capacity(&parent.id())["running"], 0);
}

#[tokio::test]
async fn a_computer_short_of_memory_starts_no_more_than_a_few() {
    let root = tempfile::tempdir().unwrap();
    let (service, parent, residency) = service(root.path()).await;
    service.set_limits(3, 100);
    residency.short.store(true, Ordering::SeqCst);
    let _turn = in_turn(&service, &parent).await;
    for label in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        call(&service, &parent, label).await.unwrap().unwrap();
    }
    let waiting = call(&service, &parent, "i");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!waiting.is_finished());

    residency.short.store(false, Ordering::SeqCst);
    waiting.await.unwrap().unwrap();
    assert_eq!(service.capacity(&parent.id())["running"], 9);
}
