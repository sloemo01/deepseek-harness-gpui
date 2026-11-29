#!/bin/sh
set -eu
COMMIT=2675a9da7b56bebc9de1c7531ad02a036ac1b2b1
RUST=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/attachment-paste-drop-residual
rust_range() {
  file=$1; start=$2; end=$3
  echo "===== $file:$start-$end"
  cd "$RUST" && git show "$COMMIT:$file" | nl -ba | sed -n "${start},${end}p"
}
oracle_range() {
  file=$1; start=$2; end=$3
  echo "===== $file:$start-$end"
  cd "$ORACLE" && nl -ba "$file" | sed -n "${start},${end}p"
}
{
rust_range rust/apps/dsh-gpui/Cargo.toml 18 23
rust_range rust/apps/dsh-gpui/src/main.rs 4818 4856
rust_range rust/apps/dsh-gpui/src/main.rs 5065 5085
rust_range rust/apps/dsh-gpui/src/main.rs 5928 5945
rust_range rust/apps/dsh-gpui/src/main.rs 11754 11963
rust_range rust/apps/dsh-gpui/src/main.rs 13196 13330
rust_range rust/apps/dsh-gpui/src/main.rs 18490 18607
rust_range rust/apps/dsh-gpui/src/main.rs 18840 18890
rust_range rust/apps/dsh-gpui/src/main.rs 1911 1938
rust_range rust/apps/dsh-gpui/src/main.rs 1955 2045
rust_range rust/crates/ui-prelude/src/composer_view.rs 294 315
rust_range rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 157 250
rust_range rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 528 542
rust_range rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 596 612
rust_range rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 633 668
rust_range rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs 997 1037
rust_range rust/crates/client/ui-conversation/src/units/u121a/apply.rs 563 630
rust_range rust/crates/client/ui-conversation/src/units/u119a/service.rs 39 48
rust_range rust/crates/client/ui-conversation/src/units/u119a/service.rs 511 563
rust_range rust/crates/client/ui-conversation/src/units/u119a/service.rs 628 647
rust_range rust/crates/client/ui-conversation/src/units/u119a/service.rs 704 913
rust_range rust/crates/client/ui-attachment/src/units/u146a/view.rs 230 264
rust_range rust/crates/client/ui-attachment/src/units/u146a/view.rs 342 366
rust_range rust/crates/client/ui-attachment/src/units/u146a/view.rs 620 693
rust_range rust/crates/client/ui-attachment/src/units/u146a/view.rs 749 814
rust_range rust/crates/client/ui-attachment/src/units/u146a/view.rs 1216 1224
rust_range rust/crates/client/ui-attachment/src/units/u146a/view.rs 1226 1365
rust_range rust/crates/client/ui-attachment/src/units/u146a/mod.rs 477 501
rust_range rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs 97 141
rust_range rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs 388 530
echo '===== external pinned dependency gpui-0.2.2 src/platform.rs:1502-1515 (Cargo.lock checksum in candidate)'
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/platform.rs | sed -n '1502,1515p'
echo '===== external pinned dependency gpui-0.2.2 src/platform/mac/platform.rs:1102-1136'
nl -ba /Users/devin/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/platform/mac/platform.rs | sed -n '1102,1136p'
} > "$ART/rust-excerpts.txt"
{
oracle_range packages/client/ui-conversation/src/client/input/file-intake.ts 1 99
oracle_range packages/client/ui-conversation/src/client/input/editor/keymap.ts 342 358
oracle_range packages/client/ui-attachment/src/client/drop-events.ts 1 94
oracle_range packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 241 285
oracle_range packages/client/ui-conversation/src/client/apply.ts 498 545
oracle_range packages/client/ui-attachment/src/client/ComposerAttachments.tsx 33 160
oracle_range packages/client/ui-attachment/src/AttachmentRail.tsx 100 127
oracle_range packages/client/ui-conversation/src/client/service.ts 239 352
oracle_range packages/attachment/attachment-local/src/file-store.ts 77 140
oracle_range packages/attachment/attachment-local/src/store.ts 349 393
} > "$ART/oracle-excerpts.txt"
