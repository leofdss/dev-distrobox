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
    printf 'probe\n' >> "$FAKE_STATE/probes"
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
    elif [[ ! -r "$2" ]]; then
      printf 'Distrobox could not read the manifest\n' >&2
      exit 17
    elif ! grep -Fxq "[$name]" "$2"; then
      exit 0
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
help=$("$binary" --help)
[[ "$help" == *'Usage: box [--backend distrobox|toolbx] [command]'* && "$help" == *'List the project snapshot keys.'* ]] || fail 'help command reference'

# A container created directly with Distrobox is accessible by name.
project external
touch "$FAKE_STATE/external.container"
rm distrobox.ini
"$binary" -- true
[[ $(cat "$FAKE_STATE/external.container") == Up ]] || fail 'external container was not entered'
[[ ! -e "$HOME/.config/devdistrobox/projects" ]] || fail 'container registry created'
[[ ! -e "$FAKE_STATE/probes" ]] || fail 'container entry probed the engine'
rm "$FAKE_STATE/external.container" "$FAKE_STATE/entries"

project one/project
"$binary"
[[ -f "$FAKE_STATE/project.container" ]] || fail creation
printf 'project\n' > "$work/expected"
cmp "$work/expected" "$FAKE_STATE/entries"
[[ ! -e "$HOME/.config/devdistrobox/projects" ]] || fail 'creation wrote a registry'
rm distrobox.ini
"$binary"
[[ $(wc -l < "$FAKE_STATE/creates") == 1 ]] || fail reuse
printf 'project\nproject\n' > "$work/expected"
cmp "$work/expected" "$FAKE_STATE/entries"
project two/project
mkdir -p "$HOME/.config/devdistrobox/projects"
legacy_owner="$HOME/.config/devdistrobox/projects/project.owner"
printf '%s\0podman' "$work/one/project" > "$legacy_owner"
"$binary"
[[ $(wc -l < "$FAKE_STATE/creates") == 1 ]] || fail 'same name did not reuse container'
cmp "$legacy_owner" <(printf '%s\0podman' "$work/one/project") || fail 'old registry was modified'
project missing
rm distrobox.ini
status=0
"$binary" > "$work/out" 2> "$work/err" || status=$?
[[ "$status" == 17 ]] || fail 'manifest failure status was not forwarded'
cmp "$work/err" <(printf 'Distrobox could not read the manifest\n') || fail 'manifest failure message was changed'
project invalid
printf '[wrong]\nimage=alpine\n' > distrobox.ini
reject
for mode in fail interrupt; do
  project "$mode"
  touch "$FAKE_STATE/$mode"
  reject
  rm "$FAKE_STATE/$mode"
  "$binary"
  [[ -f "$FAKE_STATE/$mode.container" ]] || fail retry
done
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
"$binary" rebuild
[[ -f "$FAKE_STATE/lifecycle.container" ]] || fail 'missing rebuild creation'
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
[[ $(cat "$FAKE_STATE/lifecycle.container") == 'Up 3 seconds' ]] || fail 'failed stop changed container state'
touch "$FAKE_STATE/stop-noop"
refuse_command stop
rm "$FAKE_STATE/stop-noop"
touch "$FAKE_STATE/rm-fail"
refuse_command rm
rm "$FAKE_STATE/rm-fail"
[[ -f "$FAKE_STATE/lifecycle.container" ]] || fail 'failed removal removed container'
touch "$FAKE_STATE/rm-noop"
refuse_command rm
rm "$FAKE_STATE/rm-noop"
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
"$binary" rebuild
[[ -f "$FAKE_STATE/lifecycle.container" ]] || fail 'rebuild retry'
[[ $(cat "$FAKE_STATE/lifecycle.container") == Created ]] || fail 'replacement running'
"$binary" rm
[[ ! -e "$FAKE_STATE/lifecycle.container" ]] || fail 'rm cleanup'
"$binary" rebuild
rm "$FAKE_STATE/lifecycle.container"
"$binary" rm
project strangers/shared
printf 'Up\n' > "$FAKE_STATE/shared.container"
"$binary" stop
[[ $(cat "$FAKE_STATE/shared.container") == Exited ]] || fail 'stop did not target existing Distrobox'
"$binary" rebuild
[[ $(cat "$FAKE_STATE/shared.container") == Created ]] || fail 'rebuild did not replace existing Distrobox'
"$binary" rm
[[ ! -e "$FAKE_STATE/shared.container" ]] || fail 'rm did not target existing Distrobox'
cmp "$work/entries-before" "$FAKE_STATE/entries" || fail 'lifecycle entered container'

project engine-switch
"$binary" rebuild
DBX_CONTAINER_MANAGER=docker "$binary" rm
[[ -f "$FAKE_STATE/engine-switch.container" ]] || fail 'rm on Docker affected the Podman container'
"$binary" rm
[[ ! -e "$FAKE_STATE/engine-switch.container" ]] || fail 'Podman could not remove its container'
[[ ! -e "$FAKE_STATE/probes" ]] || fail 'container lifecycle probed the engine'
[[ $(ls "$HOME/.config/devdistrobox/projects") == project.owner ]] || fail 'lifecycle wrote a registry entry'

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
    shift 2
    if [[ "$1" == --pause=true ]]; then
      printf 'Flag --pause has been deprecated, and enabled by default.\n'
      shift
    fi
    [[ $# == 3 && "$1" == --change && "$3" == snapshots ]]
    printf '%s\n' "${2#LABEL }" > "$FAKE_STATE/snapshot-label"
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
  'image rm')
    [[ $# == 4 && "$3" == --no-prune && "$4" == "sha256:$key" ]]
    if [[ -f "$FAKE_STATE/snapshots.container" ]]; then
      printf 'snapshot image is in use\n' >&2
      exit 1
    fi
    rm "$FAKE_STATE/snapshot-label"
    printf 'Deleted: %s\n' "$key" ;;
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
[[ $(cat "$work/err") == *"box --backend distrobox rollback $key"* ]] || fail 'missing rollback recovery command'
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
# These commands use the ordinary profile, just like `code .`.
[[ " $* " != *' --user-data-dir '* && " $* " != *' --profile '* ]]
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
unset VSCODE_PORTABLE VSCODE_APPDATA
export XDG_CONFIG_HOME="$work/user-config"
user_dir="$XDG_CONFIG_HOME/Code/User"
mkdir -p "$user_dir"
printf '{\n  "editor.fontSize": 18,\n  "dev.containers.dockerPath": "podman"\n}\n' > "$user_dir/settings.json"
cp "$user_dir/settings.json" "$work/editor-settings"
"$binary" code
[[ -f "$FAKE_STATE/with-code.container" ]] || fail 'code did not create the project box'
[[ -s "$FAKE_STATE/code-extension" ]] || fail 'missing Dev Containers extension'
[[ $(cat "$FAKE_STATE/code-folders") == vscode-remote://attached-container+*'/path%20with%20spaces/with-code' ]] || fail 'incorrect remote folder URI'
[[ ! -e "$HOME/.config/devdistrobox/vscode" ]] || fail 'a separate VS Code profile was created'
cmp "$work/editor-settings" "$user_dir/settings.json" || fail 'existing VS Code settings were changed'
named="$user_dir/globalStorage/ms-vscode-remote.remote-containers/nameConfigs/with-code.json"
grep -Fq "\"remoteUser\": \"$(id -un)\"" "$named" || fail 'wrong VS Code remote user'
printf '{"remoteUser":"%s","forwardPorts":[8080]}\n' "$(id -un)" > "$named"
rm distrobox.ini
before=$(mutations)
"$binary" code
[[ $(mutations) == "$before" ]] || fail 'code did not reuse container'
grep -Fq '"forwardPorts":[8080]' "$named" || fail 'code overwrote an existing connection setting'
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
for executable in bash cat grep id sh; do
  ln -s "$(command -v "$executable")" "$work/flatpak-bin/$executable"
done
ln -s "$work/bin/distrobox" "$work/flatpak-bin/distrobox"
cp "$work/bin/code" "$FAKE_STATE/flatpak-code"
cat > "$work/flatpak-bin/flatpak" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
[[ "$2" == com.visualstudio.code ]]
printf '%s\n' "$1" >> "$FAKE_STATE/flatpak-calls"
case "$1" in
  info) [[ ! -e "$FAKE_STATE/flatpak-missing" ]] ;;
  run) shift 2; exec "$FAKE_STATE/flatpak-code" "$@" ;;
  *) exit 9 ;;
esac
FAKE
chmod +x "$work/flatpak-bin/flatpak"
PATH="$work/flatpak-bin" "$binary" code
flatpak_user="$HOME/.var/app/com.visualstudio.code/config/Code/User"
wrapper="$flatpak_user/devdistrobox-podman"
[[ -x "$wrapper" ]] || fail 'missing Flatpak engine wrapper'
grep -Fq 'flatpak-spawn --host podman' "$wrapper" || fail 'wrong Flatpak engine'
grep -Fq "$wrapper" "$flatpak_user/settings.json" || fail 'default Flatpak profile does not use its engine wrapper'
[[ $(wc -l < "$FAKE_STATE/code-folders") == 3 ]] || fail 'Flatpak did not open project'
touch "$FAKE_STATE/flatpak-missing"
PATH="$work/flatpak-bin" refuse_command code
grep -q 'VS Code is unavailable' "$work/err" || fail 'missing editor diagnostic'
rm "$FAKE_STATE/flatpak-missing"

# Both launchers are available for explicit selection.
ln -s "$work/flatpak-bin/flatpak" "$work/bin/flatpak"
: > "$FAKE_STATE/flatpak-calls"
touch "$FAKE_STATE/code-version-failed"
"$binary" code --flatpak
rm "$FAKE_STATE/code-version-failed"
cmp "$FAKE_STATE/flatpak-calls" <(printf 'info\nrun\nrun\n') || fail 'explicit Flatpak did not use Flatpak'
[[ $(wc -l < "$FAKE_STATE/code-folders") == 4 ]] || fail 'explicit Flatpak did not open project'

: > "$FAKE_STATE/flatpak-calls"
"$binary" code --native
[[ ! -s "$FAKE_STATE/flatpak-calls" ]] || fail 'explicit native selection called Flatpak'
[[ $(wc -l < "$FAKE_STATE/code-folders") == 5 ]] || fail 'explicit native did not open project'

PATH="$work/flatpak-bin" refuse_command code --native
grep -Fq 'Native VS Code is unavailable' "$work/err" || fail 'missing native editor diagnostic'
[[ ! -s "$FAKE_STATE/flatpak-calls" ]] || fail 'missing native editor fell back to Flatpak'

touch "$FAKE_STATE/flatpak-missing"
refuse_command code --flatpak
grep -Fq 'Flatpak VS Code is unavailable' "$work/err" || fail 'missing Flatpak editor diagnostic'
cmp "$FAKE_STATE/flatpak-calls" <(printf 'info\n') || fail 'missing Flatpak editor was launched'
[[ $(wc -l < "$FAKE_STATE/code-folders") == 5 ]] || fail 'missing selected editor opened a fallback'

status=0
"$binary" code --native --flatpak > "$work/out" 2> "$work/err" || status=$?
[[ $status == 2 ]] || fail 'conflicting editor selectors did not return a usage error'

project status-and-preview
before=$(mutations)
[[ $("$binary" status) == $'status-and-preview\tpodman\tmissing' ]] || fail 'status for a missing container'
[[ $(DBX_CONTAINER_MANAGER=docker "$binary" status) == $'status-and-preview\tdocker\tmissing' ]] || fail 'status selected the wrong engine'
"$binary" rebuild --dry-run > "$work/plan"
grep -Fxq -- '--name "status-and-preview"' "$work/plan" || fail 'rebuild preview did not print the create plan'
[[ $(mutations) == "$before" ]] || fail 'status or preview created a container'
printf 'Up 3 seconds\n' > "$FAKE_STATE/status-and-preview.container"
[[ $("$binary" status) == $'status-and-preview\tpodman\tUp 3 seconds' ]] || fail 'status for an existing container'
"$binary" rebuild --dry-run > "$work/plan"
[[ $(mutations) == "$before" ]] || fail 'preview replaced the existing container'
[[ $(cat "$FAKE_STATE/status-and-preview.container") == 'Up 3 seconds' ]] || fail 'preview changed container state'
printf 'image=ubuntu\n' >> distrobox.ini
touch "$FAKE_STATE/invalid"
refuse_command rebuild --dry-run
rm "$FAKE_STATE/invalid"
[[ ! -s "$work/out" ]] || fail 'invalid preview printed a successful plan'
[[ $(mutations) == "$before" ]] || fail 'invalid preview mutated an existing container'

cd "$work/elsewhere/snapshots"
refuse_command snapshot rm "$key"
grep -Fq 'snapshot image does not belong to this project' "$work/err" || fail 'missing foreign snapshot diagnostic'
[[ -f "$FAKE_STATE/snapshot-label" ]] || fail 'foreign snapshot was removed'
cd "$work/snapshots"
refuse_command snapshot rm short
grep -Fq 'snapshot key must be 64 lowercase hexadecimal characters' "$work/err" || fail 'missing invalid key diagnostic'
refuse_command snapshot rm "$key"
grep -Fq 'snapshot image is in use' "$work/err" || fail 'missing image-in-use diagnostic'
[[ $("$binary" snapshot list) == "$key" ]] || fail 'failed removal lost the snapshot'
"$binary" rm
"$binary" snapshot rm "$key" > "$work/out"
[[ ! -s "$work/out" && -z $("$binary" snapshot list) ]] || fail 'snapshot removal output or state'
refuse_command snapshot rm "$key"

# Init works with no backend on PATH and preserves an existing manifest.
mkdir "$work/init" "$work/empty-bin"
cd "$work/init"
PATH="$work/empty-bin" "$binary" init --backend distrobox
cmp distrobox.ini <(printf '# devdistrobox backend: distrobox\n[init]\nimage=mcr.microsoft.com/devcontainers/base:ubuntu26.04\n')
if PATH="$work/empty-bin" "$binary" init </dev/null 2> "$work/err"; then fail 'init overwrote a manifest'; fi
cmp distrobox.ini <(printf '# devdistrobox backend: distrobox\n[init]\nimage=mcr.microsoft.com/devcontainers/base:ubuntu26.04\n')

status=0
"$binary" edit vim > "$work/out" 2> "$work/err" || status=$?
[[ $status == 2 ]] || fail 'removed edit command was accepted'

# Use only controlled executables to exercise Toolbx selection and its lifecycle.
mkdir "$work/toolbx-bin"
for executable in bash cat grep rm sh; do
  ln -s "$(command -v "$executable")" "$work/toolbx-bin/$executable"
done
ln -s "$work/bin/distrobox" "$work/toolbx-bin/distrobox"
cat > "$work/toolbx-bin/toolbox" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  -y)
    [[ "$2 $3 $4 $5" == "create --image localhost/ubuntu toolbx-project" ]]
    printf 'Created\n' > "$FAKE_STATE/toolbx-status"
    printf 'Created Toolbx container\n' ;;
  run)
    [[ "$2 $3 $4" == "--container toolbx-project --" ]]
    printf 'Up\n' > "$FAKE_STATE/toolbx-status"
    shift 4
    exec "$@" ;;
  *) exit 9 ;;
esac
FAKE
cat > "$work/toolbx-bin/podman" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  ps)
    [[ "$2 $3 $4 $5 $6" == "--all --no-trunc --filter label=com.github.containers.toolbox=true --format" ]]
    printf 'toolbx-project-other\tfake-other-id\tUp\n'
    if [[ -f "$FAKE_STATE/toolbx-status" ]]; then
      printf 'toolbx-project\tfake-id\t%s\n' "$(cat "$FAKE_STATE/toolbx-status")"
    fi ;;
  stop)
    [[ "$2 $3" == "--ignore fake-id" ]]
    printf 'Exited\n' > "$FAKE_STATE/toolbx-status" ;;
  rm)
    [[ "$2 $3 $4" == "--force --ignore fake-id" ]]
    rm "$FAKE_STATE/toolbx-status" ;;
  image)
    [[ "$2 $3" == "exists localhost/ubuntu" && ! -e "$FAKE_STATE/toolbx-no-image" ]] ;;
  *) exit 9 ;;
esac
FAKE
chmod +x "$work/toolbx-bin/toolbox" "$work/toolbx-bin/podman"
project toolbx-project
printf '[toolbx-project]\nimage=localhost/ubuntu\n' > distrobox.ini
PATH="$work/toolbx-bin" "$binary" rebuild --dry-run > "$work/out"
grep -Fq 'podman create' "$work/out" || fail 'Distrobox did not take priority'
PATH="$work/toolbx-bin" "$binary" --backend toolbx rebuild --dry-run > "$work/out"
cmp "$work/out" <(printf 'toolbox -y create --image localhost/ubuntu toolbx-project\n')
# A local Toolbx manifest takes precedence over the legacy INI image.
printf '[toolbx-project]\nimage=alpine\n' > distrobox.ini
printf '[general]\nimage = "localhost/ubuntu"\n' > toolbox.conf
PATH="$work/toolbx-bin" "$binary" --backend toolbx rebuild --dry-run > "$work/out"
cmp "$work/out" <(printf 'toolbox -y create --image localhost/ubuntu toolbx-project\n')
[[ ! -e "$FAKE_STATE/toolbx-status" ]] || fail 'Toolbx dry run created a container'
mkdir "$work/selected"
(
  cd "$work/selected"
  "$binary" init --backend toolbx
  cmp toolbox.conf <(printf '[general]\nimage = "quay.io/toolbx/ubuntu-toolbox:26.04"\n')
  [[ ! -e distrobox.ini ]] || fail 'Toolbx init wrote a Distrobox manifest'
  PATH="$work/toolbx-bin" "$binary" rebuild --dry-run > "$work/out"
  grep -Fq 'toolbox -y create --image quay.io/toolbx/' "$work/out" || fail 'saved Toolbx selection was ignored'
  "$binary" init --backend distrobox
  if "$binary" init --backend toolbx 2> "$work/err"; then fail 'init replaced toolbox.conf'; fi
  cmp toolbox.conf <(printf '[general]\nimage = "quay.io/toolbx/ubuntu-toolbox:26.04"\n')
  grep -Fxq 'image=mcr.microsoft.com/devcontainers/base:ubuntu26.04' distrobox.ini
  PATH="$work/toolbx-bin" "$binary" rebuild --dry-run > "$work/out"
  grep -Fq 'podman create' "$work/out" || fail 'Distrobox was not preferred with both manifests'
  PATH="$work/toolbx-bin" "$binary" --backend toolbx rebuild --dry-run > "$work/out"
  grep -Fq 'toolbox -y create --image quay.io/toolbx/' "$work/out" || fail 'explicit selection did not override the manifest'
  printf '# devdistrobox backend: toolbx\n[selected]\nimage=localhost/legacy\n' > distrobox.ini
  PATH="$work/toolbx-bin" "$binary" rebuild --dry-run > "$work/out"
  grep -Fq 'toolbox -y create --image quay.io/toolbx/' "$work/out" || fail 'leftover legacy manifest changed the backend'
)
rm "$work/toolbx-bin/distrobox"
mkdir "$work/silverblue"
(
  cd "$work/silverblue"
  if PATH="$work/toolbx-bin" "$binary" init </dev/null 2> "$work/err"; then fail 'init accepted end of input'; fi
  [[ ! -e toolbox.conf && ! -e distrobox.ini ]] || fail 'cancelled init wrote a manifest'
  printf 'invalid\n\n' | PATH="$work/toolbx-bin" "$binary" init 2> "$work/err"
  grep -Fq 'Enter distrobox or toolbx.' "$work/err" || fail 'init did not repeat an invalid prompt'
  grep -Fq '[toolbx]' "$work/err" || fail 'init did not suggest Toolbx on a Toolbx-only host'
  cmp toolbox.conf <(printf '[general]\nimage = "quay.io/toolbx/ubuntu-toolbox:26.04"\n')
)
status=0
PATH="$work/toolbx-bin" "$binary" -- sh -c 'printf "%s\n" "$1"; exit 43' sh 'two words' > "$work/out" 2> "$work/err" || status=$?
[[ $status == 43 ]] || fail 'Toolbx did not forward the exit status'
cmp "$work/out" <(printf 'two words\n') || fail 'Toolbx did not forward the argument or stdout'
PATH="$work/toolbx-bin" "$binary" --backend toolbx stop
[[ $(cat "$FAKE_STATE/toolbx-status") == Exited ]] || fail 'Toolbx stop did not target the container'
mv toolbox.conf saved.conf
PATH="$work/toolbx-bin" "$binary" -- /bin/true
mv saved.conf toolbox.conf
printf 'image = "localhost/duplicate"\n' >> toolbox.conf
if PATH="$work/toolbx-bin" "$binary" rebuild 2> "$work/err"; then fail 'rebuild accepted duplicate TOML keys'; fi
[[ $(cat "$FAKE_STATE/toolbx-status") == Up ]] || fail 'invalid Toolbx manifest removed the container'
printf '[general]\nimage = "localhost/ubuntu"\n' > toolbox.conf
touch "$FAKE_STATE/toolbx-no-image"
if PATH="$work/toolbx-bin" "$binary" rebuild 2> "$work/err"; then fail 'rebuild accepted a missing local image'; fi
[[ $(cat "$FAKE_STATE/toolbx-status") == Up ]] || fail 'rebuild removed the container with no image available'
rm "$FAKE_STATE/toolbx-no-image"
PATH="$work/toolbx-bin" "$binary" rebuild
[[ $(cat "$FAKE_STATE/toolbx-status") == Created ]] || fail 'Toolbx rebuild did not replace the container'
PATH="$work/toolbx-bin" "$binary" rm
[[ $(PATH="$work/toolbx-bin" "$binary" status) == $'toolbx-project\tpodman\tmissing' ]] || fail 'Toolbx status matched an unrelated container'

printf 'Simulated project container checks passed.\n'
