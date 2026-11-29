#!/bin/sh
# Exact extraction script used by this lane (artifact-generation copy; not executed against product source).
A=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/attachment-paste-drop
R=/Users/devin/repos/deepseek-harness
G=/Users/devin/repos/deepseek-harness-gpui
C=b94d86436aaa20a324f00ddacd43788c1bc2ffb0
{
echo '### oracle file-intake.ts lines 1-99'; nl -ba "$R/packages/client/ui-conversation/src/client/input/file-intake.ts" | sed -n '1,99p';
echo '### oracle keymap.ts paste lines 123-139'; nl -ba "$R/packages/client/ui-conversation/src/client/input/editor/keymap.ts" | sed -n '123,139p';
echo '### oracle InputBar.tsx intake lines 244-277, slot lines 360-376'; nl -ba "$R/packages/client/ui-conversation/src/client/skeleton/InputBar.tsx" | sed -n '244,277p;360,376p';
echo '### oracle apply.ts addFiles lines 498-540'; nl -ba "$R/packages/client/ui-conversation/src/client/apply.ts" | sed -n '498,540p';
echo '### oracle ComposerAttachments.tsx lines 33-167'; nl -ba "$R/packages/client/ui-attachment/src/client/ComposerAttachments.tsx" | sed -n '33,167p';
echo '### oracle drop-events.ts lines 32-94'; nl -ba "$R/packages/client/ui-attachment/src/client/drop-events.ts" | sed -n '32,94p';
echo '### oracle ComposerAttachments.module.css progress/remove lines'; nl -ba "$R/packages/client/ui-attachment/src/client/ComposerAttachments.module.css" | sed -n '35,105p';
echo '### oracle FileCard.module.css progress/remove lines'; nl -ba "$R/packages/client/ui-attachment/src/FileCard.module.css" | sed -n '80,180p';
echo '### oracle attachment storage dedup lines'; nl -ba "$R/packages/attachment/attachment-local/src/store.ts" | sed -n '349,390p'; nl -ba "$R/packages/attachment/attachment-local/src/file-store.ts" | sed -n '70,145p'; nl -ba "$R/packages/attachment/attachment-local/tests/file-store.spec.ts" | sed -n '108,130p';
} > "$A/oracle-excerpts.txt"
{
echo '### rust dsh-gpui composer facts and slot callback'; git -C "$G" show "$C:rust/apps/dsh-gpui/src/main.rs" | nl -ba | sed -n '16420,16560p';
echo '### rust dsh-gpui submission attachment echo'; git -C "$G" show "$C:rust/apps/dsh-gpui/src/main.rs" | nl -ba | sed -n '960,982p';
echo '### rust dsh-gpui only drop usage near workspace panel'; git -C "$G" show "$C:rust/apps/dsh-gpui/src/main.rs" | nl -ba | sed -n '16145,16162p';
echo '### rust composer paste'; git -C "$G" show "$C:rust/crates/ui-prelude/src/composer_view.rs" | nl -ba | sed -n '190,212p';
echo '### rust attachment behavior'; git -C "$G" show "$C:rust/crates/client/ui-attachment/src/units/u146a/mod.rs" | nl -ba | sed -n '100,250p';
echo '### rust AttachmentView projection/interactions'; git -C "$G" show "$C:rust/crates/client/ui-attachment/src/units/u146a/view.rs" | nl -ba | sed -n '135,270p;560,750p;1002,1115p';
echo '### rust intake classifier'; git -C "$G" show "$C:rust/crates/client/ui-conversation/src/units/u121a/apply.rs" | nl -ba | sed -n '504,635p';
echo '### rust paste keymap'; git -C "$G" show "$C:rust/crates/client/ui-conversation/src/units/u121b/keymap.rs" | nl -ba | sed -n '45,90p;327,356p';
echo '### rust create drafts'; git -C "$G" show "$C:rust/crates/client/ui-conversation/src/units/u119a/service.rs" | nl -ba | sed -n '500,650p';
echo '### rust canonical storage'; git -C "$G" show "$C:rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs" | nl -ba | sed -n '95,145p;370,520p';
} > "$A/rust-excerpts.txt"
