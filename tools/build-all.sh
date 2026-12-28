#!/bin/bash
# build-all.sh: builds everything that is on MacBash's disk, for PowerPC, parts side by side. What it needs is downloaded by
# tools/fetch-tools.sh, or in the folders beside this one (tools/env.sh). A part that fails shows the end of its log; the logs are in target/log.
. "$(dirname "$0")/env.sh"
L=$ROOT/target/log; mkdir -p "$L"
part() { # NAME COMMAND...
  local name=$1 start=$SECONDS; shift
  if "$@" > "$L/$name.log" 2>&1; then echo "$name: $((SECONDS - start)) s"; else echo "$name: FAILED"; tail -40 "$L/$name.log"; return 1; fi
}
part prepare "$ROOT/tools/prepare.sh" || exit 1
(part https "$ROOT/tools/build-https.sh" && part curl "$ROOT/tools/build-ports.sh" curl && part git "$ROOT/tools/build-git.sh") & a=$!
part programs "$ROOT/tools/build.sh" & b=$!
part ports "$ROOT/tools/build-ports.sh" awk make gzip patch nano bzip2 xz less file vi & c=$!
bad=0; for p in $a $b $c; do wait "$p" || bad=1; done
exit $bad
