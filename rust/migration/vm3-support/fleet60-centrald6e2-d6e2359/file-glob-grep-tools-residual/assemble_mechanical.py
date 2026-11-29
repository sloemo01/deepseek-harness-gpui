#!/usr/bin/env python3
import json, subprocess
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-glob-grep-tools-residual')
oracle=json.loads((ART/'oracle-probe-output.json').read_text())
rust=json.loads((ART/'rust-static-model-output.json').read_text())
C='d6e23593aa48c69ef4e823a842eaddb61d2ad200'; O='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
blob=subprocess.check_output(['git','-C','/Users/devin/repos/deepseek-harness-gpui','rev-parse',f'{C}:rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs'],text=True).strip()
def cmp(name,input_value,oracle_value,candidate_value,oracle_refs,candidate_refs):
 return {'input':input_value,'oracle':oracle_value,'candidate_static_model':candidate_value,'equal':oracle_value==candidate_value,'oracle_refs':oracle_refs,'candidate_refs':candidate_refs}
comparisons={
 'over_cap_sample_order':cmp('over_cap_sample_order',['a/1','a/2','a/3','b/1'],oracle['sample_skewed_oracle'],rust['sample_skewed_rust_static_model'],['packages/fs/tool-fs-search/src/glob.ts:185-216'],['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242']),
 'unicode_literal_directory_argv':cmp('unicode_literal_directory_argv','é/*.ts',oracle['glob_unicode_command_oracle'],rust['glob_unicode_command_rust_static_model'],['packages/fs/tool-fs-search/src/glob.ts:93-103'],['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:109-125']),
 'grep_scalar_record':cmp('grep_scalar_record','42\\n',oracle['grep_scalar_record_oracle'],rust['grep_scalar_record_rust_static_model'],['packages/fs/tool-fs-search/src/grep.ts:136-153'],['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:435-456']),
 'grep_fractional_line_number':cmp('grep_fractional_line_number',1.5,oracle['grep_fractional_line_oracle'],rust['grep_fractional_line_rust_static_model'],['packages/fs/tool-fs-search/src/grep.ts:152-156'],['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:447-456']),
 'grep_negative_line_number':cmp('grep_negative_line_number',-2,oracle['grep_negative_line_oracle'],rust['grep_negative_line_rust_static_model'],['packages/fs/tool-fs-search/src/grep.ts:152-156'],['rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:447-456']),
}
out={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':C,'oracle_commit':O,'comparisons':comparisons,'all_equal':all(v['equal'] for v in comparisons.values()),'note':f'candidate values are exact small-scale transcriptions of u110a blob {blob}, byte-identical to fleet58; oracle values were executed from oracle source with tsx at commit {O}'}
(ART/'mechanical-comparison.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'all_equal':out['all_equal'],'mismatches':[k for k,v in comparisons.items() if not v['equal']]},indent=2))
