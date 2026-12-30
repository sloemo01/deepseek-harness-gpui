//! The card below a finished answer in which the model offers a plugin or a
//! personalized page.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    rc::Rc,
    sync::Arc,
};

use dsh_client_ui_action_cards::units::u142a::{
    self as cards, ActionCard, ActionCardFields, ActionCardId, ActionCardResult, ActionCardView, BodyDescriptor,
    BodyRegistration,
};
use dsh_client_ui_creation_recommendations::units::u141a::{self as pages, CreatorCard, PreferenceStorage};
use dsh_client_ui_plugin_manager::units::{u151a::page_view::embedded_artwork, u153b::wire};
use dsh_client_ui_plugin_recommendations::units::u153c::{
    self as plugins, Availability, Catalog, Description, Gesture, Outcome, Verb,
};
use dsh_client_ui_primitives::units::u131b::artwork::{PluginArtworkKind, plugin_artwork_image};
use dsh_ui_prelude::{
    ActiveTheme, Locale,
    markdown::{MarkdownKind, MarkdownNode},
};
use gpui::{
    AnyElement, App, Context, Entity, Image, IntoElement, Render, Subscription, WeakEntity, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Hero, chat::ChatLine, connectors, plugin_bridge::PluginsTarget};
use crate::{platform, transport};

pub(super) type View = ActionCardView;

/// The info string of the code block that holds an offer.
const FENCE: &str = "action-card";

/// The `actionCards` value of a chat, or `None` for one this version cannot read.
pub(super) fn read_view<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<Rc<View>>, D::Error> {
    let value = Value::deserialize(value)?;
    Ok(serde_json::from_value(value).ok().filter(|view: &View| !view.proposals.is_empty()).map(Rc::new))
}

/// The card offered in the finished turn `turn`, which ended with an answer.
pub(super) fn offered(view: Option<&View>, turn: u64) -> Option<&str> {
    let (proposal, _) = cards::action_card_tail(view, turn, true, true)?;
    Some(proposal.card_id.as_str())
}

/// Takes the blocks that hold offers out of a message. In a `live` one a block
/// whose first line is still being written goes too.
pub(super) fn hide_blocks(nodes: &mut Vec<MarkdownNode>, live: bool) {
    nodes.retain(|node| {
        let MarkdownKind::CodeBlock { info: Some(info), text } = &node.kind else { return true };
        let info = info.trim();
        let begun = live && text.trim().is_empty() && !info.is_empty() && FENCE.starts_with(info);
        info.split_whitespace().next() != Some(FENCE) && !begun
    });
    for node in nodes {
        hide_blocks(&mut node.children, live);
    }
}

/// The cards of the open chat.
#[derive(Default)]
pub(super) struct ActionCards(Option<Shelf>);

struct Shelf {
    session: String,
    view: Rc<View>,
    locale: Locale,
    shown: BTreeMap<String, Entity<ActionCard>>,
    kinds: cards::Bodies,
    offers: Rc<Offers>,
    makers: Rc<Makers>,
    _registered: [BodyRegistration; 2],
}

impl Shelf {
    fn new(session: String, view: Rc<View>, locale: Locale, hero: WeakEntity<Hero>, cx: &mut App) -> Self {
        let offers =
            Rc::new(Offers { hero: hero.clone(), catalog: cx.new(|_| Catalog::default()), cards: RefCell::default() });
        let storage: Rc<dyn PreferenceStorage> = Rc::new(Stored);
        let notice = pages::create_creation_info_store(Some(storage));
        let makers = Rc::new(Makers { hero, make: pages::body_factory(notice), cards: RefCell::default() });
        let kinds = cards::Bodies::default();
        let register = |action: &str, locale: &str, bare, body| {
            let kind = BodyDescriptor { action: action.into(), locale: locale.into(), bare, body };
            kinds.register(kind).unwrap_or_else(|_| unreachable!("each kind is registered once"))
        };
        let registered = [
            register(plugins::ACTION, plugins::NAMESPACE, true, {
                let offers = offers.clone();
                Rc::new(move |frame, cx| offers.draw(frame, cx))
            }),
            register(pages::ACTION, pages::LOCALE, false, {
                let makers = makers.clone();
                Rc::new(move |frame, cx| makers.draw(frame, cx))
            }),
        ];
        Self { session, view, locale, shown: BTreeMap::new(), kinds, offers, makers, _registered: registered }
    }

    /// Brings the shown cards in line with the view.
    fn fill(&mut self, cx: &mut App) {
        let proposals = &self.view.proposals;
        self.shown.retain(|id, _| proposals.contains_key(id));
        self.offers.cards.borrow_mut().retain(|id, _| proposals.contains_key(id));
        self.makers.cards.borrow_mut().retain(|id, _| proposals.contains_key(id));
        for (id, proposal) in proposals {
            let card = self.shown.entry(id.clone()).or_insert_with(|| {
                let act = act_in(self.session.clone());
                cx.new(|_| ActionCard::new(self.session.clone(), self.kinds.clone(), act, self.locale))
            });
            let decision = self.view.decisions.get(id).cloned();
            card.update(cx, |card, cx| card.project(Some(proposal.clone()), decision, self.locale, cx));
        }
    }
}

/// Sends what a card's buttons do.
fn act_in(session: String) -> cards::SessionAct {
    Rc::new(move |card: &ActionCardId, verb: &str, payload: Option<ActionCardFields>| {
        let mut args = json!({ "agentId": session, "cardId": card, "verb": verb });
        if let Some(payload) = payload {
            args["payload"] = Value::Object(payload);
        }
        Box::pin(async move {
            let result = transport::unary::<ActionCardResult>("actionCards/act", args).await;
            result.map(Some).map_err(|error| log::warn!("{error}"))
        })
    })
}

impl Hero {
    /// Takes over the open chat's cards, and shows their rows.
    pub(super) fn sync_action_cards(&mut self, cx: &mut Context<Self>) {
        let view = self.turn.projections.borrow().action_cards.clone();
        let (Some(session), Some(view)) = (self.turn.session.clone(), view) else {
            if self.action_cards.0.take().is_some() {
                self.turn.sync_lines();
            }
            return;
        };
        let locale = cx.global::<dsh_ui_prelude::Catalog>().locale();
        match &mut self.action_cards.0 {
            Some(shelf) if shelf.session == session => {
                if shelf.view == view && shelf.locale == locale {
                    return;
                }
                (shelf.view, shelf.locale) = (view, locale);
            }
            shelf => *shelf = Some(Shelf::new(session, view, locale, cx.weak_entity(), cx)),
        }
        if let Some(shelf) = &mut self.action_cards.0 {
            shelf.fill(cx);
        }
        self.turn.sync_lines();
    }

    /// Reads the offered plugins again once the chat is connected again.
    pub(super) fn reread_action_cards(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = self.action_cards.0.as_ref().filter(|shelf| Some(&shelf.session) == self.turn.session.as_ref())
        else {
            return;
        };
        for (offer, _) in shelf.offers.cards.borrow().values() {
            offer.update(cx, |offer, cx| {
                let lookup = offer.card.reconnected();
                offer.look_up(lookup, cx);
            });
        }
    }

    fn action_card_changed(&mut self, card: &str, cx: &mut Context<Self>) {
        self.turn.remeasure_card(card);
        cx.notify();
    }
}

/// Whether the row after `lines` stands under a card of the turn.
pub(super) fn follows_card(lines: &[ChatLine]) -> bool {
    matches!(
        lines.last(),
        Some(ChatLine::Changes { .. } | ChatLine::Presented { .. } | ChatLine::Plans { .. } | ChatLine::ActionCard { .. })
    )
}

/// The distance of a card to the row above: `alone` after text, less between cards.
pub(super) fn top(after_card: bool, alone: f32) -> f32 {
    if after_card { 10.0 } else { alone }
}

/// Draws the row of `card`, with its distance to the row above.
pub(super) fn draw(card: &str, after_card: bool, hero: &WeakEntity<Hero>, cx: &App) -> (f32, AnyElement) {
    let shown = hero.upgrade().and_then(|hero| {
        let shelf = hero.read(cx).action_cards.0.as_ref()?;
        let plugin = shelf.view.proposals.get(card)?.action == plugins::ACTION;
        Some((top(after_card, if plugin { 12.0 } else { 16.0 }), shelf.shown.get(card)?.clone().into_any_element()))
    });
    shown.unwrap_or_else(|| (0.0, div().into_any_element()))
}

/// The cards that offer a plugin.
struct Offers {
    hero: WeakEntity<Hero>,
    catalog: Entity<Catalog>,
    cards: RefCell<HashMap<String, (Entity<Offer>, [Subscription; 2])>>,
}

impl Offers {
    fn draw(&self, frame: cards::BodyFrame<'_>, cx: &mut App) -> AnyElement {
        let decision = frame.decision.map(|decision| {
            let data = decision.data.map(Value::Object);
            plugins::Decision::from_record(decision.phase, data.as_ref())
        });
        let id = frame.proposal.card_id.as_str();
        let known = self.cards.borrow().get(id).map(|(offer, _)| offer.clone());
        let offer = known.unwrap_or_else(|| {
            let details = Value::Object(frame.proposal.details.clone());
            let title = frame.proposal.title.clone();
            let offer = cx.new(|cx| {
                let card = plugins::Card::new(title, &details, decision.clone(), connectors::is_connector);
                let mut offer = Offer {
                    card,
                    asked: json!({ "agentId": frame.session_id, "cardId": id }),
                    act: frame.act.clone(),
                    hero: self.hero.clone(),
                    catalog: self.catalog.clone(),
                    locale: frame.locale,
                    connector_pages: false,
                    picture: None,
                };
                let lookup = offer.card.begin_lookup();
                offer.look_up(lookup, cx);
                offer
            });
            // Another card's answer about the same plugin shows here too.
            let shared = offer.update(cx, |_, cx| cx.observe(&self.catalog, |_, _, cx| cx.notify()));
            let (hero, card) = (self.hero.clone(), id.to_owned());
            let grown = cx.observe(&offer, move |_, cx| {
                let _ = hero.update(cx, |hero, cx| hero.action_card_changed(&card, cx));
            });
            self.cards.borrow_mut().insert(id.to_owned(), (offer.clone(), [shared, grown]));
            offer
        });
        let named = offer.update(cx, |offer, cx| {
            offer.locale = frame.locale;
            let lookup = offer.card.set_decision(decision);
            offer.look_up(lookup, cx);
            offer.card.name().is_some()
        });
        if named { offer.into_any_element() } else { cards::card_frame(cx).child(frame.fallback).into_any_element() }
    }
}

struct Offer {
    card: plugins::Card,
    /// What a lookup asks.
    asked: Value,
    act: cards::Act,
    hero: WeakEntity<Hero>,
    catalog: Entity<Catalog>,
    locale: Locale,
    /// Whether the Plugins page has its Connectors tab.
    connector_pages: bool,
    /// The plugin's picture and the text it was made from.
    picture: Option<(String, Option<Arc<Image>>)>,
}

impl Offer {
    /// Asks about the plugin for the lookup `lookup`.
    fn look_up(&mut self, lookup: Option<u64>, cx: &mut Context<Self>) {
        let (Some(lookup), Some(name)) = (lookup, self.card.name().map(str::to_owned)) else { return };
        let asked = self.asked.clone();
        cx.spawn(async move |offer, cx| {
            let answer = transport::unary::<Value>("pluginRecommendations/describe", asked).await;
            let mut answer = answer.inspect_err(|error| log::warn!("{error}")).ok().as_ref().and_then(Description::from_wire);
            let mut connector_pages = false;
            if let Some(Description::Known(details)) = &mut answer {
                let bundles = transport::unary::<Value>("pluginManager/listBundles", json!({})).await;
                let bundles = bundles.ok().and_then(|bundles| wire::bundles(bundles).ok()).unwrap_or_default();
                connector_pages = details.availability == Availability::Installable
                    && bundles.iter().any(|bundle| {
                        bundle.enabled && bundle.rows.iter().any(|row| row.module_name == connectors::BUNDLE)
                    });
                let listed = bundles.into_iter().find(|bundle| bundle.name == name);
                details.icon = details.icon.take().or_else(|| listed?.meta?.icon);
            }
            let _ = offer.update(cx, |offer, cx| {
                let catalog = offer.catalog.clone();
                let taken = catalog.update(cx, |catalog, cx| {
                    let taken = offer.card.finish_lookup(lookup, answer, catalog);
                    if taken {
                        cx.notify();
                    }
                    taken
                });
                if taken {
                    offer.connector_pages = connector_pages;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn say(&self, key: Option<&'static str>, window: &mut Window, cx: &mut App) {
        let Some(text) = key.and_then(|key| plugins::locales::lookup(self.locale, key)) else { return };
        let _ = self.hero.update(cx, |hero, cx| hero.show_warning_toast(text.into(), window, cx));
    }

    fn run(&mut self, verb: Verb, window: &mut Window, cx: &mut Context<Self>) {
        let connected = self.hero.read_with(cx, |hero, _| hero.turn.snapshot_ready).unwrap_or_default();
        if let Err(message) = self.card.begin_action(verb, connected, self.catalog.read(cx)) {
            return self.say(message, window, cx);
        }
        let reply = (self.act)(verb.as_str(), None);
        cx.spawn_in(window, async move |offer, cx| {
            let outcome = match reply.await {
                Ok(Some(ActionCardResult::Accepted)) => Outcome::Accepted,
                Ok(Some(ActionCardResult::Settled { decision })) => {
                    let data = decision.data.map(Value::Object);
                    Outcome::Settled(plugins::Decision::from_record(decision.phase, data.as_ref()))
                }
                Ok(Some(ActionCardResult::Refused { reason })) => Outcome::Refused(reason),
                Ok(Some(ActionCardResult::Unconfirmed { .. })) => Outcome::Unconfirmed,
                Ok(None) | Err(()) => Outcome::Lost,
            };
            let _ = offer.update_in(cx, |offer, window, cx| {
                let finished = offer.card.finish_action(outcome);
                offer.say(finished.toast, window, cx);
                offer.look_up(finished.lookup, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn gesture(&mut self, gesture: Gesture, window: &mut Window, cx: &mut Context<Self>) {
        match gesture {
            Gesture::RetryLookup => {
                let lookup = self.card.retry_lookup();
                self.look_up(lookup, cx);
            }
            Gesture::Act(verb) => self.run(verb, window, cx),
            Gesture::OpenDetails(name) => {
                let open = |hero: &mut Hero, cx: &mut Context<Hero>| {
                    hero.open_plugins_at(PluginsTarget::Bundle(name), window, cx);
                };
                let _ = self.hero.update(cx, open);
            }
            Gesture::OpenConnector(name) => {
                let _ = self.hero.update(cx, |hero, cx| hero.open_connector(&name, window, cx));
            }
        }
    }

    fn artwork(&mut self, cx: &App) -> AnyElement {
        if let Some(icon) = self.card.name().and_then(connectors::icon_of) {
            return gpui::img(icon).size(px(plugins::ARTWORK)).into_any_element();
        }
        let source = self.card.icon(self.catalog.read(cx));
        if self.picture.as_ref().map(|(source, _)| source.as_str()) != source {
            self.picture = source.map(|source| (source.to_owned(), embedded_artwork(source).map(Arc::new)));
        }
        match &self.picture {
            Some((_, Some(image))) => gpui::img(image.clone()).size(px(plugins::ARTWORK)).into_any_element(),
            Some((source, None)) if !source.starts_with("data:") => {
                gpui::img(gpui::SharedString::from(source.clone())).size(px(plugins::ARTWORK)).into_any_element()
            }
            _ => plugin_artwork_image(PluginArtworkKind::Default, Some(plugins::ARTWORK)).into_any_element(),
        }
    }
}

impl Render for Offer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let artwork = self.artwork(cx);
        let offer = cx.weak_entity();
        let dispatch: plugins::Dispatch = Rc::new(move |gesture, window, cx| {
            let _ = offer.update(cx, |offer, cx| offer.gesture(gesture, window, cx));
        });
        let frame = plugins::Frame {
            locale: self.locale,
            artwork,
            connector_pages: self.connector_pages,
            code_family: cx.theme().typography.code_family.clone(),
            dispatch: &dispatch,
        };
        div().children(plugins::render(&self.card, self.catalog.read(cx), frame, cx))
    }
}

/// The cards that offer to make a personalized page.
struct Makers {
    hero: WeakEntity<Hero>,
    make: pages::BodyFactory,
    cards: RefCell<HashMap<String, Maker>>,
}

struct Maker {
    card: Entity<CreatorCard>,
    /// The decision and language the card was last given.
    given: (Option<cards::ActionCardDecision>, Locale),
    _subscriptions: [Subscription; 2],
}

impl Makers {
    fn draw(&self, frame: cards::BodyFrame<'_>, cx: &mut App) -> AnyElement {
        let id = frame.proposal.card_id.as_str();
        let details = Value::Object(frame.proposal.details.clone());
        let given = (frame.decision, frame.locale);
        let mut cards = self.cards.borrow_mut();
        if let Some(maker) = cards.get_mut(id) {
            if maker.given != given
                && let Some(details) = pages::parse_details(&details)
            {
                let data = given.0.as_ref().and_then(|decision| decision.data.clone()).map(Value::Object);
                let phase = given.0.as_ref().map(|decision| pages::Decision::parse(&decision.phase, data.as_ref()));
                let none = pages::Projection { decision_present: false, phase: None, proposed_slot: details.slot, data: None };
                let projection = phase.as_ref().map_or(none, |decision| decision.projection(details.slot));
                maker.card.update(cx, |card, cx| card.project(projection, frame.locale, cx));
                maker.given = given;
            }
            return maker.card.clone().into_any_element();
        }
        let request = pages::CardRequest {
            title: frame.proposal.title.clone(),
            brief: frame.proposal.brief.clone(),
            details,
            decision: given.0.as_ref().map(|decision| pages::DecisionRequest {
                phase: decision.phase.clone(),
                data: decision.data.clone().map(Value::Object),
            }),
            locale: frame.locale,
        };
        let Some(card) = (self.make)(request, cx) else { return frame.fallback };
        let act = frame.act.clone();
        let commands = cx.subscribe(&card, move |card, command: &pages::Command, cx| {
            let placement = command.placement.as_ref().map(|placement| placement.fields());
            let reply = act(command.verb.wire(), placement.and_then(|fields| fields.as_object().cloned()));
            let command = command.clone();
            cx.spawn(async move |cx| {
                let reply = match reply.await {
                    Ok(Some(ActionCardResult::Accepted)) => pages::Reply::Accepted,
                    Ok(Some(ActionCardResult::Settled { .. })) => pages::Reply::Settled,
                    Ok(Some(ActionCardResult::Refused { reason })) => pages::Reply::Refused(reason),
                    Ok(Some(ActionCardResult::Unconfirmed { reason })) => pages::Reply::Unconfirmed(reason),
                    Ok(None) | Err(()) => pages::Reply::TransportLost,
                };
                let _ = card.update(cx, |card, cx| card.settle(command, reply, cx));
            })
            .detach();
        });
        let (hero, name) = (self.hero.clone(), id.to_owned());
        let grown = cx.observe(&card, move |_, cx| {
            let _ = hero.update(cx, |hero, cx| hero.action_card_changed(&name, cx));
        });
        cards.insert(id.to_owned(), Maker { card: card.clone(), given, _subscriptions: [commands, grown] });
        card.into_any_element()
    }
}

/// Keeps whether the note about a page's costs was closed.
struct Stored;

impl PreferenceStorage for Stored {
    fn read(&self, key: &str) -> anyhow::Result<Option<String>> {
        Ok(platform::local_storage().and_then(|storage| storage.get_item(key).ok().flatten()))
    }

    fn write(&self, key: &str, contents: &str) -> anyhow::Result<()> {
        if let Some(storage) = platform::local_storage() {
            storage.set_item(key, contents).map_err(|_| anyhow::anyhow!("the choice was not saved"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_of_a_turn_stand_closer_to_each_other_than_to_the_reply() {
        let card = |after_card| ChatLine::Plans { plans: Vec::new(), after_card };
        let reply = ChatLine::Inherited { key: "reply".into() };
        assert!(!follows_card(&[card(false), reply]));
        assert!(follows_card(&[card(false)]));
        assert_eq!((top(false, 16.0), top(true, 16.0), top(true, 12.0)), (16.0, 10.0, 10.0));
    }
    use dsh_ui_prelude::markdown;

    fn shown(source: &str, live: bool) -> Vec<String> {
        let mut nodes = markdown::parse_with_html_text(source);
        hide_blocks(&mut nodes, live);
        fn texts(nodes: &[MarkdownNode], out: &mut Vec<String>) {
            for node in nodes {
                match &node.kind {
                    MarkdownKind::Text(text) | MarkdownKind::CodeBlock { text, .. } => out.push(text.trim().to_owned()),
                    _ => texts(&node.children, out),
                }
            }
        }
        let mut out = Vec::new();
        texts(&nodes, &mut out);
        out
    }

    #[test]
    fn the_block_of_an_offer_is_not_shown() {
        let offer = "Here.\n\n```action-card\n{\"action\":\"x\"}\n```\n\nDone.";
        assert_eq!(shown(offer, false), ["Here.", "Done."]);
        assert_eq!(shown("- one\n\n  ```action-card id\n  {}\n  ```", false), ["one"]);
        assert_eq!(shown("```json\n{}\n```", false), ["{}"]);
    }

    #[test]
    fn the_block_of_an_offer_does_not_flash_up_while_it_is_written() {
        for part in ["Here.\n\n```act", "Here.\n\n```action-card", "Here.\n\n```action-card\n{\"act"] {
            assert_eq!(shown(part, true), ["Here."], "{part}");
        }
        assert_eq!(shown("```py\nprint(1)", true), ["print(1)"]);
    }

    #[test]
    fn a_view_this_version_cannot_read_counts_as_none() {
        #[derive(Deserialize)]
        struct Values {
            #[serde(default, deserialize_with = "read_view")]
            cards: Option<Rc<View>>,
        }
        let read = |value: Value| serde_json::from_value::<Values>(value).unwrap().cards;
        assert!(read(json!({})).is_none() && read(json!({ "cards": { "proposals": 1 } })).is_none());
        let proposal = json!({ "cardId": "c", "turn": 2, "action": "x", "title": "T", "brief": "B", "details": {} });
        let view = read(json!({ "cards": { "proposals": { "c": proposal }, "decisions": {} } }));
        assert_eq!(offered(view.as_deref(), 2), Some("c"));
        assert_eq!(offered(view.as_deref(), 1), None);
    }
}
