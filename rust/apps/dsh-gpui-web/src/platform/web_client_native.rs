use std::{cell::RefCell, rc::Rc};

use dsh_client_ui_sidebar_browser::units::u169b::webkit;
use gpui::{
    App, AppContext as _, Context, IntoElement, ParentElement, Render, Styled, Window, WindowOptions,
    div,
};

#[derive(Default)]
struct WebClient {
    page: Option<Rc<RefCell<webkit::WebKit>>>,
    error: Option<String>,
}

impl Render for WebClient {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.error.clone()).children(
            self.page.clone().map(|page| {
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| page.borrow_mut().present(bounds, window),
                )
                .size_full()
            }),
        )
    }
}

pub(crate) fn open(
    cx: &mut App,
    options: WindowOptions,
    failure: futures::channel::oneshot::Receiver<String>,
) {
    let window = cx
        .open_window(options, |_, cx| cx.new(|_| WebClient::default()))
        .expect("opening the Web client window failed");
    cx.spawn(async move |cx| {
        let result = crate::transport::http("HEAD", "/").await;
        if !matches!(result, Ok((200, _))) {
            let error = match result {
                Ok((status, _)) => format!("Web client unavailable (HTTP {status})"),
                Err(error) => failure.await.unwrap_or(error),
            };
            let _ = window.update(cx, |client, _, cx| {
                client.error = Some(error);
                cx.notify();
            });
            return;
        }
        let (Some(host), Some(cookie)) =
            (crate::transport::host_origin(), crate::transport::host_cookie())
        else {
            return;
        };
        let (events, receiver) = async_channel::unbounded();
        if window
            .update(cx, |client, _, cx| {
                let mut page = webkit::WebKit::host_locked(
                    url::Url::parse(host).expect("Host origin"),
                    "web-client",
                    events,
                    cx,
                    cookie,
                );
                page.load(&format!("{host}/"));
                client.page = Some(Rc::new(RefCell::new(page)));
                cx.notify();
            })
            .is_err()
        {
            return;
        }
        while let Ok(event) = receiver.recv().await {
            let error = match event {
                webkit::Event::PolicyInstalled(true) => {
                    if window
                        .update(cx, |client, _, _| {
                            if let Some(page) = &client.page {
                                page.borrow_mut().install_policy(true);
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                    continue;
                }
                webkit::Event::Crashed => "The Web client stopped",
                webkit::Event::PolicyInstalled(false) => "Could not authenticate the Web client",
                webkit::Event::Changed { error: Some(_), .. } => "Could not load the Web client",
                _ => continue,
            };
            let _ = window.update(cx, |client, _, cx| {
                client.page = None;
                client.error = Some(error.to_owned());
                cx.notify();
            });
            return;
        }
    })
    .detach();
}
