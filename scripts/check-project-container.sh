#!/usr/bin/env bash
# Simulated integration checks; never calls a host container engine.
set -euo pipefail
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
timeout 600 cargo build --manifest-path "$repo/Cargo.toml" --offline --locked --target-dir "$repo/target" </dev/null
binary="$repo/target/debug/devdistrobox"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work/home" FAKE_STATE="$work/state" DBX_CONTAINER_MANAGER=podman
mkdir -p "$HOME" "$FAKE_STATE" "$work/bin"
cat > "$work/bin/distrobox" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  create)
    [[ "$2" == --dry-run && "$3" == --yes ]]
    printf '%s create \n--name probe\n' "${DBX_CONTAINER_MANAGER:-podman}" ;;
  list)
    printf 'ID | NAME | STATUS | IMAGE\n'
    [[ ${DBX_CONTAINER_MANAGER:-podman} == podman ]] || exit 0
    for container in "$FAKE_STATE"/*.container; do
      [[ -e "$container" ]] || continue
      name=${container##*/}
      status=$(cat "$container")
      printf 'fake | %s | %s | alpine\n' "${name%.container}" "${status:-Up}"
    done ;;
  assemble)
    name=${!#}
    dry_run=false
    if [[ " $* " == *' --dry-run '* ]]; then dry_run=true; fi
    while [[ "$1" != --file ]]; do shift; done
    if [[ "$2" == /dev/stdin ]]; then
      rollback_manifest=$(cat)
      rollback_image=$(awk -F= '$1 == "image" { print $2 }' <<< "$rollback_manifest")
      [[ "$rollback_image" == "sha256:$(printf '%064d' 1)" ]]
      [[ "$rollback_manifest" == *'home=/test-home'* ]]
    fi
    if "$dry_run"; then
      [[ ! -e "$FAKE_STATE/invalid" ]]
      if [[ -n ${rollback_image:-} ]]; then
        if [[ -e "$FAKE_STATE/wrong-plan-image" ]]; then rollback_image=alpine; fi
        printf ' - Creating %s...\npodman create \n--name "%s"\n%s\n' "$name" "$name" "$rollback_image"
      else
        image=alpine
        if [[ "$name" == duplicate-image && $(grep -c '^image=' "$2") == 2 ]]; then
          image='alpine¤ubuntu'
        fi
        printf ' - Creating %s...\npodman create \n--name "%s"\n--entrypoint /usr/bin/entrypoint\n%s\n' "$name" "$name" "$image"
      fi
    else
      printf 'create\n' >> "$FAKE_STATE/creates"
      [[ ! -e "$FAKE_STATE/fail" ]] || exit 9
      if [[ -e "$FAKE_STATE/interrupt" ]]; then
        kill -TERM "$PPID"
        exit 1
      fi
      if [[ "$name" == forwarding ]]; then printf 'Creating project container\n'; fi
      printf 'Created\n' > "$FAKE_STATE/$name.container"
      if [[ -n ${rollback_image:-} ]]; then
        printf '%s\n' "$rollback_image" > "$FAKE_STATE/$name.image"
      fi
    fi ;;
  stop)
    [[ $# == 3 && "$2" == --yes ]]
    printf '%s\n' "$3" >> "$FAKE_STATE/stops"
    [[ ! -e "$FAKE_STATE/stop-fail" ]] || exit 9
    [[ -e "$FAKE_STATE/stop-noop" ]] || printf 'Exited\n' > "$FAKE_STATE/$3.container" ;;
  rm)
    [[ $# == 3 && "$2" == --force ]]
    printf '%s\n' "$3" >> "$FAKE_STATE/removes"
    [[ ! -e "$FAKE_STATE/rm-fail" ]] || exit 9
    [[ -e "$FAKE_STATE/rm-noop" ]] || rm -f "$FAKE_STATE/$3.container" ;;
  enter)
    [[ $# -ge 3 && "$2" == --name ]]
    [[ -f "$FAKE_STATE/$3.container" ]]
    if [[ "$3" == project ]]; then [[ $# == 3 ]]; fi
    if (( $# > 3 )); then [[ "$4" == -- ]]; fi
    printf 'Up\n' > "$FAKE_STATE/$3.container"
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
help=$("$binary" --help)
[[ "$help" == *'Usage: box [command]'* && "$help" == *'List the project snapshot keys.'* ]] || fail 'help command reference'
project one/project
"$binary"
[[ -f "$FAKE_STATE/project.container" ]] || fail creation
printf 'project\n' > "$work/expected"
cmp "$work/expected" "$FAKE_STATE/entries"
cmp -s "$(owner project)" <(printf '%s\0podman' "$PWD") || fail ownership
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
printf 'Creating project container\ndistinct stderr\n' > "$work/expected"
cmp "$work/expected" "$work/err"
# Lifecycle operations must never enter a container.
cp "$FAKE_STATE/entries" "$work/entries-before"
refuse_command() {
  if "$binary" "$@" > "$work/out" 2> "$work/err"; then fail "expected refusal: $*"; fi
}
mutations() {
  for marker in creates stops removes; do
    if [[ -e "$FAKE_STATE/$marker" ]]; then wc -l < "$FAKE_STATE/$marker"; else printf '0\n'; fi
  done
}
project lifecycle
"$binary" stop
"$binary" rm
[[ ! -e "$(owner lifecycle)" ]] || fail 'missing rm claimed'
"$binary" rebuild
[[ -f "$FAKE_STATE/lifecycle.container" ]] || fail 'missing rebuild creation'
[[ -f "$(owner lifecycle)" ]] || fail 'rebuild ownership'
printf 'Up 3 seconds\n' > "$FAKE_STATE/lifecycle.container"
"$binary" stop
[[ $(cat "$FAKE_STATE/lifecycle.container") == Exited ]] || fail 'stop state'
for state in 'Exited (0) 2 seconds ago' Created; do
  printf '%s\n' "$state" > "$FAKE_STATE/lifecycle.container"
  before=$(mutations)
  "$binary" stop
  [[ $(mutations) == "$before" ]] || fail 'stopped stop mutated'
done
printf 'Up 3 seconds\n' > "$FAKE_STATE/lifecycle.container"
touch "$FAKE_STATE/stop-fail"
refuse_command stop
rm "$FAKE_STATE/stop-fail"
[[ -f "$(owner lifecycle)" ]] || fail 'stop failure released claim'
touch "$FAKE_STATE/stop-noop"
refuse_command stop
rm "$FAKE_STATE/stop-noop"
[[ -f "$(owner lifecycle)" ]] || fail 'stop postcondition released claim'
touch "$FAKE_STATE/rm-fail"
refuse_command rm
rm "$FAKE_STATE/rm-fail"
[[ -f "$(owner lifecycle)" ]] || fail 'rm failure released claim'
touch "$FAKE_STATE/rm-noop"
refuse_command rm
rm "$FAKE_STATE/rm-noop"
[[ -f "$(owner lifecycle)" ]] || fail 'rm postcondition released claim'
# Manifest validation must precede destruction.
cp distrobox.ini "$work/valid.ini"
printf '[wrong]\nimage=alpine\n' > distrobox.ini
before=$(mutations)
refuse_command rebuild
[[ $(mutations) == "$before" ]] || fail 'invalid rebuild mutated'
cp "$work/valid.ini" distrobox.ini
touch "$FAKE_STATE/invalid"
refuse_command rebuild
rm "$FAKE_STATE/invalid"
[[ $(mutations) == "$before" ]] || fail 'invalid dry-run rebuild mutated'
touch "$FAKE_STATE/fail"
refuse_command rebuild
rm "$FAKE_STATE/fail"
[[ -f "$(owner lifecycle)" ]] || fail 'rebuild failure released claim'
"$binary" rebuild
[[ -f "$FAKE_STATE/lifecycle.container" ]] || fail 'rebuild retry'
[[ $(cat "$FAKE_STATE/lifecycle.container") == Created ]] || fail 'replacement running'
"$binary" rm
[[ ! -e "$FAKE_STATE/lifecycle.container" && ! -e "$(owner lifecycle)" ]] || fail 'rm cleanup'
"$binary" rebuild
rm "$FAKE_STATE/lifecycle.container"
"$binary" rm
[[ ! -e "$(owner lifecycle)" ]] || fail 'stale claim retained'
project strangers/shared
touch "$FAKE_STATE/shared.container"
for command in stop rm rebuild; do
  before=$(mutations)
  refuse_command "$command"
  [[ $(mutations) == "$before" ]] || fail 'unclaimed mutation'
done
rm "$FAKE_STATE/shared.container"
"$binary" rebuild
project other/shared
for command in stop rm rebuild; do
  before=$(mutations)
  refuse_command "$command"
  [[ $(mutations) == "$before" ]] || fail 'foreign project mutation'
done
cmp "$work/entries-before" "$FAKE_STATE/entries" || fail 'lifecycle entered container'

project engine-switch
"$binary" rebuild
cp "$(owner engine-switch)" "$work/engine-owner"
DBX_CONTAINER_MANAGER=docker refuse_command rm
cmp "$(owner engine-switch)" "$work/engine-owner" || fail 'foreign engine changed the claim'
[[ -f "$FAKE_STATE/engine-switch.container" ]] || fail 'foreign engine removed the container'
"$binary" rm
[[ ! -e "$(owner engine-switch)" ]] || fail 'original engine could not release its claim'

project legacy-claim
printf %s "$PWD" > "$(owner legacy-claim)"
touch "$FAKE_STATE/legacy-claim.container"
DBX_CONTAINER_MANAGER=docker refuse_command rm
cmp "$(owner legacy-claim)" <(printf %s "$PWD") || fail 'foreign engine changed a legacy claim'
"$binary" stop
cmp "$(owner legacy-claim)" <(printf '%s\0podman' "$PWD") || fail 'legacy claim was not migrated'
"$binary" rm
[[ ! -e "$(owner legacy-claim)" ]] || fail 'migrated claim could not be released'

project duplicate-image
"$binary" rebuild
printf 'image=ubuntu\n' >> distrobox.ini
before=$(mutations)
refuse_command rebuild
[[ $(mutations) == "$before" ]] || fail 'rebuild with duplicate image mutated'
[[ -f "$FAKE_STATE/duplicate-image.container" ]] || fail 'rebuild with duplicate image removed the container'

installer_home="$work/installer-home"
mkdir -p "$installer_home/.local/bin"
printf 'existing command\n' > "$installer_home/.local/bin/box"
if HOME="$installer_home" "$repo/scripts/install.sh" "$binary" > "$work/out" 2> "$work/err"; then
  fail 'installer replaced an existing command'
fi
[[ ! -L "$installer_home/.local/bin/box" && $(cat "$installer_home/.local/bin/box") == 'existing command' ]] || fail 'installer changed the existing command'
[[ ! -e "$installer_home/.local/bin/devdistrobox" ]] || fail 'conflicting install changed the binary'
rm "$installer_home/.local/bin/box"
ln -s missing-command "$installer_home/.local/bin/box"
if HOME="$installer_home" "$repo/scripts/install.sh" "$binary" > "$work/out" 2> "$work/err"; then
  fail 'installer replaced an existing dangling symlink'
fi
[[ $(readlink "$installer_home/.local/bin/box") == missing-command ]] || fail 'installer changed the dangling symlink'
rm "$installer_home/.local/bin/box"
HOME="$installer_home" "$repo/scripts/install.sh" "$binary"
HOME="$installer_home" "$repo/scripts/install.sh" "$binary"
cmp "$binary" "$installer_home/.local/bin/devdistrobox"
[[ $(readlink "$installer_home/.local/bin/box") == devdistrobox ]] || fail 'installer alias target'

cat > "$work/bin/podman" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
key=$(printf '%064d' 1)
case "$1 $2" in
  'container commit')
    [[ "$3" == --pause=true && "$4" == --change && "$6" == snapshots ]]
    printf '%s\n' "${5#LABEL }" > "$FAKE_STATE/snapshot-label"
    printf 'sha256:%s\n' "$key" ;;
  'image list')
    [[ "$3" == --all && "$4" == --no-trunc && "$5" == --filter ]]
    if [[ -f "$FAKE_STATE/snapshot-label" && "$6" == "label=$(cat "$FAKE_STATE/snapshot-label")" ]]; then
      printf '%s\n' "$key"
    fi ;;
  'image inspect')
    [[ "$3" == --format && "$5" == "sha256:$key" ]]
    [[ -f "$FAKE_STATE/snapshot-label" && ! -e "$FAKE_STATE/image-missing" ]]
    label=$(cat "$FAKE_STATE/snapshot-label")
    printf 'sha256:%s %s\n' "$key" "${label#*=}" ;;
  'container inspect')
    [[ "$3" == --format && "$5" == snapshots ]]
    cat "$FAKE_STATE/$5.image" ;;
  *) exit 9 ;;
esac
FAKE
chmod +x "$work/bin/podman"
project snapshots
refuse_command snapshot
"$binary" rebuild
key=$("$binary" snapshot)
[[ "$key" == "$(printf '%064d' 1)" ]] || fail 'snapshot key'
listed=$("$binary" snapshot list)
[[ "$listed" == "$key" ]] || fail 'snapshot list'
project elsewhere/snapshots
refuse_command snapshot
listed=$("$binary" snapshot list)
[[ -z "$listed" ]] || fail 'foreign snapshot listed'
project snapshots
"$binary" rm
listed=$("$binary" snapshot list)
[[ "$listed" == "$key" ]] || fail 'snapshot lost after container removal'
printf '[snapshots]\nimage=alpine\nhome=/test-home\npull=true\n' > distrobox.ini
cp distrobox.ini "$work/original.ini"
"$binary" rebuild
before=$(mutations)
refuse_command rollback short
[[ $(mutations) == "$before" ]] || fail 'invalid key mutated container'
touch "$FAKE_STATE/image-missing"
refuse_command rollback "$key"
rm "$FAKE_STATE/image-missing"
[[ $(mutations) == "$before" ]] || fail 'missing snapshot mutated container'
touch "$FAKE_STATE/invalid"
refuse_command rollback "$key"
rm "$FAKE_STATE/invalid"
[[ $(mutations) == "$before" ]] || fail 'invalid rollback dry run mutated container'
touch "$FAKE_STATE/wrong-plan-image"
refuse_command rollback "$key"
rm "$FAKE_STATE/wrong-plan-image"
[[ $(mutations) == "$before" ]] || fail 'rollback plan with different image mutated container'
"$binary" rm
project elsewhere/snapshots
before=$(mutations)
refuse_command rollback "$key"
[[ $(mutations) == "$before" ]] || fail 'foreign snapshot mutated container'
cd "$work/snapshots"
"$binary" rebuild
touch "$FAKE_STATE/fail"
refuse_command rollback "$key"
rm "$FAKE_STATE/fail"
[[ ! -f "$FAKE_STATE/snapshots.container" ]] || fail 'failed rollback left original container'
[[ -f "$(owner snapshots)" ]] || fail 'failed rollback released claim'
[[ $(cat "$work/err") == *"box rollback $key"* ]] || fail 'missing rollback recovery command'
"$binary" rollback "$key"
[[ $(cat "$FAKE_STATE/snapshots.image") == "sha256:$key" ]] || fail 'rollback used the wrong image'
cmp "$work/original.ini" distrobox.ini || fail 'rollback changed project manifest'
cmp "$work/entries-before" "$FAKE_STATE/entries" || fail 'rollback entered container'

cat > "$work/bin/code" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
if [[ "$1" == --version ]]; then
  [[ ! -e "$FAKE_STATE/code-version-failed" ]]
  exit
fi
[[ "$1" == --user-data-dir && -d "$2/User" ]]
shift 2
case "$1" in
  --list-extensions)
    if [[ -f "$FAKE_STATE/code-extension" ]]; then cat "$FAKE_STATE/code-extension"; fi ;;
  --install-extension)
    [[ "$2" == ms-vscode-remote.remote-containers ]]
    printf '%s\n' "$2" > "$FAKE_STATE/code-extension" ;;
  --folder-uri)
    [[ ! -e "$FAKE_STATE/code-launch-failed" ]]
    printf '%s\n' "$2" >> "$FAKE_STATE/code-folders" ;;
  *) exit 9 ;;
esac
FAKE
chmod +x "$work/bin/code"
project 'path with spaces/with-code'
"$binary" code
[[ -f "$FAKE_STATE/with-code.container" ]] || fail 'code did not create the project box'
[[ -s "$FAKE_STATE/code-extension" ]] || fail 'missing Dev Containers extension'
[[ $(cat "$FAKE_STATE/code-folders") == vscode-remote://attached-container+*'/path%20with%20spaces/with-code' ]] || fail 'incorrect remote folder URI'
profile="$HOME/.config/devdistrobox/vscode/native-podman"
named="$profile/User/globalStorage/ms-vscode-remote.remote-containers/nameConfigs/with-code.json"
grep -Fq "\"remoteUser\": \"$(id -un)\"" "$named" || fail 'wrong VS Code remote user'
printf '{"remoteUser":"%s","forwardPorts":[8080]}\n' "$(id -un)" > "$named"
rm distrobox.ini
before=$(mutations)
"$binary" code
[[ $(mutations) == "$before" ]] || fail 'code did not reuse container'
grep -Fq '"forwardPorts":[8080]' "$named" || fail 'code overwrote an existing connection setting'
project other/with-code
refuse_command code
[[ $(wc -l < "$FAKE_STATE/code-folders") == 2 ]] || fail 'code accepted a foreign container'
cd "$work/path with spaces/with-code"
touch "$FAKE_STATE/code-launch-failed"
refuse_command code
rm "$FAKE_STATE/code-launch-failed"
grep -q 'opening the project in VS Code failed' "$work/err" || fail 'missing VS Code launch error'
touch "$FAKE_STATE/code-version-failed"
refuse_command code
rm "$FAKE_STATE/code-version-failed"
grep -q 'code --version failed' "$work/err" || fail 'broken native VS Code was ignored'

# Restrict PATH so Flatpak is the only editor candidate, even on a host with code.
mkdir "$work/flatpak-bin"
for executable in bash cat id sh; do
  ln -s "$(command -v "$executable")" "$work/flatpak-bin/$executable"
done
ln -s "$work/bin/distrobox" "$work/flatpak-bin/distrobox"
cp "$work/bin/code" "$FAKE_STATE/flatpak-code"
cat > "$work/flatpak-bin/flatpak" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
[[ "$2" == com.visualstudio.code ]]
case "$1" in
  info) [[ ! -e "$FAKE_STATE/flatpak-missing" ]] ;;
  run) shift 2; exec "$FAKE_STATE/flatpak-code" "$@" ;;
  *) exit 9 ;;
esac
FAKE
chmod +x "$work/flatpak-bin/flatpak"
PATH="$work/flatpak-bin" "$binary" code
wrapper="$HOME/.config/devdistrobox/vscode/flatpak-podman/container-engine"
[[ -x "$wrapper" ]] || fail 'missing Flatpak engine wrapper'
grep -Fq 'flatpak-spawn --host podman' "$wrapper" || fail 'wrong Flatpak engine'
[[ $(wc -l < "$FAKE_STATE/code-folders") == 3 ]] || fail 'Flatpak did not open project'
touch "$FAKE_STATE/flatpak-missing"
PATH="$work/flatpak-bin" refuse_command code
grep -q 'VS Code is unavailable' "$work/err" || fail 'missing editor diagnostic'
printf 'Simulated project container checks passed.\n'
