//! The one button that switches a plugin on or off, or installs it, on every page of the plugins area.

use std::rc::Rc;
use std::sync::Arc;

use dsh_ui_prelude::gpui::{
    self, AnyElement, App, Image, ImageFormat, InteractiveElement as _, IntoElement, StatefulInteractiveElement as _,
    Styled as _, Window, img, px,
};
use dsh_ui_prelude::{ActiveTheme as _, FocusRing as _};

use super::atoms::{ButtonSize, ButtonVariant, button};

/// What the button does, which picks its picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PluginAction {
    Enable,
    Disable,
    Install,
}

const ENABLE: &str = r#"<svg width="26" height="26" xmlns="http://www.w3.org/2000/svg" viewBox="1.5 1.5 21 21" fill="none" stroke="currentColor" stroke-width="0.8" stroke-linejoin="round"><path fill="currentColor" d="M7.5293 6.6753C7.4768 6.1289 7.93 5.5686 8.2591 5.1793C9.4352 3.7881 11.4391 3.4072 13.1357 3.8975C14.8636 4.3969 15.6263 6.1291 16.3908 7.5952C16.7531 8.2899 17.1769 9.046 17.192 9.8503C17.2016 10.3559 17.0174 10.8474 16.8836 11.3278C16.7224 11.9066 16.5861 12.492 16.4251 13.0709C16.2667 13.6401 16.123 14.2132 15.9905 14.789C15.9285 15.0588 15.9047 15.4386 15.6935 15.6439C15.513 15.8194 15.0838 15.8597 14.9405 15.612C14.8754 15.4993 14.8944 15.3457 14.9104 15.2233C14.9609 14.836 15.1134 14.4683 15.2129 14.0925C15.3641 13.5216 15.468 12.9393 15.6165 12.3677C15.8183 11.5913 16.1325 10.8153 16.1226 10.0009C16.1145 9.3273 15.8148 8.735 15.5423 8.1362C15.1976 7.3788 14.8793 6.5984 14.3688 5.9332C13.346 4.6009 11.4366 4.2748 9.9722 5.0491C9.5702 5.2617 9.2086 5.5486 8.9369 5.915C8.7018 6.2322 8.5339 6.6242 8.2368 6.8912C7.9879 7.1149 7.5664 7.0613 7.5293 6.6753Z"></path><path fill="currentColor" d="M2.5 16.0045C2.4975 15.4986 2.6118 14.9976 2.796 14.5281C2.9561 14.1201 3.1332 13.7071 3.3889 13.3487C3.9708 12.5335 4.7991 11.8852 5.6966 11.4508C6.7026 10.9639 7.7951 10.6875 8.8342 10.2833C9.7088 9.9431 10.583 9.5924 11.4633 9.2689C11.8194 9.138 12.3539 9.087 12.3671 9.6097C12.3746 9.9082 12.0883 10.0737 11.8499 10.1857C11.2716 10.4574 10.6251 10.5751 10.0281 10.8025C7.9055 11.6114 5.1916 12.1834 3.9687 14.3068C3.0821 15.846 3.6354 17.914 5.1517 18.8293C5.5891 19.0933 6.0771 19.2449 6.5878 19.2658C7.0444 19.2845 7.5142 19.1994 7.9669 19.2808C8.2967 19.34 8.573 19.6646 8.3172 19.9862C8.1705 20.1707 7.9162 20.2465 7.6939 20.2851C7.214 20.3682 6.6927 20.3249 6.2137 20.2523C4.143 19.9385 2.5102 18.1106 2.5 16.0045Z"></path><path fill="currentColor" d="M7.7521 15.2566C7.7348 14.9058 8.0608 14.7424 8.3758 14.8098C8.6525 14.869 8.9063 15.0919 9.1296 15.2537C9.2262 15.3236 9.3219 15.3947 9.4178 15.4655C9.5373 15.5537 9.6571 15.6416 9.779 15.7264C10.7317 16.3896 11.6998 17.0316 12.6629 17.6796C13.3414 18.1363 13.9912 18.6894 14.7556 18.9983C15.3469 19.2371 15.9933 19.3101 16.6266 19.3141C18.2883 19.3247 20.1093 18.4754 20.4423 16.6913C20.4971 16.3975 20.5055 16.096 20.4738 15.799C20.4187 15.2827 20.1432 14.8767 19.8932 14.438C19.7731 14.2272 19.6168 13.9335 19.7602 13.6945C20.0411 13.2263 20.6304 13.6868 20.8304 13.9591C21.3432 14.6572 21.5604 15.6291 21.48 16.4825C21.4402 16.9044 21.3379 17.3211 21.1768 17.713C20.2112 20.0617 17.1905 20.7486 14.9423 20.0677C13.4591 19.6184 12.2632 18.5629 10.9966 17.7177C10.1888 17.1787 9.3946 16.6198 8.5861 16.0819C8.304 15.8942 7.7718 15.6544 7.7521 15.2566Z"></path></svg>"#;
const DISABLE: &str = r#"<svg width="26" height="26" xmlns="http://www.w3.org/2000/svg" viewBox="0.5 0.5 15 15" fill="none" stroke="currentColor" stroke-width="1.2"><circle cx="8" cy="8" r="6"></circle><path d="M5.667 8H10.333"></path></svg>"#;
const INSTALL: &str = r#"<svg width="32" height="32" xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 26 26" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22V12"></path><path d="M16 17h6"></path><path d="M19 14v6"></path><path d="M21 10.535V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.729l7 4a2 2 0 0 0 2 .001l1.675-.955"></path><path d="M3.29 7 12 12l8.71-5"></path><path d="m7.5 4.27 8.997 5.148"></path></svg>"#;

/// `busy` takes the picture's place while the change runs, and the button cannot be pressed then.
/// `primary` fills the button; "Disable" is always outlined.
#[allow(clippy::too_many_arguments)]
pub fn plugin_action_button(
    id: impl Into<gpui::ElementId>,
    action: PluginAction,
    label: impl IntoElement,
    primary: bool,
    busy: Option<AnyElement>,
    disabled: bool,
    on_press: Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let filled = primary && action != PluginAction::Disable;
    let color = if filled {
        p.alias_label_primary_foreground
    } else {
        p.alias_label_primary
    };
    let disabled = disabled || busy.is_some();
    let picture = busy.unwrap_or_else(|| {
        let (svg, size) = match action {
            PluginAction::Enable => (ENABLE, 13.0),
            PluginAction::Disable => (DISABLE, 13.0),
            PluginAction::Install => (INSTALL, 16.0),
        };
        let hex = format!(
            "#{:02x}{:02x}{:02x}",
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8
        );
        let bytes = svg.replace("currentColor", &hex).into_bytes();
        img(Arc::new(Image::from_bytes(ImageFormat::Svg, bytes)))
            .size(px(size))
            .into_any_element()
    });
    let variant = if filled {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Outline
    };
    let press = (!disabled).then(|| on_press.clone());
    let element = button(id, label, variant, ButtonSize::Md, Some(picture), disabled, press, cx)
        .px(px(12.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .whitespace_nowrap()
        .focusable()
        .tab_index(0)
        .focus_ring(cx);
    if disabled {
        return element;
    }
    element.on_key_down(move |event, window, cx| {
        if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
            cx.stop_propagation();
            on_press(window, cx);
        }
    })
}
