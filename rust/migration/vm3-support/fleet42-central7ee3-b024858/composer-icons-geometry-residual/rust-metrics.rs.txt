     1	//! Geometry and motion constants transcribed from the client stylesheets.
     2	
     3	/// `--dsw-radius-*` (`base.css`).
     4	pub mod radius {
     5	    pub const XS: f32 = 4.0;
     6	    pub const SM: f32 = 8.0;
     7	    pub const MD: f32 = 12.0;
     8	    pub const LG: f32 = 16.0;
     9	    pub const XL: f32 = 20.0;
    10	    pub const PANEL: f32 = 28.0;
    11	    pub const PILL: f32 = 999.0;
    12	}
    13	
    14	/// `--ds-transition-duration*` and `--ds-ease-in-out` (`base.css`).
    15	pub mod motion {
    16	    use std::time::Duration;
    17	
    18	    pub const FAST: Duration = Duration::from_millis(100);
    19	    pub const STANDARD: Duration = Duration::from_millis(200);
    20	    pub const SLOW: Duration = Duration::from_millis(300);
    21	    /// `cubic-bezier(0.4, 0, 0.2, 1)`.
    22	    pub const EASE_IN_OUT: (f32, f32, f32, f32) = (0.4, 0.0, 0.2, 1.0);
    23	
    24	    /// Evaluate [`EASE_IN_OUT`] at linear progress `t` (Newton iteration on x).
    25	    pub fn ease_in_out(t: f32) -> f32 {
    26	        cubic_bezier(EASE_IN_OUT, t)
    27	    }
    28	
    29	    pub fn cubic_bezier((x1, y1, x2, y2): (f32, f32, f32, f32), t: f32) -> f32 {
    30	        let t = t.clamp(0.0, 1.0);
    31	        let bez = |a: f32, b: f32, s: f32| {
    32	            let u = 1.0 - s;
    33	            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    34	        };
    35	        let dbez = |a: f32, b: f32, s: f32| {
    36	            let u = 1.0 - s;
    37	            3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
    38	        };
    39	        let mut s = t;
    40	        for _ in 0..8 {
    41	            let dx = dbez(x1, x2, s);
    42	            if dx.abs() < 1e-6 {
    43	                break;
    44	            }
    45	            s = (s - (bez(x1, x2, s) - t) / dx).clamp(0.0, 1.0);
    46	        }
    47	        bez(y1, y2, s)
    48	    }
    49	}
    50	
    51	/// `focus.css`.
    52	pub mod focus {
    53	    pub const RING_WIDTH: f32 = 2.0;
    54	}
    55	
    56	/// `scrollbar.css`.
    57	pub mod scrollbar {
    58	    pub const WIDTH: f32 = 5.0;
    59	}
    60	
    61	/// `SidebarRoot.module.css`.
    62	pub mod sidebar {
    63	    pub const FONT_SIZE: f32 = 14.0;
    64	    pub const INLINE_PADDING: f32 = 8.0;
    65	    pub const BLOCK_PADDING: f32 = 6.0;
    66	    pub const ROW_PADDING: f32 = 12.0;
    67	    pub const LABEL_GAP: f32 = 6.0;
    68	    pub const PAINT_INSET: f32 = 3.0;
    69	    /// macOS traffic-light strip holding the panel toggle.
    70	    pub const TOP_STRIP_HEIGHT: f32 = 52.0;
    71	    /// `.topStrip + .logoRow` overlap.
    72	    pub const TOP_STRIP_LOGO_OVERLAP: f32 = 12.0;
    73	    pub const LOGO_ROW_HEIGHT: f32 = 60.0;
    74	    pub const LOGO_ROW_GAP: f32 = 8.0;
    75	    pub const BRAND_MARK: f32 = 24.0;
    76	    pub const BRAND_NAME_SIZE: f32 = 18.0;
    77	    pub const BRAND_NAME_LINE_HEIGHT: f32 = 24.0;
    78	    pub const BRAND_NAME_LETTER_SPACING_EM: f32 = 0.04;
    79	    pub const ICON_BUTTON: f32 = 28.0;
    80	    pub const NEW_SESSION_HEIGHT: f32 = 38.0;
    81	    pub const NEW_SESSION_PADDING_Y: f32 = 8.0;
    82	    pub const NEW_SESSION_PADDING_X: f32 = 12.0;
    83	    pub const NEW_SESSION_LINE_HEIGHT: f32 = 22.0;
    84	    pub const NEW_SESSION_BORDER: f32 = 0.5;
    85	    pub const RAIL_PADDING_TOP: f32 = 18.0;
    86	    pub const RAIL_PADDING_X: f32 = 10.0;
    87	    pub const RAIL_PADDING_BOTTOM: f32 = 6.0;
    88	    pub const RAIL_BUTTON: f32 = 36.0;
    89	    pub const RAIL_GAP: f32 = 12.0;
    90	}
    91	
    92	/// `ConversationRoot.module.css` and `HeroShell.module.css`.
    93	pub mod conversation {
    94	    pub const HEADER_MIN_HEIGHT: f32 = 76.0;
    95	    pub const HEADER_BLANK_HEIGHT: f32 = 52.0;
    96	    pub const HEADER_PADDING_TOP: f32 = 10.0;
    97	    pub const HEADER_PADDING_LEFT: f32 = 20.0;
    98	    pub const HEADER_PADDING_RIGHT: f32 = 28.0;
    99	    pub const TITLE_ROW_MIN_HEIGHT: f32 = 30.0;
   100	    pub const TAB_MARGIN_TOP: f32 = 10.0;
   101	    pub const TAB_HIT_BOX: f32 = 35.0;
   102	    pub const TAB_INDICATOR: f32 = 2.0;
   103	    pub const CHAT_CONTENT_MIN: f32 = 680.0;
   104	    pub const CHAT_CONTENT_MAX: f32 = 880.0;
   105	    pub const CHAT_CONTENT_RATIO: f32 = 0.64;
   106	    pub const HERO_PADDING_X: f32 = 24.0;
   107	    pub const HERO_STACK_GAP: f32 = 12.0;
   108	    pub const HERO_HEADLINE_SIZE: f32 = 26.0;
   109	    pub const HERO_HEADLINE_LINE_HEIGHT: f32 = 32.0;
   110	    pub const HERO_HEADLINE_WEIGHT: f32 = 500.0;
   111	    pub const HERO_HEADLINE_GAP: f32 = 10.0;
   112	    pub const HERO_TITLE_GAP: f32 = 7.0;
   113	
   114	    /// `--dsh-chat-content-width-resolved`:
   115	    /// `clamp(680px, column * 0.64, 880px)`, never wider than the column minus gutters.
   116	    pub fn chat_content_width(column: f32) -> f32 {
   117	        (column * CHAT_CONTENT_RATIO)
   118	            .clamp(CHAT_CONTENT_MIN, CHAT_CONTENT_MAX)
   119	            .min((column - 2.0 * super::composer::SIDE_CLEARANCE).max(0.0))
   120	    }
   121	}
   122	
   123	/// `InputBar.module.css`.
   124	pub mod composer {
   125	    pub const CARD_RADIUS: f32 = super::radius::PANEL;
   126	    pub const CARD_PADDING_TOP: f32 = 8.0;
   127	    pub const CARD_GAP: f32 = 12.0;
   128	    pub const SIDE_CLEARANCE: f32 = 16.0;
   129	    pub const DOCK_BOTTOM: f32 = 4.0;
   130	    pub const INPUT_MIN_DOCKED: f32 = 36.0;
   131	    pub const INPUT_MIN_HERO: f32 = 52.0;
   132	    pub const INPUT_PADDING: (f32, f32, f32, f32) = (4.0, 8.0, 0.0, 14.0);
   133	    pub const SCROLL_MARGIN_RIGHT: f32 = 4.0;
   134	    pub const TEXT_MAX_HEIGHT: f32 = 336.0;
   135	    pub const ROW_PADDING: (f32, f32, f32) = (4.0, 8.0, 8.0);
   136	    pub const ROW_GAP: f32 = 12.0;
   137	    pub const ROUND_BUTTON: f32 = 32.0;
   138	    pub const PENDING_DOT: f32 = 8.0;
   139	
   140	    /// `--dsh-composer-card-max-width`: chat content width + 32px.
   141	    pub fn card_max_width(column: f32) -> f32 {
   142	        super::conversation::chat_content_width(column) + 32.0
   143	    }
   144	}
   145	
   146	/// `apps/desktop/src/main.ts` and `windows-layout.ts`.
   147	pub mod window {
   148	    pub const DEFAULT_SIZE: (f32, f32) = (1280.0, 820.0);
   149	    pub const MIN_SIZE: (f32, f32) = (520.0, 600.0);
   150	    pub const TRAFFIC_LIGHT_POSITION: (f32, f32) = (16.0, 18.0);
   151	    /// `AppFrame.module.css` leading chrome clearance past the traffic lights.
   152	    pub const MAC_LEADING_CLEARANCE: f32 = 160.0;
   153	    pub const MAC_LEADING_CLEARANCE_FULLSCREEN: f32 = 84.0;
   154	    pub const WINDOWS_TITLEBAR_HEIGHT: f32 = 40.0;
   155	    /// Native Windows caption buttons are 46px wide.
   156	    pub const WINDOWS_CAPTION_BUTTON_WIDTH: f32 = 46.0;
   157	}
   158	
   159	#[cfg(test)]
   160	mod tests {
   161	    #[test]
   162	    fn ease_in_out_hits_endpoints() {
   163	        assert!(super::motion::ease_in_out(0.0).abs() < 1e-4);
   164	        assert!((super::motion::ease_in_out(1.0) - 1.0).abs() < 1e-4);
   165	        assert!(super::motion::ease_in_out(0.5) > 0.5);
   166	    }
   167	
   168	    #[test]
   169	    fn chat_width_clamps() {
   170	        assert_eq!(super::conversation::chat_content_width(1000.0), 680.0);
   171	        assert_eq!(super::conversation::chat_content_width(2000.0), 880.0);
   172	        assert_eq!(super::conversation::chat_content_width(500.0), 468.0);
   173	    }
   174	}
