#!/bin/bash
# install_lazy_probe.sh <home> [remove]: add or remove the dsh-probe-lazy test row.
P="$1/profile/home/profiles/desktop"
if [ "$2" = remove ]; then
  cp /tmp/cordis.patch.yml.bak "$P/cordis.patch.yml"
  rm -rf "$P/node_modules/dsh-probe-lazy" /tmp/dsh-probe-lazy-imported /tmp/dsh-probe-lazy-called
  exit 0
fi
[ -f /tmp/cordis.patch.yml.bak ] || cp "$P/cordis.patch.yml" /tmp/cordis.patch.yml.bak
mkdir -p "$P/node_modules/dsh-probe-lazy"
cat > "$P/node_modules/dsh-probe-lazy/package.json" <<'EOF'
{"name":"dsh-probe-lazy","version":"1.0.0","type":"module","main":"index.js"}
EOF
cat > "$P/node_modules/dsh-probe-lazy/index.js" <<'EOF'
import { appendFileSync } from 'node:fs';
appendFileSync('/tmp/dsh-probe-lazy-imported', `${Date.now()}\n`);
export const name = 'dsh-probe-lazy';
export const inject = ['tools'];
export function apply(ctx) {
  ctx.tools.register({
    name: 'probe_lazy_echo',
    description: 'Test tool: echoes the given text back, prefixed with "echo:".',
    parameters: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] },
    output: {
      schema: { type: 'object', properties: { echoed: { type: 'string' } }, required: ['echoed'] },
      render: (args, value) => [{ type: 'text', text: value.echoed }],
    },
    async execute(args) {
      appendFileSync('/tmp/dsh-probe-lazy-called', `${args.text}\n`);
      return { echoed: `echo:${args.text}` };
    },
  });
}
EOF
cp /tmp/cordis.patch.yml.bak "$P/cordis.patch.yml"
printf "\n- insert:\n    - id: probe-lazy\n      name: dsh-probe-lazy\n" >> "$P/cordis.patch.yml"
rm -f /tmp/dsh-probe-lazy-imported /tmp/dsh-probe-lazy-called
