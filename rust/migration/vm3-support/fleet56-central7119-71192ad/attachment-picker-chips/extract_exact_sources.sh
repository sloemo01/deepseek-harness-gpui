#!/bin/bash
set -euo pipefail
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/attachment-picker-chips
REPO=/Users/devin/repos/deepseek-harness-gpui
ORACLE=/Users/devin/repos/deepseek-harness
C=71192adb8480ad4c6102f808a241edc620829e61
extract_git() {
  local out=$1 path=$2; shift 2
  {
    echo "Exact candidate $C excerpt: $path"
    echo
    while [ "$#" -gt 0 ]; do
      local title=$1 a=$2 b=$3; shift 3
      echo "### $title lines $a-$b"
      git -C "$REPO" show "$C:$path" | nl -ba | sed -n "${a},${b}p"
      echo
    done
  } > "$ART/$out"
}
extract_oracle() {
  local out=$1; shift
  {
    echo "TypeScript oracle HEAD $(git -C "$ORACLE" rev-parse HEAD) excerpts"
    echo
    while [ "$#" -gt 0 ]; do
      local path=$1 a=$2 b=$3; shift 3
      echo "===== $path:$a-$b ====="
      nl -ba "$ORACLE/$path" | sed -n "${a},${b}p"
      echo
    done
  } > "$ART/$out"
}
extract_git rust-main-attachment-excerpt.txt rust/apps/dsh-gpui/src/main.rs \
 'native attachment model/upload transport' 1356 1482 \
 'submission handle drop and inline serialization' 1658 1752 \
 'attachment event subscription' 4994 5007 \
 'upload progress/settled event application' 7155 7198 \
 'view sync and projection refusal suppression' 12965 13016 \
 'path intake/upload start/removal/retry' 13047 13278 \
 'submission admission and post-admission clearing' 13364 13523 \
 'InputBarFacts access hardcoding' 18880 18930 \
 'hero external-path drop' 19707 19720 \
 'docked external-path drop' 20241 20255
extract_git rust-input-bar-excerpt.txt rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs \
 'derived input facts and unused can_accept_drop' 220 247 \
 'intake rejection and unused attachment_error_text helper' 295 415
extract_git rust-ui-attachment-excerpt.txt rust/crates/client/ui-attachment/src/units/u146a/view.rs \
 'preview focus open/close' 313 336 \
 'chip retry/refusal rendering branch' 650 713 \
 'chip removal control' 720 763 \
 'lightbox keyboard/focus implementation' 1391 1460
extract_git rust-file-upload-client-excerpt.txt rust/crates/client/file-upload/src/units/u167a/client.rs \
 'upload APIs accept cancellation tokens' 145 209 \
 'remote refusal detail preservation' 363 392
extract_git rust-service-queue-excerpt.txt rust/crates/client/ui-conversation/src/units/u119a/service.rs \
 'implemented but GPUI-unused upload concurrency/cancellation queue' 771 913
extract_git rust-upload-admission-excerpt.txt rust/crates/api/session-controller/src/units/u002/commands.rs \
 'prompt admission and receipt binding' 584 669
extract_git rust-upload-host-excerpt.txt rust/crates/client/file-upload/src/units/u167a/host.rs \
 'agent/session-scoped receipt resolve bind retire' 395 460
extract_oracle oracle-attachment-excerpts.txt \
 packages/client/ui-conversation/src/client/apply.ts 302 311 \
 packages/client/ui-conversation/src/client/apply.ts 498 535 \
 packages/client/ui-conversation/src/client/service.ts 152 174 \
 packages/client/ui-conversation/src/client/service.ts 221 230 \
 packages/client/ui-conversation/src/client/service.ts 285 319 \
 packages/client/ui-conversation/src/client/service.ts 382 459 \
 packages/client/ui-conversation/src/client/service.ts 505 529 \
 packages/client/ui-conversation/src/client/service.ts 597 617 \
 packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 60 66 \
 packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 118 122 \
 packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 247 277 \
 packages/client/ui-conversation/src/client/skeleton/InputBar.tsx 522 529 \
 packages/client/ui-attachment/src/client/ComposerAttachments.tsx 87 120 \
 packages/client/ui-attachment/src/client/ComposerAttachments.tsx 124 165 \
 packages/client/ui-primitives/src/ImageLightbox.tsx 40 72 \
 packages/client/ui-session/src/client/index.ts 155 156 \
 packages/client/ui-session/src/client/index.ts 620 638
cp /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/attachment-picker-chips/seed-settings.json "$ART/seed-settings.json"
