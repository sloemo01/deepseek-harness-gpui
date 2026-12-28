//! A best-effort context read for local files as their rows enter the list.
use super::model::Drawn;
use super::*;

impl ChangesView {
    pub(super) fn read_ahead(
        &mut self,
        file: &Rc<ForgeDiffFile>,
        body: &Body,
        cx: &mut Context<Self>,
    ) {
        if self.scope().is_none()
            || body.language.is_none()
            || self.context_reads.contains(&file.path)
            || self
                .contexts
                .get(&file.path)
                .is_some_and(|c| c.text.is_some())
            || !body.rows.iter().any(|r| matches!(r, Drawn::Gap { .. }))
        {
            return;
        }
        let Some((method, args)) = self.text_request(&file.path) else {
            return;
        };
        self.context_reads.insert(file.path.clone());
        let file = file.clone();
        // Never reset the virtual list inside its item callback. An explicit
        // expansion can race this read and owns its loading state and notices.
        cx.spawn(async move |this, cx| {
            if let Ok(text) = unary::<String>(method, args).await {
                let _ = this.update(cx, |view, cx| view.accept_context(&file, &text, cx));
            }
        })
        .detach();
    }

    fn accept_context(&mut self, file: &Rc<ForgeDiffFile>, text: &str, cx: &mut Context<Self>) {
        if self
            .current()
            .is_none_or(|data| !data.files.iter().any(|now| Rc::ptr_eq(now, file)))
            || self
                .contexts
                .get(&file.path)
                .is_some_and(|c| c.text.is_some())
        {
            return;
        }
        let lines = text_lines(text);
        if !matches_hunks(&lines, &file.hunks) {
            return;
        }
        self.contexts.entry(file.path.clone()).or_default().text =
            Some(Text::Lines(Rc::new(lines)));
        self.bodies.remove(&file.path);
        self.arrange();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    const SOURCE: &str = "/*\ncomment\nconst a = 1\nconst b = 3\nconst c = 4\ndone()\n*/\n";

    #[gpui::test]
    fn local_context_is_drawn_once_and_checked_before_use(cx: &mut TestAppContext) {
        let (view, cx) = super::super::local::tests::local_window(cx);
        cx.run_until_parked();
        view.update(cx, |v, cx| {
            let f = v.shown[0].clone();
            assert!(v.context_reads.contains(&f.path));
            let body = v.body(&f);
            v.read_ahead(&f, &body, cx);
            assert_eq!(v.context_reads.len(), 1);
            v.accept_context(&f, "stale", cx);
            assert!(!v.contexts.contains_key(&f.path));
            let other = Rc::new((*f).clone());
            v.accept_context(&other, SOURCE, cx);
            assert!(!v.contexts.contains_key(&f.path));
            v.accept_context(&f, SOURCE, cx);
            assert!(v.body(&f).runs[1].text.starts_with("/*\n"));
            assert!(v.contexts[&f.path].open.is_empty());
        });
    }
    #[gpui::test]
    fn code_host_and_explicit_expansion_do_not_get_background_context(cx: &mut TestAppContext) {
        let (view, cx) = super::super::tests::shown(cx, None);
        view.update(cx, |v, cx| {
            let f = v.shown[0].clone();
            let body = v.body(&f);
            v.read_ahead(&f, &body, cx);
            assert!(v.context_reads.is_empty());
            v.contexts.entry(f.path.clone()).or_default().text = Some(Text::Loading);
            v.accept_context(&f, SOURCE, cx);
            assert!(v.contexts[&f.path].loading());
        });
    }
}
