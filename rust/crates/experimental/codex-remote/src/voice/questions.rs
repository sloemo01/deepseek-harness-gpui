//! A question of the agent, asked aloud and answered in the person's own words.
//! One that offers choices is answered on the screen.
use super::talk::heard_as;
use crate::rpc::Fault;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{sync::oneshot, time::Instant};

/// How long the voice may take to begin asking.
pub const DELIVERY: Duration = Duration::from_secs(15);
/// How long an answer the voice repeats as a request is known as an echo.
const ECHO: Duration = Duration::from_secs(10);

pub type Answer = Result<Value, Fault>;
fn unanswered(message: &str) -> Fault {
    Fault::internal(message)
}

/// Whether the person must choose or confirm, which is done on the screen.
pub fn needs_screen(request: &Value) -> bool {
    let choice = |question: &Value| {
        question["options"].as_array().is_some_and(|options| !options.is_empty()) || !question["intent"].is_null()
    };
    request["questions"].as_array().into_iter().flatten().any(choice)
}

struct Pending {
    number: u64,
    /// Each question's id and text.
    questions: Vec<(Value, String)>,
    answers: Vec<Value>,
    reply: oneshot::Sender<Answer>,
    /// Counts the questions that were put to the voice.
    asked: u64,
    /// The voice has not been heard asking yet.
    waits: bool,
    repeated: String,
}
#[derive(Default)]
pub struct Questions {
    pending: Option<Pending>,
    recent: Vec<(String, Instant)>,
    count: u64,
}
/// A question to say, and the time it was put, for [`Questions::late`].
pub struct Ask {
    pub text: String,
    pub turn: (u64, u64),
}
/// What became of something that was said.
pub enum Taken {
    /// It had nothing to do with a question.
    No,
    Yes,
    /// It answered one, and this one is next.
    Next(Ask),
}

impl Questions {
    pub fn active(&self) -> bool {
        self.pending.as_ref().is_some_and(|held| !held.reply.is_closed())
    }
    pub fn open(&mut self, request: &Value) -> Result<(Ask, oneshot::Receiver<Answer>), Fault> {
        if self.active() {
            return Err(unanswered("Another voice question is still open"));
        }
        let list = request["questions"].as_array().filter(|list| !list.is_empty() && !needs_screen(request));
        let list = list.ok_or_else(|| unanswered("The question needs the DSH answer form"))?;
        let (reply, answer) = oneshot::channel();
        self.count += 1;
        self.pending = Some(Pending {
            number: self.count,
            questions: list.iter().map(|one| (one["id"].clone(), one["question"].as_str().unwrap_or("").into())).collect(),
            answers: vec![],
            reply,
            asked: 0,
            waits: false,
            repeated: String::new(),
        });
        Ok((self.next().expect("the first question"), answer))
    }
    fn next(&mut self) -> Option<Ask> {
        let held = self.pending.as_mut()?;
        held.asked += 1;
        (held.waits, held.repeated) = (true, String::new());
        Some(Ask { text: held.questions.get(held.answers.len())?.1.clone(), turn: (held.number, held.asked) })
    }
    pub fn fail(&mut self, message: &str) {
        if let Some(held) = self.pending.take() {
            let _ = held.reply.send(Err(unanswered(message)));
        }
    }
    /// The voice should have asked by now.
    pub fn late(&mut self, turn: (u64, u64)) {
        if self.pending.as_ref().is_some_and(|held| held.waits && (held.number, held.asked) == turn) {
            self.fail("No voice response to the question");
        }
    }
    /// Take what was said. A request the voice made of it is never an answer:
    /// it need not be what the person said.
    pub fn hear(&mut self, text: &str, request: bool) -> Taken {
        let key = heard_as(text);
        self.recent.retain(|(_, at)| at.elapsed() < ECHO);
        if request && self.recent.iter().any(|(said, _)| *said == key) {
            return Taken::Yes;
        }
        // Nobody waits for the answer to a question that was withdrawn.
        self.pending.take_if(|held| held.reply.is_closed());
        let Some(held) = &mut self.pending else { return Taken::No };
        if request || text.trim().is_empty() {
            return Taken::Yes;
        }
        let id = held.questions[held.answers.len()].0.clone();
        self.recent.push((key, Instant::now()));
        held.answers.push(json!({ "id": id, "selected": [], "custom": text.trim() }));
        if held.answers.len() < held.questions.len() {
            return self.next().map_or(Taken::Yes, Taken::Next);
        }
        if let Some(held) = self.pending.take() {
            let _ = held.reply.send(Ok(json!({ "answers": held.answers })));
        }
        Taken::Yes
    }
    /// The question that is open, for [`Questions::hear_for`].
    pub fn place(&self) -> Option<(u64, usize)> {
        self.pending.as_ref().map(|held| (held.number, held.answers.len()))
    }
    /// Take an answer that was held back, if its question is still the one.
    pub fn hear_for(&mut self, place: (u64, usize), text: &str) -> Taken {
        if self.place() == Some(place) { self.hear(text, false) } else { Taken::No }
    }
    /// The voice was heard; once it has said the question, the person has time.
    pub fn voice(&mut self, text: &str) {
        let Some(held) = self.pending.as_mut().filter(|held| held.waits && !text.is_empty()) else { return };
        let key = heard_as(&held.questions[held.answers.len()].1);
        held.repeated.push_str(&heard_as(text));
        let over = held.repeated.chars().count().saturating_sub(2048);
        held.repeated = held.repeated.chars().skip(over).collect();
        if !key.is_empty() && held.repeated.contains(&key) {
            held.waits = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(questions: &mut Questions, list: Value) -> (Ask, oneshot::Receiver<Answer>) {
        questions.open(&json!({ "questions": list })).ok().expect("it can be asked")
    }
    fn message(answer: Result<Answer, oneshot::error::TryRecvError>) -> String {
        answer.unwrap().unwrap_err().message().to_owned()
    }

    #[tokio::test]
    async fn answers_are_the_person_s_own_words() {
        let mut questions = Questions::default();
        let list = json!([{ "id": "where", "question": "Which city?" }, { "id": "why", "question": "Why?" }]);
        let (first, mut answer) = ask(&mut questions, list);
        assert_eq!(first.text, "Which city?");
        assert!(matches!(questions.hear("a guessed city", true), Taken::Yes));
        let Taken::Next(next) = questions.hear("東京都です。", false) else { panic!("the next question") };
        assert_eq!(next.text, "Why?");
        assert!(matches!(questions.hear("東京都です", true), Taken::Yes));
        assert!(matches!(questions.hear("Parce que je connais la ville.", false), Taken::Yes));
        assert_eq!(answer.try_recv().unwrap().unwrap(), json!({ "answers": [
            { "id": "where", "selected": [], "custom": "東京都です。" },
            { "id": "why", "selected": [], "custom": "Parce que je connais la ville." },
        ] }));
        assert!(matches!(questions.hear("東京都です", true), Taken::Yes), "an echo after the answer");
        assert!(matches!(questions.hear("something else", true), Taken::No));
    }
    #[tokio::test]
    async fn a_choice_needs_the_screen() {
        let mut questions = Questions::default();
        for more in [json!({ "options": [{ "label": "Tokyo" }] }), json!({ "intent": { "kind": "approval" } })] {
            let mut question = json!({ "id": "where", "question": "Which city?" });
            question.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let refused = questions.open(&json!({ "questions": [question] })).err().unwrap();
            assert!(refused.message().contains("DSH answer form"));
        }
        assert!(!questions.active());
    }
    #[tokio::test]
    async fn a_silent_voice_or_a_lost_call_gives_the_question_back() {
        let mut questions = Questions::default();
        let list = || json!([{ "id": "where", "question": "Which city?" }]);
        let (first, mut answer) = ask(&mut questions, list());
        questions.voice("I have a question for you.");
        questions.late((first.turn.0, first.turn.1 + 1));
        assert!(questions.active());
        questions.late(first.turn);
        assert_eq!(message(answer.try_recv()), "No voice response to the question");

        let (next, mut answer) = ask(&mut questions, list());
        questions.voice("Which ");
        questions.voice("city, please?");
        questions.late(next.turn);
        assert!(questions.active(), "it was asked");
        questions.fail("Voice question connection closed");
        assert!(message(answer.try_recv()).contains("closed"));
    }
}
