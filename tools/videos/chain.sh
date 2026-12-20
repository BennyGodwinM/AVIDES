#!/bin/bash
# chain.sh c172 f16 bixler v22: record and finish each explainer in turn (needs the env from README.md)
cd "$(dirname "$0")"
for s in "$@"; do
  n=$(node -e "import('./$s-explainer.mjs').then(m=>console.log(m.default.name))")
  node record.mjs $s-explainer.mjs v-$s > /tmp/rec-$s.log 2>&1
  ./finish.sh v-$s $n >> /tmp/rec-$s.log 2>&1
  echo FIN >> /tmp/rec-$s.log
done
