#!/bin/bash
# chain.sh script1 script2 ...: record and finish each walkthrough in turn
cd "$(dirname "$0")"
for s in "$@"; do
  n=$(node -e "import('./$s.mjs').then(m=>console.log(m.default.name))")
  node record.mjs $s.mjs v-$s > /tmp/rec-$s.log 2>&1
  ./finish.sh v-$s $n >> /tmp/rec-$s.log 2>&1
  echo FIN >> /tmp/rec-$s.log
done
