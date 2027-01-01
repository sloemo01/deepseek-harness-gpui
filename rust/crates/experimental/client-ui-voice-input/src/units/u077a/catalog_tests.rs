//! Pure wire and presentation tests; no recording, Host, or device access.
use super::types::*;
use super::view::{voice_preferences_presentation, voice_preparation_page_presentation};
use super::{
    PreparationTone, VoiceGuidance, VoiceLocale, dictionary, guidance_dialog_presentation,
    setup_prompt_should_dismiss, speech_usable, translate, voice_guidance,
};
use dsh_prelude::serde_json::{from_value, json, to_value};

fn snapshot() -> SpeechReadiness {
    let catalog = from_value(json!({
        "providers": [
            {"id":"local", "name":"Local", "location":"host-local",
             "languages":["da", "zh", "auto", "ja"], "preparation":{"phase":"unprepared"}},
            {"id":"cloud", "name":"Remote", "location":"cloud",
             "languages":["auto"], "preparation":{"phase":"unavailable", "reason":"sign-in-required"}},
            {"id":"second", "name":"Other", "location":"host-local",
             "languages":["ko", "da", "en", "it"], "preparation":{"phase":"ready"}}
        ],
        "selection":{"mode":"auto", "providerId":"local", "language":"en"},
        "maxAudioBytes":1024, "maxDurationSeconds":1.5
    })).unwrap();
    SpeechReadiness {
        catalog: Some(catalog),
        connected: true,
        error: None,
    }
}

#[test]
fn old_selection_is_explicit_and_new_preferences_do_not_replace_resolved_ids() {
    let old: SpeechSelection = from_value(json!({"providerId":"local", "language":"zh"})).unwrap();
    assert_eq!(old.mode, SpeechSelectionMode::Explicit);
    assert_eq!(to_value(old).unwrap()["mode"], "explicit");
    let catalog = snapshot().catalog.unwrap();
    let value = to_value(&catalog).unwrap();
    assert_eq!(
        value["selection"],
        json!({"mode":"auto", "providerId":"local", "language":"en"})
    );
    assert_eq!(
        value["providers"][1]["preparation"],
        json!({"phase":"unavailable", "reason":"sign-in-required"})
    );
    assert_eq!(catalog.selected_provider(), catalog.local_provider());
    let patch = SpeechSelectionPatch {
        provider_id: Some("auto".into()),
        language: None,
    };
    assert_eq!(to_value(patch).unwrap(), json!({"providerId":"auto"}));
    assert!(
        from_value::<SpeechSelection>(
            json!({"mode":"unknown", "providerId":"local", "language":"auto"})
        )
        .is_err()
    );
}

#[test]
fn selection_guidance_and_activation_follow_host_readiness() {
    let mut state = snapshot();
    assert_eq!(voice_guidance(&state), Some(VoiceGuidance::InstallOrSignIn));
    state.catalog.as_mut().unwrap().selection.mode = SpeechSelectionMode::Explicit;
    assert_eq!(voice_guidance(&state), Some(VoiceGuidance::Install));
    state.catalog.as_mut().unwrap().selection.provider_id = "cloud".into();
    assert_eq!(voice_guidance(&state), Some(VoiceGuidance::SignIn));
    assert!(!setup_prompt_should_dismiss(&state));
    let dialog = guidance_dialog_presentation(true, VoiceGuidance::SignIn, true, VoiceLocale::En);
    assert!(dialog.details_label.is_none());
    state.connected = false;
    assert_eq!(voice_guidance(&state), Some(VoiceGuidance::Unavailable));
    assert!(!speech_usable(&state));
    state.connected = true;
    state.catalog.as_mut().unwrap().selection.provider_id = "removed".into();
    assert_eq!(voice_guidance(&state), Some(VoiceGuidance::Unavailable));
    assert!(!setup_prompt_should_dismiss(&state));
    state.catalog.as_mut().unwrap().selection.provider_id = "second".into();
    assert!(speech_usable(&state));
    assert!(setup_prompt_should_dismiss(&state));
}

#[test]
fn a_chosen_provider_offers_its_own_languages_and_the_one_that_is_set() {
    let mut state = snapshot();
    let offered = |state: &SpeechReadiness| {
        let preferences = voice_preferences_presentation(state, false, VoiceLocale::En).unwrap();
        preferences.language_options
    };
    let catalog = state.catalog.as_mut().unwrap();
    catalog.selection.mode = SpeechSelectionMode::Explicit;
    let codes = |options: Vec<(String, String)>| options.into_iter().map(|(code, _)| code).collect::<Vec<_>>();
    assert_eq!(codes(offered(&state)), ["auto", "zh", "en", "ja", "da"]);
    state.catalog.as_mut().unwrap().selection.provider_id = "second".into();
    let options = offered(&state);
    assert!(options.contains(&("it".into(), "Italiano".into())));
    assert_eq!(codes(options), ["en", "ko", "da", "it"]);
}

#[test]
fn automatic_menu_order_differs_from_card_order_and_retains_language_hint() {
    let state = snapshot();
    let page = voice_preparation_page_presentation(
        &state,
        false,
        None,
        None,
        &Default::default(),
        0,
        VoiceLocale::En,
    );
    let prefs = page.preferences.unwrap();
    assert_eq!(prefs.selected_provider, "auto");
    assert_eq!(
        prefs
            .provider_options
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>(),
        ["auto", "local", "cloud", "second"]
    );
    assert_eq!(
        prefs
            .language_options
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>(),
        ["auto", "zh", "en", "ja", "ko", "da", "it"]
    );
    assert_eq!(prefs.selected_language, "en");
    assert!(prefs.language_fallback.unwrap().contains("English"));
    assert!(
        prefs.cloud_billing.is_some()
            && prefs.cloud_guide_url.is_some()
            && prefs.auto_help.is_some()
    );
    assert_eq!(
        page.cards
            .iter()
            .map(|c| c.provider_id.as_str())
            .collect::<Vec<_>>(),
        ["cloud", "local", "second"]
    );
    let cloud = &page.cards[0];
    assert_eq!(cloud.provider_name, "Remote cloud recognition");
    assert_eq!(cloud.disclosure.tone, PreparationTone::Idle);
    assert_eq!(
        cloud.disclosure.title,
        translate(VoiceLocale::En, "unavailable.sign-in-required", &[])
    );
    assert!(cloud.prepare.is_none() && cloud.cancel.is_none());
}

#[test]
fn local_only_and_explicit_local_do_not_claim_cloud_billing() {
    let mut state = snapshot();
    state.catalog.as_mut().unwrap().selection.mode = SpeechSelectionMode::Explicit;
    let prefs = voice_preferences_presentation(&state, true, VoiceLocale::En).unwrap();
    assert_eq!(prefs.selected_provider, "local");
    assert!(prefs.disabled && prefs.cloud_billing.is_none() && prefs.auto_help.is_none());
    let catalog = state.catalog.as_mut().unwrap();
    assert_eq!(catalog.preparation_providers().len(), 1);
    catalog.selection.mode = SpeechSelectionMode::Auto;
    catalog.providers.truncate(1);
    let prefs = voice_preferences_presentation(&state, false, VoiceLocale::En).unwrap();
    assert!(
        prefs.auto_help.is_none() && prefs.cloud_guide.is_none() && prefs.cloud_billing.is_none()
    );
    assert_eq!(voice_guidance(&state), Some(VoiceGuidance::Install));
}

#[test]
fn voice_copy_has_all_templates_in_each_language_without_fallback() {
    fn fields(text: &str) -> Vec<&str> {
        let mut names: Vec<_> = text
            .split('{')
            .skip(1)
            .map(|s| s.split_once('}').unwrap().0)
            .collect();
        names.sort_unstable();
        names
    }
    for locale in VoiceLocale::ALL {
        let table = dictionary(locale);
        assert_eq!(table.len(), 142);
        for &(id, english) in dictionary(VoiceLocale::En) {
            let (_, text) = table.iter().find(|(name, _)| *name == id).unwrap();
            assert!(!text.trim().is_empty());
            assert_eq!(fields(text), fields(english), "{locale:?}: {id}");
        }
    }
}
