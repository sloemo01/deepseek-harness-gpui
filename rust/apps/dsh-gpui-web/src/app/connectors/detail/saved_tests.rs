use gpui::{AppContext as _, TestAppContext};
use serde_json::{Value, json};

use super::{Controller, Server, Status, can_probe, stored};

fn listing(headers: Value) -> Value {
    json!({"available":true,"revision":"same","servers":[
        {"id":"mcp-server-docs","name":"docs","state":"on","inherited":false,
         "raw":{"serverName":"docs","transport":"streamable-http","url":"https://example.invalid/mcp",
                "headers":headers}}
    ]})
}

#[gpui::test]
fn a_saved_secret_is_read_back_as_a_reference_and_the_test_can_run_at_once(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let controller = cx.new(|_| Controller::empty("en"));
        controller.update(cx, |this, cx| {
            // A new secret changes the entry; a replaced one keeps its reference, so the
            // entry and the list's revision stay as they were.
            let before = [
                json!({}),
                json!({"X-Key":"${credential:MCP_DOCS_HEADER_X_KEY}"}),
            ];
            for headers in before {
                this.receive(Ok(listing(headers)));
                this.detail = None;
                let _ = this.detail_view(Some("mcp-server-docs"), window, cx);
                let page = this.detail.as_ref().unwrap().page();
                let d = this.detail.as_mut().unwrap();
                d.sent = Some(d.draft(false, cx));
                d.saved();
                // Without a list from after the save the form is left alone.
                let _ = this.detail_view(Some("mcp-server-docs"), window, cx);
                assert_eq!(this.detail.as_ref().unwrap().page(), page);

                this.receive(Ok(listing(
                    json!({"X-Key":"${credential:MCP_DOCS_HEADER_X_KEY}"}),
                )));
                let _ = this.detail_view(Some("mcp-server-docs"), window, cx);
                let d = this.detail.as_ref().unwrap();
                assert_ne!(d.page(), page, "the editor that held the secret is gone");
                let server: &Server = &this.servers[0];
                let draft = d.draft(false, cx);
                assert!(draft == stored(Some(server)));
                assert!(draft.headers[0].secret && draft.headers[0].value.is_empty());
                assert!(can_probe(
                    &server.state,
                    draft != stored(Some(server)),
                    false
                ));
            }
            assert!(this.status == Status::Ready);

            // Something typed after the save is not thrown away.
            let page = this.detail.as_ref().unwrap().page();
            let d = this.detail.as_mut().unwrap();
            d.sent = None;
            d.saved();
            this.receive(Ok(listing(json!({}))));
            let _ = this.detail_view(Some("mcp-server-docs"), window, cx);
            assert_eq!(this.detail.as_ref().unwrap().page(), page);
        });
    });
}
