#!/usr/bin/env python3
"""Exact focused comparison used for fleet54-central4e9c to fleet55-central973e."""
import subprocess, hashlib, difflib

old='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
new='973e20525b92dc7cd03d9f693c4dac30531dc9eb'

def show(c,p):
    return subprocess.check_output(['git','show',f'{c}:{p}'],text=True)

def body(text,start_marker,end_marker):
    a=text.index(start_marker)
    b=text.index(end_marker,a)
    return text[a:b]

def compare(label,path,sm,em):
    a=body(show(old,path),sm,em)
    b=body(show(new,path),sm,em)
    print(f'{label}: bytes_equal={a==b} old_sha256={hashlib.sha256(a.encode()).hexdigest()} new_sha256={hashlib.sha256(b.encode()).hexdigest()} old_len={len(a)} new_len={len(b)}')
    if a!=b:
        print(''.join(difflib.unified_diff(a.splitlines(True),b.splitlines(True),fromfile='fleet54',tofile='fleet55'))[:8000])

compare('stop_composer','rust/apps/dsh-gpui/src/main.rs','    fn stop_composer(&mut self, cx: &mut Context<Self>) {','    fn retry_composer_continuation')
compare('session_cancel_publication','rust/crates/api/session-controller/src/units/u003/session.rs','    /// Stop the active turn while preserving pending inbox work.\n    pub async fn cancel','    /// Rename and settle the title projection')
for path in [
    'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs',
    'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
    'rust/crates/client/ui-core/src/states.rs',
    'rust/crates/api/session-controller/src/units/u003/wire.rs',
]:
    a=show(old,path)
    b=show(new,path)
    print(f'whole-file {path}: bytes_equal={a==b} old_sha256={hashlib.sha256(a.encode()).hexdigest()} new_sha256={hashlib.sha256(b.encode()).hexdigest()}')
print('rust/apps exact grep prompt_error/PromptError/promptError at 973e2052: no hits (see static-grep.log)')
for c,label in [(old,'fleet54'),(new,'fleet55')]:
    t=show(c,'rust/apps/dsh-gpui/src/main.rs')
    ix=t.index('            notice: None,\n            toast: None,')
    print(label+' facts fragment:',repr(t[ix:ix+100]))
