     1	//! Executable stylesheet contracts for the Conversation skeleton, context meter,
     2	//! queue dock, and todo panel.
     3	//!
     4	//! The web oracle expresses these values in CSS custom properties and rules. In
     5	//! the native rewrite they are typed constants/functions so GPUI renderers and
     6	//! integration tests share one source of truth.
     7	
     8	/// Shared anchored-popover viewport constraints used by the oracle's CSS
     9	/// anchor-positioned dialogs. The values are CSS pixels; `frame_overlay_top`
    10	/// is the same frame-overlay custom property fallback the oracle supplies.
    11	pub mod popover {
    12	    pub const VIEWPORT_MARGIN: f32 = 12.0;
    13	    pub const DEFAULT_FRAME_OVERLAY_TOP: f32 = 12.0;
    14	
    15	    /// Measured host viewport supplied by a render adapter.
    16	    #[derive(Clone, Copy, Debug, PartialEq)]
    17	    pub struct PopoverViewport {
    18	        pub width: f32,
    19	        pub height: f32,
    20	        pub frame_overlay_top: f32,
    21	    }
    22	
    23	    impl PopoverViewport {
    24	        pub fn new(width: f32, height: f32) -> Self {
    25	            Self {
    26	                width,
    27	                height,
    28	                frame_overlay_top: DEFAULT_FRAME_OVERLAY_TOP,
    29	            }
    30	        }
    31	    }
    32	
    33	    /// `calc(100vw - 24px)`, floored at zero for a host smaller than the margins.
    34	    pub fn available_width(viewport_width: f32) -> f32 {
    35	        (viewport_width - 2.0 * VIEWPORT_MARGIN).max(0.0)
    36	    }
    37	
    38	    /// `min(preferred, calc(100vw - 24px))`.
    39	    pub fn clamped_width(preferred: f32, viewport_width: f32) -> f32 {
    40	        preferred.min(available_width(viewport_width))
    41	    }
    42	
    43	    /// Independent min/max preferred widths after the oracle viewport yield.
    44	    pub fn clamped_width_bounds(
    45	        preferred_min: f32,
    46	        preferred_max: f32,
    47	        viewport_width: f32,
    48	    ) -> (f32, f32) {
    49	        let available = available_width(viewport_width);
    50	        (preferred_min.min(available), preferred_max.min(available))
    51	    }
    52	
    53	    /// `calc(100dvh - 12px - max(12px, frame-overlay-top))`, floored at zero.
    54	    pub fn max_height(viewport: PopoverViewport) -> f32 {
    55	        (viewport.height - VIEWPORT_MARGIN - VIEWPORT_MARGIN.max(viewport.frame_overlay_top))
    56	            .max(0.0)
    57	    }
    58	}
    59	
    60	/// `--dsh-composer-*` fallback geometry used by the docked composer.
    61	pub mod composer {
    62	    /// Main composer card width is content width + 32px.
    63	    pub const CARD_EXTRA_WIDTH: f32 = 32.0;
    64	    pub const EMBEDDED_CARD_MAX_WIDTH: f32 = 912.0;
    65	    pub const MAIN_SIDE_CLEARANCE: f32 = 16.0;
    66	    pub const EMBEDDED_SIDE_CLEARANCE: f32 = 8.0;
    67	    /// Compatibility alias for the main occurrence.
    68	    pub const SIDE_CLEARANCE: f32 = MAIN_SIDE_CLEARANCE;
    69	    pub const DOCK_INSET: f32 = 8.0;
    70	    pub const STACK_GAP: f32 = 6.0;
    71	
    72	    pub const fn card_max_width(content_width: f32) -> f32 {
    73	        content_width + CARD_EXTRA_WIDTH
    74	    }
    75	
    76	    pub fn embedded_card_max_width(container_width: f32) -> f32 {
    77	        (container_width - 16.0)
    78	            .min(EMBEDDED_CARD_MAX_WIDTH)
    79	            .max(0.0)
    80	    }
    81	}
    82	
    83	/// `ContextMeter.module.css`.
    84	pub mod context_meter {
    85	    pub const TRIGGER_GAP: f32 = 6.0;
    86	    pub const TRIGGER_PADDING_X: f32 = 8.0;
    87	    pub const TRIGGER_PADDING_Y: f32 = 1.0;
    88	    pub const TRIGGER_FONT_SIZE: f32 = 12.0;
    89	    pub const TRIGGER_LINE_HEIGHT: f32 = 20.0;
    90	    pub const RING_EDGE: f32 = 14.0;
    91	    pub const RING_RADIUS: f32 = 5.5;
    92	    pub const RING_STROKE: f32 = 2.0;
    93	    pub const PANEL_WIDTH: f32 = 264.0;
    94	    pub const PANEL_VIEWPORT_MARGIN: f32 = 12.0;
    95	    pub const PANEL_PADDING: f32 = 12.0;
    96	    pub const PANEL_RADIUS: f32 = 16.0;
    97	    pub const PANEL_FONT_SIZE: f32 = 12.0;
    98	    pub const PANEL_LINE_HEIGHT: f32 = 20.0;
    99	    pub const HEADER_GAP: f32 = 6.0;
   100	    pub const BAR_MARGIN_TOP: f32 = 10.0;
   101	    pub const BAR_MARGIN_BOTTOM: f32 = 12.0;
   102	    pub const BAR_HEIGHT: f32 = 4.0;
   103	    pub const BAR_GAP: f32 = 1.0;
   104	    pub const SEGMENT_MIN_WIDTH: f32 = 2.0;
   105	    pub const SWATCH_EDGE: f32 = 8.0;
   106	    pub const SWATCH_RADIUS: f32 = 2.0;
   107	    pub const ROW_GAP: f32 = 12.0;
   108	    pub const ROW_PADDING_Y: f32 = 2.0;
   109	}
   110	
   111	/// `HeroShell.module.css` and the hero-owned rules in `ConversationRoot.module.css`.
   112	pub mod hero {
   113	    pub const PAGE_PADDING_X: f32 = 24.0;
   114	    pub const STACK_GAP: f32 = 12.0;
   115	    pub const HEADLINE_GAP: f32 = 10.0;
   116	    pub const FISH_WIDTH: f32 = 34.0;
   117	    pub const TITLE_FONT_SIZE: f32 = 26.0;
   118	    pub const TITLE_LINE_HEIGHT: f32 = 32.0;
   119	    pub const TITLE_WEIGHT: f32 = 500.0;
   120	    pub const BADGE_FONT_SIZE: f32 = 12.0;
   121	    pub const BADGE_LINE_HEIGHT: f32 = 18.0;
   122	    pub const BADGE_PADDING_X: f32 = 7.0;
   123	    pub const BADGE_RADIUS: f32 = 999.0;
   124	    pub const WORKSPACE_ROW_GAP: f32 = 0.0;
   125	    pub const WORKSPACE_ROW_MARGIN_TOP: f32 = 0.0;
   126	    pub const WORKSPACE_ROW_PADDING_LEFT: f32 = 8.0;
   127	    pub const WORKSPACE_ROW_PADDING_RIGHT: f32 = 0.0;
   128	    pub const COMPOSER_HERO_GAP: f32 = 8.0;
   129	    pub const COMPOSER_HERO_PADDING_BOTTOM: f32 = 32.0;
   130	    pub const CHIP_HEIGHT: f32 = 28.0;
   131	    pub const CHIP_GAP: f32 = 4.0;
   132	    pub const CHIP_PADDING_X: f32 = 8.0;
   133	}
   134	
   135	/// Conversation root geometry relevant to this unit.
   136	pub mod conversation_root {
   137	    pub const HEADER_HEIGHT: f32 = 44.0;
   138	    pub const TITLE_ROW_HEIGHT: f32 = 40.0;
   139	    pub const TABS_HEIGHT: f32 = 36.0;
   140	    pub const TAB_LABEL_MAX_WIDTH: f32 = 88.0;
   141	    pub const WIDTH_HANDLE_EDGE: f32 = 88.0;
   142	    pub const WIDTH_HANDLE_WIDTH: f32 = 12.0;
   143	    pub const WIDTH_HANDLE_HIT_WIDTH: f32 = 20.0;
   144	    pub const SCROLLBAR_WIDTH: f32 = 8.0;
   145	    pub const COMPOSER_FADE_BAND: f32 = 36.0;
   146	}
   147	
   148	/// `QueueDock.module.css`.
   149	pub mod queue_dock {
   150	    pub const PANEL_PADDING_Y: f32 = 2.0;
   151	    pub const PANEL_TOP_RADIUS: f32 = 16.0;
   152	    pub const CONTROL_RADIUS_MD: f32 = 12.0;
   153	    pub const CONTROL_RADIUS_SM: f32 = 8.0;
   154	    pub const CONTROL_RADIUS_XS: f32 = 4.0;
   155	    pub const HEADER_HEIGHT: f32 = 36.0;
   156	    pub const HEADER_GAP: f32 = 10.0;
   157	    pub const HEADER_PADDING_X: f32 = 12.0;
   158	    pub const HEADER_PADDING_Y: f32 = 4.0;
   159	    pub const COUNT_FONT_SIZE: f32 = 13.0;
   160	    pub const COUNT_LINE_HEIGHT: f32 = 24.0;
   161	    pub const CHEVRON_EDGE: f32 = 14.0;
   162	    pub const LIST_MAX_HEIGHT: f32 = 180.0;
   163	    pub const ROW_MIN_HEIGHT: f32 = 36.0;
   164	    pub const ROW_GAP: f32 = 10.0;
   165	    pub const ROW_PADDING_LEFT: f32 = 12.0;
   166	    pub const ROW_PADDING_RIGHT: f32 = 5.0;
   167	    pub const ROW_PADDING_Y: f32 = 4.0;
   168	    pub const ATTACHMENTS_GAP: f32 = 4.0;
   169	    pub const ATTACHMENTS_MAX_WIDTH_RATIO: f32 = 0.55;
   170	    pub const FILE_HEIGHT: f32 = 24.0;
   171	    pub const FILE_MIN_WIDTH: f32 = 74.0;
   172	    pub const FILE_MAX_WIDTH: f32 = 180.0;
   173	    pub const FILE_ICON_EDGE: f32 = 16.0;
   174	    pub const FILE_SIZE_FONT_SIZE: f32 = 10.0;
   175	    pub const THUMB_EDGE: f32 = 24.0;
   176	    pub const ACTIONS_GAP: f32 = 8.0;
   177	    pub const ACTION_EDGE: f32 = 28.0;
   178	
   179	    /// The dock width subtracts two side clearances and two dock insets, then
   180	    /// clamps to the composer card minus the same two insets.
   181	    pub fn width_with_card(container_width: f32, card_max_width: f32, side_clearance: f32) -> f32 {
   182	        let available = container_width - 2.0 * side_clearance - 2.0 * super::composer::DOCK_INSET;
   183	        let card = card_max_width - 2.0 * super::composer::DOCK_INSET;
   184	        available.min(card).max(0.0)
   185	    }
   186	
   187	    /// Main-occurrence dock width.
   188	    pub fn width(container_width: f32, card_max_width: f32) -> f32 {
   189	        width_with_card(
   190	            container_width,
   191	            card_max_width,
   192	            super::composer::MAIN_SIDE_CLEARANCE,
   193	        )
   194	    }
   195	
   196	    /// Negative bottom margin tucks the square-bottom panel 3px under the input card.
   197	    pub const fn bottom_margin() -> f32 {
   198	        -super::composer::STACK_GAP - 3.0
   199	    }
   200	}
   201	
   202	/// `TodoPanel.module.css`.
   203	pub mod todo_panel {
   204	    pub const BODY_GAP: f32 = 8.0;
   205	    pub const BODY_PADDING_X: f32 = 12.0;
   206	    pub const BODY_PADDING_Y: f32 = 6.0;
   207	    pub const HEADER_GAP: f32 = 10.0;
   208	    pub const LEAD_EDGE: f32 = 16.0;
   209	    pub const TITLE_FONT_SIZE: f32 = 13.0;
   210	    pub const TITLE_LINE_HEIGHT: f32 = 24.0;
   211	    pub const PROGRESS_FONT_SIZE: f32 = 13.0;
   212	    pub const PROGRESS_LINE_HEIGHT: f32 = 20.0;
   213	    pub const LIST_GAP: f32 = 8.0;
   214	    pub const LIST_MAX_HEIGHT: f32 = 180.0;
   215	    pub const ITEM_GAP: f32 = 10.0;
   216	    pub const ITEM_FONT_SIZE: f32 = 13.0;
   217	    pub const ITEM_LINE_HEIGHT: f32 = 20.0;
   218	    pub const GLYPH_EDGE: f32 = 16.0;
   219	    pub const ROOT_RADIUS: f32 = 16.0;
   220	
   221	    /// TodoPanel subtracts two side clearances and four dock insets, then
   222	    /// clamps to the composer card minus four insets.
   223	    pub fn width_with_card(container_width: f32, card_max_width: f32, side_clearance: f32) -> f32 {
   224	        let available = container_width - 2.0 * side_clearance - 4.0 * super::composer::DOCK_INSET;
   225	        let card = card_max_width - 4.0 * super::composer::DOCK_INSET;
   226	        available.min(card).max(0.0)
   227	    }
   228	
   229	    /// Main-occurrence TodoPanel width.
   230	    pub fn width(container_width: f32, card_max_width: f32) -> f32 {
   231	        width_with_card(
   232	            container_width,
   233	            card_max_width,
   234	            super::composer::MAIN_SIDE_CLEARANCE,
   235	        )
   236	    }
   237	}
