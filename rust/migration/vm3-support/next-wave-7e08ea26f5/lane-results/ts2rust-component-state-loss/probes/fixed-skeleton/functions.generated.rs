// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/client/ui-sidebar-documentpreview/src/client/zoom/ZoomViewport.tsx
pub fn pointer_anchor(client_x: f64, client_y: f64) -> Option<PointerAnchor> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-sidebar-documentpreview/src/client/zoom/ZoomViewport.tsx
pub fn fit_width_zoom(viewport_width: f64, intrinsic_width: Option<f64>, horizontal_inset: serde_json::Value) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-sidebar-documentpreview/src/client/zoom/ZoomViewport.tsx
// behavior oracle: hooks(useCallback=11,useEffect=2,useLayoutEffect=1,useRef=9,useState=2) refs=9 timers=7 subscriptions=7 focus-scroll=2; exact entries are in component-behavior.generated.json.
pub fn zoom_viewport(props: ZoomViewportProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-sidebar-terminal/src/client/terminal.tsx
// behavior oracle: hooks(useEffect=1,useTabInfo=1,useTerminal=1,useTheme=1); exact entries are in component-behavior.generated.json.
pub fn terminal_body(arg_0: TerminalBodyProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-sidebar-terminal/src/client/terminal.tsx
// behavior oracle: hooks(useEffect=2,useLayoutEffect=5,useRef=6) refs=6 subscriptions=5 focus-scroll=1; exact entries are in component-behavior.generated.json.
pub fn terminal_screen(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-sidebar-terminal/src/client/terminal.tsx
pub fn terminal_font_family(list: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-sidebar-terminal/src/client/terminal.tsx
pub fn fit_screen(xterm: Terminal, fit: FitAddon, state: TerminalViewState, model: TerminalView) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: apps/desktop/src/client/WelcomePage.tsx
// behavior oracle: hooks(useEffect=3,useRef=9,useState=9) refs=9 timers=2 focus-scroll=3; exact entries are in component-behavior.generated.json.
pub fn welcome(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/AssistantNodeView.tsx
// wrapper oracle: memo; preserve wrapper semantics before the function body.
// behavior oracle: hooks(useCallback=2,useContextMenu=1,useMemo=2,usePresentation=1,useTurnData=1); exact entries are in component-behavior.generated.json.
pub fn assistant_node_view(arg_0: AssistantNodeViewProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub fn same_rows(previous: AnimatedRowsProps, next: AnimatedRowsProps) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub fn visible_viewport(list: HTMLElement) -> Viewport {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub fn intersects(row: DOMRect, viewport: Viewport) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
impl AnimatedRows {
    pub fn get_snapshot_before_update(&self, previous: AnimatedRowsProps) -> Option<RowSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn component_did_update(&self, previous: AnimatedRowsProps, state: serde_json::Value, snapshot: Option<RowSnapshot>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn component_will_unmount(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_positions(&self) -> std::collections::HashMap<String, RowPosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn r#move(&self, element: HTMLElement, keyframes: Vec<Keyframe>, duration: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_movements(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_exit(&self, key: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> ReactNode {
        todo!("port exact TypeScript method body from migration IR")
    }
}

