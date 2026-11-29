     1	//! Native blank-session Hero chrome: fish headline, workspace chip, and shell geometry.
     2	
     3	use std::rc::Rc;
     4	
     5	use dsh_ui_prelude::gpui::{
     6	    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
     7	    Styled, Window, div, px,
     8	};
     9	use dsh_ui_prelude::{ActiveTheme, FishLogo, FluentBuilder, FocusRing, icon};
    10	
    11	use crate::units::u117a::l10n::t as translate;
    12	
    13	use super::styles::hero as metrics;
    14	
    15	#[derive(Clone, Debug, PartialEq)]
    16	pub enum HeroGesture {
    17	    ToggleWorkspaceMenu,
    18	}
    19	
    20	pub type HeroDispatch = Rc<dyn Fn(HeroGesture, &mut Window, &mut App)>;
    21	
    22	/// Render the workspace chip (folder + label + chevron). Without a label it is
    23	/// the placeholder "Choose workspace" call to action.
    24	pub fn render_workspace_chip(
    25	    label: Option<&str>,
    26	    menu_open: bool,
    27	    language: &str,
    28	    dispatch: &HeroDispatch,
    29	    cx: &App,
    30	) -> AnyElement {
    31	    let palette = &cx.theme().palette;
    32	    let click = dispatch.clone();
    33	    let text = label
    34	        .map(str::to_owned)
    35	        .unwrap_or_else(|| translate(language, "hero.chooseWorkspace", &[]));
    36	    div()
    37	        .id("hero-workspace-chip")
    38	        .h(px(metrics::CHIP_HEIGHT))
    39	        .flex()
    40	        .items_center()
    41	        .gap(px(metrics::CHIP_GAP))
    42	        .max_w(px(360.0))
    43	        .px(px(metrics::CHIP_PADDING_X))
    44	        .rounded(px(8.0))
    45	        .cursor_pointer()
    46	        .focusable()
    47	        .tab_index(0)
    48	        .focus_ring(cx)
    49	        .text_size(px(13.0))
    50	        .line_height(px(20.0))
    51	        .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
    52	        .text_color(palette.alias_label_primary)
    53	        .when(menu_open, |style| {
    54	            style.bg(palette.alias_interactive_bg_hover)
    55	        })
    56	        .on_click(move |_, window, cx| click(HeroGesture::ToggleWorkspaceMenu, window, cx))
    57	        .child(
    58	            icon(if label.is_some() {
    59	                "folder-open"
    60	            } else {
    61	                "folder-close"
    62	            })
    63	            .size(16.0)
    64	            .color(palette.alias_label_primary),
    65	        )
    66	        .child(
    67	            div()
    68	                .max_w(px(360.0))
    69	                .overflow_hidden()
    70	                .whitespace_nowrap()
    71	                .text_ellipsis()
    72	                .child(text),
    73	        )
    74	        .child(
    75	            icon("chevron-down-outline")
    76	                .size(12.0)
    77	                .color(palette.alias_label_caption),
    78	        )
    79	        .into_any_element()
    80	}
    81	
    82	/// Render the centered hero chrome. Brand-mark replacement content can be
    83	/// supplied by integration; `None` uses the native fish mark.
    84	pub fn render_hero_shell(
    85	    language: &str,
    86	    headline: Option<&str>,
    87	    card_max_width: f32,
    88	    brand_mark: Option<AnyElement>,
    89	    overlay: Option<AnyElement>,
    90	    cx: &App,
    91	) -> AnyElement {
    92	    let palette = &cx.theme().palette;
    93	    let title = headline
    94	        .map(str::to_owned)
    95	        .unwrap_or_else(|| translate(language, "hero.headline", &[]));
    96	    let mut title_group = div().flex().items_start().gap(px(6.0)).child(
    97	        div()
    98	            .text_size(px(metrics::TITLE_FONT_SIZE))
    99	            .line_height(px(metrics::TITLE_LINE_HEIGHT))
   100	            .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
   101	            .text_color(palette.alias_label_primary)
   102	            .child(title),
   103	    );
   104	    if headline.is_none() {
   105	        title_group = title_group.child(
   106	            div()
   107	                .mt(px(2.0))
   108	                .pt(px(1.0))
   109	                .pb(px(0.0))
   110	                .px(px(metrics::BADGE_PADDING_X))
   111	                .border(px(0.5))
   112	                .border_color(palette.alias_interactive_bg_hover)
   113	                .rounded(px(metrics::BADGE_RADIUS))
   114	                .bg(palette.alias_state_business_tertiary)
   115	                .text_size(px(metrics::BADGE_FONT_SIZE))
   116	                .line_height(px(metrics::BADGE_LINE_HEIGHT))
   117	                .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
   118	                .font_family(dsh_ui_prelude::theme::CODE_FAMILY_STACK[0])
   119	                .whitespace_nowrap()
   120	                .text_color(palette.alias_label_primary_bluish)
   121	                .child(translate(language, "hero.preview", &[])),
   122	        );
   123	    }
   124	    let fish = brand_mark.unwrap_or_else(|| {
   125	        FishLogo::new(metrics::FISH_WIDTH)
   126	            .color(palette.alias_label_primary)
   127	            .into_any_element()
   128	    });
   129	    let mut root = div()
   130	        .flex()
   131	        .items_center()
   132	        .justify_center()
   133	        .h_full()
   134	        .min_w(px(0.0))
   135	        .px(px(metrics::PAGE_PADDING_X))
   136	        .child(
   137	            div()
   138	                .flex()
   139	                .flex_col()
   140	                .gap(px(metrics::STACK_GAP))
   141	                .w_full()
   142	                .max_w(px(card_max_width))
   143	                .child(
   144	                    div()
   145	                        .flex()
   146	                        .flex_wrap()
   147	                        .items_center()
   148	                        .justify_center()
   149	                        .gap(px(metrics::HEADLINE_GAP))
   150	                        .child(fish)
   151	                        .child(title_group),
   152	                ),
   153	        );
   154	    if let Some(overlay) = overlay {
   155	        root = root.child(overlay);
   156	    }
   157	    root.into_any_element()
   158	}
   159	
   160	/// Hero/workspace row composition order. Slot content is supplied already
   161	/// rendered so this unit stays inside its ownership boundary.
   162	pub fn render_hero_workspace_row(
   163	    chip: AnyElement,
   164	    workspace_menu: Option<AnyElement>,
   165	    agent_preset: Option<AnyElement>,
   166	    options: Option<AnyElement>,
   167	) -> AnyElement {
   168	    let mut row = div()
   169	        .flex()
   170	        .items_center()
   171	        .gap(px(metrics::WORKSPACE_ROW_GAP))
   172	        .min_w(px(0.0))
   173	        .mt(px(metrics::WORKSPACE_ROW_MARGIN_TOP))
   174	        .pl(px(metrics::WORKSPACE_ROW_PADDING_LEFT))
   175	        .pr(px(metrics::WORKSPACE_ROW_PADDING_RIGHT))
   176	        .child(chip);
   177	    if let Some(menu) = workspace_menu {
   178	        row = row.child(menu);
   179	    }
   180	    if let Some(preset) = agent_preset {
   181	        row = row.child(preset);
   182	    }
   183	    if let Some(options) = options {
   184	        row = row.child(
   185	            div()
   186	                .ml_auto()
   187	                .flex()
   188	                .items_center()
   189	                .gap(px(2.0))
   190	                .child(options),
   191	        );
   192	    }
   193	    row.into_any_element()
   194	}
   195	
   196	/// Resident composer seat wrapper. The child chain is supplied by integration;
   197	/// this shell owns the sticky-floor stacking geometry and region identity.
   198	pub fn render_composer_seat(content: AnyElement) -> AnyElement {
   199	    div()
   200	        .w_full()
   201	        .mt_auto()
   202	        .flex_none()
   203	        .child(content)
   204	        .into_any_element()
   205	}
   206	
   207	/// Conversation scroll body structure: selected views above the resident composer seat.
   208	pub fn render_conversation_scroll_body(
   209	    views: Option<AnyElement>,
   210	    composer_seat: AnyElement,
   211	) -> AnyElement {
   212	    let mut body = div().flex().flex_col().w_full().h_full();
   213	    if let Some(views) = views {
   214	        body = body.child(views);
   215	    }
   216	    body.child(composer_seat).into_any_element()
   217	}
