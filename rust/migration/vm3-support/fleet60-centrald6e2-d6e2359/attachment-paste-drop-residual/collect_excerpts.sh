#!/bin/bash
set -euo pipefail
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/attachment-paste-drop-residual
C=d6e23593aa48c69ef4e823a842eaddb61d2ad200
R=/Users/devin/repos/deepseek-harness-gpui
O=/Users/devin/repos/deepseek-harness
{
echo '# exact candidate line scan'
echo "candidate=$C"
echo "generated=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
echo
echo '## AP-1 composer paste'
git -C "$R" grep -n 'read_from_clipboard' "$C" -- rust/crates/ui-prelude/src/composer_view.rs
echo
echo '## AP-2 document paste routing production wiring'
git -C "$R" grep -n -E 'ComposerFileIntake|PasteEvent' "$C" -- rust/apps/dsh-gpui/src 2>&1 || echo 'no production matches in rust/apps/dsh-gpui/src'
echo 'register_file_intake all-crate production/test hits:'
git -C "$R" grep -n -E 'register_file_intake|create_composer_file_intake|file_intake::ComposerFileIntake' "$C" -- rust/crates rust/apps 2>&1 || echo 'no register/create production hits outside type declarations'
echo
echo '## AP-3 ExternalPaths drop handlers'
git -C "$R" grep -n -E 'drag_over::<gpui::ExternalPaths>|on_drop::<gpui::ExternalPaths>' "$C" -- rust/apps/dsh-gpui/src/main.rs
echo 'u146a drag/drop production callers:'
git -C "$R" grep -n -E '\.drag_enter\(|\.drop_items\(' "$C" -- rust/apps rust/crates 2>&1 || echo 'no production callers of AttachmentView drag_enter/drop_items'
echo
echo '## AP-4 directory/path classification'
git -C "$R" grep -n 'path.is_dir' "$C" -- rust/apps/dsh-gpui/src/main.rs
git -C "$R" grep -n 'classify_file_intake' "$C" -- rust/ | head -10
echo
echo '## AP-5 refusal interaction'
git -C "$R" grep -n -E 'fn interactive|\.tooltip\(' "$C" -- rust/crates/client/ui-attachment/src/units/u146a/view.rs | head -10
echo
echo '## AP-6 canonical object publication'
git -C "$R" grep -n -E 'async fn publish_object|tokio::fs::metadata\(&path\)|tokio::fs::rename|sync_ancestors_below_root|publish_object\(&self.root|publish_staged_object\(&self.root|publish_immutable_alias\(&self.root' "$C" -- rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs
echo
echo '## AP-7 wheel'
git -C "$R" grep -n -E 'delta_y == 0|delta_x != 0|stop_propagation' "$C" -- rust/crates/client/ui-attachment/src/units/u146a/view.rs rust/crates/client/ui-attachment/src/units/u146a/mod.rs
echo
echo '## AP-8 can_accept_drop wiring'
git -C "$R" grep -n 'can_accept_drop' "$C" -- rust/apps/dsh-gpui/src/main.rs 2>&1 || echo '0 occurrences in rust/apps/dsh-gpui/src/main.rs'
git -C "$R" grep -n -E 'can_accept_drop:' "$C" -- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs | head -3
echo
echo '## AP-9 failure typing/copy'
git -C "$R" grep -n -E 'failure: Option<String>|projection.refusal = None|Ok\(Err\(error\)\) => Err\(error.message\)|file.stillUploading' "$C" -- rust/apps/dsh-gpui/src/main.rs | head -30
echo
echo '## AP-10 echo attachment id'
git -C "$R" grep -n 'id: attachment.receipt_id.clone().unwrap_or_default()' "$C" -- rust/apps/dsh-gpui/src/main.rs
git -C "$R" grep -n -A4 'pub struct FileUploadValue' "$C" -- rust/crates/client/file-upload/src/units/u167a/types.rs | head -8
} > "$ART/candidate-line-scan.txt"

mkdir -p "$ART/excerpts"
git -C "$O" show HEAD:packages/client/ui-conversation/src/client/input/editor/keymap.ts | nl -ba | sed -n '338,362p' > "$ART/excerpts/oracle-keymap-paste.txt"
git -C "$O" show HEAD:packages/client/ui-conversation/src/client/input/file-intake.ts | nl -ba | sed -n '1,105p' > "$ART/excerpts/oracle-file-intake.txt"
git -C "$O" show HEAD:packages/client/ui-conversation/src/client/apply.ts | nl -ba | sed -n '494,545p' > "$ART/excerpts/oracle-apply-addfiles.txt"
git -C "$O" show HEAD:packages/client/ui-attachment/src/client/drop-events.ts | nl -ba | sed -n '32,110p' > "$ART/excerpts/oracle-drop-events.txt"
git -C "$O" show HEAD:packages/client/ui-attachment/src/client/ComposerAttachments.tsx | nl -ba | sed -n '87,135p' > "$ART/excerpts/oracle-composer-attachments.txt"
git -C "$O" show HEAD:packages/client/ui-attachment/src/AttachmentRail.tsx | nl -ba | sed -n '96,124p' > "$ART/excerpts/oracle-attachment-rail.txt"
git -C "$O" show HEAD:packages/client/ui-conversation/src/client/service.ts | nl -ba | sed -n '250,285p' > "$ART/excerpts/oracle-service-echo.txt"
git -C "$O" show HEAD:packages/client/ui-conversation/src/client/service.ts | nl -ba | sed -n '415,435p' > "$ART/excerpts/oracle-service-failure.txt"
git -C "$O" show HEAD:packages/attachment/attachment-local/src/store.ts | nl -ba | sed -n '203,285p' > "$ART/excerpts/oracle-immutable-store.txt"

git -C "$R" show "$C":rust/apps/dsh-gpui/src/main.rs | sed -n '13030,13610p' > "$ART/rust-composer-excerpt.txt"
git -C "$R" show "$C":rust/apps/dsh-gpui/src/main.rs | sed -n '14190,14260p' > "$ART/rust-keymap-excerpt.txt"
git -C "$R" show "$C":rust/apps/dsh-gpui/src/main.rs | sed -n '19950,20030p' > "$ART/rust-drop-render-excerpt.txt"
git -C "$R" show "$C":rust/crates/client/ui-attachment/src/units/u146a/view.rs > "$ART/rust-u146a-view.rs"
git -C "$R" show "$C":rust/crates/client/ui-attachment/src/units/u146a/mod.rs > "$ART/rust-u146a-mod.rs"
