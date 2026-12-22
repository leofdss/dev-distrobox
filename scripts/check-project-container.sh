#!/usr/bin/env bash
# Simulated integration checks; never calls a host container engine.
set -euo pipefail
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
timeout 600 cargo build --manifest-path "$repo/Cargo.toml" --offline --locked --target-dir "$repo/target" </dev/null
binary="$repo/target/debug/devdistrobox"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work/home" FAKE_STATE="$work/state"
mkdir -p "$HOME" "$FAKE_STATE" "$work/bin"
cat > "$work/bin/distrobox" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  list)
    printf 'ID | NAME | STATUS | IMAGE\n'
    for container in "$FAKE_STATE"/*.container; do
      [[ -e "$container" ]] || continue
      name=${container##*/}
      printf 'fake | %s | Up | alpine\n' "${name%.container}"
    done ;;
  assemble)
    name=${!#}
    if [[ " $* " == *' --dry-run '* ]]; then
      [[ ! -e "$FAKE_STATE/invalid" ]]
    else
      printf 'create\n' >> "$FAKE_STATE/creates"
      [[ ! -e "$FAKE_STATE/fail" ]] || exit 9
      if [[ -e "$FAKE_STATE/interrupt" ]]; then
        kill -TERM "$PPID"
        exit 1
      fi
      touch "$FAKE_STATE/$name.container"
    fi ;;
  enter)
    [[ $# -ge 3 && "$2" == --name ]]
    [[ -f "$FAKE_STATE/$3.container" ]]
    if [[ "$3" == project ]]; then [[ $# == 3 ]]; fi
    printf '%s\n' "$3" >> "$FAKE_STATE/entries"
    shift 3
    if (( $# )); then
      [[ "$1" == -- ]]
      shift
      exec "$@"
    fi ;;
  *) exit 99 ;;
esac
FAKE
chmod +x "$work/bin/distrobox"
export PATH="$work/bin:$PATH"
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
project() {
  mkdir -p "$work/$1"
  cd "$work/$1"
  printf '[%s]\nimage=alpine\n' "${PWD##*/}" > distrobox.ini
}
reject() {
  if "$binary" > "$work/out" 2> "$work/err"; then fail 'expected refusal'; fi
}
owner() { printf '%s/.config/devdistrobox/projects/%s.owner' "$HOME" "$1"; }
project one/project
"$binary"
[[ -f "$FAKE_STATE/project.container" ]] || fail creation
printf 'project\n' > "$work/expected"
cmp "$work/expected" "$FAKE_STATE/entries"
cmp -s "$(owner project)" <(printf %s "$PWD") || fail ownership
rm distrobox.ini
"$binary"
[[ $(wc -l < "$FAKE_STATE/creates") == 1 ]] || fail reuse
printf 'project\nproject\n' > "$work/expected"
cmp "$work/expected" "$FAKE_STATE/entries"
project two/project
reject
grep -q 'different project directory' "$work/err" || fail conflict
project missing
rm distrobox.ini
reject
[[ ! -e "$(owner missing)" ]] || fail 'missing manifest claimed'
project invalid
printf '[wrong]\nimage=alpine\n' > distrobox.ini
reject
[[ ! -e "$(owner invalid)" ]] || fail 'invalid manifest claimed'
project dryrun
touch "$FAKE_STATE/invalid"
reject
[[ ! -e "$(owner dryrun)" ]] || fail 'failed dry run claimed'
rm "$FAKE_STATE/invalid"
for mode in fail interrupt; do
  project "$mode"
  touch "$FAKE_STATE/$mode"
  reject
  [[ -f "$(owner "$mode")" ]] || fail 'retry claim missing'
  rm "$FAKE_STATE/$mode"
  "$binary"
  [[ -f "$FAKE_STATE/$mode.container" ]] || fail retry
done
project external
touch "$FAKE_STATE/external.container"
reject
[[ ! -e "$(owner external)" ]] || fail 'external container adopted'
project forwarding
printf 'input\0\377\n' > "$work/input"
set +e
"$binary" -- bash -c 'printf "%s\0" "$@"; cat; printf "distinct stderr\n" >&2; exit 37' _ 'two words' '' $'\xff' < "$work/input" > "$work/out" 2> "$work/err"
status=$?
set -e
[[ "$status" == 37 ]] || fail 'exit status'
{ printf '%s\0' 'two words' '' $'\xff'; cat "$work/input"; } > "$work/expected"
cmp "$work/expected" "$work/out"
printf 'distinct stderr\n' > "$work/expected"
cmp "$work/expected" "$work/err"
printf 'Simulated project container checks passed.\n'
