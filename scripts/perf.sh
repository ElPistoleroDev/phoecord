#!/usr/bin/env bash
# Is a change clearly slower or heavier? Builds two commits one after the other on this machine and
# compares numbers that hardly depend on it: instructions (callgrind, Linux only), the most memory
# held at once, memory still held after, and the size of the programs. No time is measured.
# Fails when a number is above its limit (scripts/ci/perf_table.py). docs/RUNBOOK.md, 3k.
#
# Usage: scripts/perf.sh [base] [head]
#   base   default: where the branch left origin/main
#   head   default: what is checked out, with uncommitted changes to tracked files
# Environment:
#   PERF_DIR     where the commits are checked out and the results go (default target/perf;
#                its src is a git work tree, "git worktree remove --force target/perf/src" ends it)
#   PERF_ROUNDS  how often each case runs, the smallest number counts (default 1: ten runs of
#                one commit were within 0.3 % of each other)
#   PERF_JOBS    cargo's -j; CARGO_TARGET_DIR is respected
#   PERF_SIZES=0 leaves the three programs, their sizes and the locators out (much less to build)
set -euo pipefail
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$root"

base=$(git rev-parse --verify "${1:-$(git merge-base origin/main HEAD)}^{commit}")
head=${2:-$(git stash create)} # a commit of the uncommitted changes, kept in no list; empty: none
head=$(git rev-parse --verify "${head:-HEAD}^{commit}")
work=${PERF_DIR:-$root/target/perf}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/target}
rounds=${PERF_ROUNDS:-1}
sizes=${PERF_SIZES:-1}

# The release profile without link-time optimisation, which takes most of a release build: both sides
# are built the same way, so the difference still shows. Symbols stay for callgrind.
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_STRIP=none CARGO_PROFILE_RELEASE_DEBUG=0

exe='' lib=lib so=so
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) exe=.exe lib='' so=dll ;;
  Darwin) so=dylib ;;
esac
callgrind=0
if [ "$(uname -s)" = Linux ] && command -v valgrind >/dev/null; then callgrind=1; fi
[ $callgrind = 1 ] || echo "no valgrind: instructions are left out" >&2
python=python3
"$python" -c '' 2>/dev/null || python=python

cases="ready/default ready/all messages/default messages/all rest/default rest/all theme-read theme-match"

mkdir -p "$work"
rm -rf "$work/base" "$work/head" "$work/inputs"
mkdir "$work/base" "$work/head" "$work/inputs"
# One folder for both commits: cargo then compiles only what differs between them.
src=$work/src
[ -e "$src/.git" ] || { git worktree prune; git worktree add --quiet --detach --force "$src" "$base"; }

built=''
compile() { # <cargo's selection>...; `built` is then the bench's program, if it was selected
  built=$(cd "$src" && cargo build --release --locked ${PERF_JOBS:+-j "$PERF_JOBS"} "$@" \
    --message-format=json-render-diagnostics |
    sed -n 's/.*"name":"perf".*"executable":"\([^"]*\)".*/\1/p' | tail -n1)
}

build() { # <base|head> <commit>
  git -C "$src" checkout --quiet --force --detach "$2"
  local out=$work/$1 release=$CARGO_TARGET_DIR/release
  echo "==> building $1 ($(git log -1 --format='%h %s' "$2"))" >&2
  # A commit from before the bench has none of its numbers.
  local bench=() programs=()
  if grep -q '^name = "perf"' "$src/crates/phoecord-proxy/Cargo.toml"; then
    bench=(-p phoecord-proxy --bench perf --features phoecord-proxy/perf-count)
  fi
  if [ "$sizes" = 1 ]; then
    programs=(-p phoecord-cli -p phoecord-loader -p phoecord-installer-gui --lib --bins)
    # Together, so that nothing is compiled twice; but on Windows the loader's library brings an
    # allocator of its own, and a program can have only one.
    if [ -n "$exe" ]; then
      compile "${programs[@]}"
      programs=()
    fi
  fi
  if [ ${#bench[@]} -gt 0 ] || [ ${#programs[@]} -gt 0 ]; then
    compile ${programs[@]+"${programs[@]}"} ${bench[@]+"${bench[@]}"}
  fi
  if [ ${#bench[@]} -gt 0 ]; then cp "${built//\\\\//}" "$out/perf$exe"; fi
  [ "$sizes" = 1 ] || return 0
  local file
  for file in "phoecord$exe" "${lib}phoecord_loader.$so" "phoecord-installer$exe"; do
    cp "$release/$file" "$out/$file"
    cp "$release/$file" "$out/stripped"
    strip "$out/stripped"
    echo "$file size $(wc -c < "$out/stripped")" >> "$out/numbers"
    rm "$out/stripped"
  done
}

counted() { # <file for the count> <toggle or empty> <command>...
  local file=$1 toggle=$2
  shift 2
  valgrind --tool=callgrind --callgrind-out-file="$file" --log-file="$file.log" \
    ${toggle:+--collect-atstart=no --toggle-collect="$toggle"} "$@"
}

run() { # <base|head> <round>
  local out=$work/$1 case name
  cd "$out"
  if [ -e "perf$exe" ]; then
    for case in $cases; do
      name=${case//\//-}.$2
      if [ $callgrind = 1 ]; then
        counted "$name.callgrind" phoecord_perf_measured "./perf$exe" "$case" "$work/inputs" > "$name.txt"
        echo "$case instructions $(sed -n 's/^totals: //p' "$name.callgrind")" >> "$name.txt"
      else
        "./perf$exe" "$case" "$work/inputs" > "$name.txt"
      fi
    done
    # 60 000 messages: once, and not under valgrind, which would take a quarter of an hour.
    if [ "$2" = 1 ]; then
      for case in session/default session/all; do "./perf$exe" "$case" "$work/inputs"; done > "session.$2.txt"
    fi
  fi
  # The locators on a program that is not Discord: reading and indexing the file and the searches
  # that find nothing. They miss, so `sigs` ends with an error.
  if [ $callgrind = 1 ] && [ "$sizes" = 1 ]; then
    counted sigs.callgrind '' "$out/phoecord" sigs "$work/inputs/program" > sigs.log || [ $? = 1 ]
    echo "locators instructions $(sed -n 's/^totals: //p' sigs.callgrind)" > "sigs.$2.txt"
  fi
}

build base "$base"
# What the cases read is the base's for both.
cp "$src/themes/midnight.toml" "$work/inputs/theme.toml"
cp "$src/crates/phoecord-loader/src/theme/midnight/element-paths.txt" "$work/inputs/"
# Rust's own library: code and strings of the kind Discord has, small enough for callgrind.
[ $callgrind = 0 ] || cp "$(rustc --print target-libdir)"/libstd-*.so "$work/inputs/program"
build head "$head"

echo "==> measuring" >&2
for round in $(seq "$rounds"); do
  # Both sides at once: nothing here depends on how busy the machine is.
  run base "$round" & one=$!
  run head "$round" & two=$!
  wait $one
  wait $two
done
for side in base head; do
  cat "$work/$side"/*.[0-9]*.txt >> "$work/$side/numbers" 2>/dev/null || true
done
"$python" -I "$root/scripts/ci/perf_table.py" "$work/base/numbers" "$work/head/numbers"
