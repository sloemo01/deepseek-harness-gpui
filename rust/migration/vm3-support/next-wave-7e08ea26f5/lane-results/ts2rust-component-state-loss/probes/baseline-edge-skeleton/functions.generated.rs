// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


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

