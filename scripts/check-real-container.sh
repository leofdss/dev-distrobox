#!/usr/bin/env bash
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

if (( $# > 1 )); then
    printf 'Usage: %s [path-to-binary]\n' "$0" >&2
    exit 2
fi
if (( $# == 1 )); then
    binary=$(realpath -- "$1")
    [[ -x "$binary" ]] || fail 'the supplied binary is not executable'
else
    timeout 600 cargo build --manifest-path "$repo/Cargo.toml" --offline --locked \
        --target-dir "$repo/target" </dev/null
    binary="$repo/target/debug/devdistrobox"
fi

image=${BOX_TEST_IMAGE:-docker.io/library/debian:trixie-slim}
[[ "$image" =~ ^[[:alnum:]][[:alnum:]_./:@-]*$ ]] || fail 'invalid BOX_TEST_IMAGE'
snapshot_mode=${BOX_TEST_SNAPSHOT_MODE:-stopped}
[[ "$snapshot_mode" == stopped || "$snapshot_mode" == running ]] ||
    fail 'BOX_TEST_SNAPSHOT_MODE must be stopped or running'

work=$(mktemp -d /tmp/devdistrobox-integration.XXXXXXXX)
name=${work##*/}
engine=
snapshot_started=false
owner_format='{{index .Config.Labels "io.devdistrobox.integration"}}'

cleanup() {
    local result=$? cleanup_failed=0 owner keys key
    cd -- "$work"
    if [[ -n "$engine" ]] &&
        owner=$("$engine" container inspect --format "$owner_format" "$name" 2>/dev/null) &&
        [[ "$owner" == "$name" ]]; then
        "$binary" rm || cleanup_failed=1
    fi
    if "$snapshot_started"; then
        if keys=$("$binary" snapshot list); then
            for key in $keys; do
                "$binary" snapshot rm "$key" || cleanup_failed=1
            done
        else
            cleanup_failed=1
        fi
    fi
    cd -- "$repo"
    rm -rf -- "$work" || cleanup_failed=1
    if (( cleanup_failed )); then
        printf 'Cleanup failed for %s\n' "$name" >&2
        if (( result == 0 )); then result=1; fi
    fi
    exit "$result"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 124' TERM

# Rootless Docker maps the container user to a different host UID.
chmod 0711 -- "$work"
cd -- "$work"
status=$("$binary" status)
IFS=$'\t' read -r status_name engine state <<< "$status"
[[ "$status_name" == "$name" && "$state" == missing ]] || fail 'expected a fresh project name'
[[ "$engine" == podman || "$engine" == docker ]] || fail 'use Distrobox with Podman or Docker'
export DBX_CONTAINER_MANAGER="$engine"
printf 'Checking %s on %s with %s\n' "$name" "$engine" "$image"

mkdir home
cat > distrobox.ini <<EOF
[$name]
image=$image
pull=false
home=$work/home
volume=$work:$work
unshare_process=true
additional_flags=--label=io.devdistrobox.integration=$name
EOF
# The selection line now includes the manifest created above.
status=$("$binary" status)

container_id() {
    "$engine" container inspect --format '{{.Id}}' "$name"
}

"$binary" stop
"$binary" rm
"$binary" rebuild --dry-run > plan
grep -Fq -- "$name" plan || fail 'preview omitted the container name'
[[ $("$binary" status) == "$status" ]] || fail 'preview created a container'

printf 'input\0\377\n' > input
exit_status=0
"$binary" -- sh -c 'printf "%s\0" "$@"; cat; printf "real stderr\n" >&2; exit 37' _ \
    'two words' '' < input > output 2> diagnostics || exit_status=$?
if [[ "$exit_status" != 37 ]]; then
    cat diagnostics >&2
    "$engine" logs --tail 30 "$name" >&2 || :
    fail "expected command exit status 37, got $exit_status"
fi
{ printf '%s\0' 'two words' ''; cat input; } > expected
cmp expected output
grep -Fxq 'real stderr' diagnostics || fail 'stderr was not forwarded'
[[ $("$engine" container inspect --format "$owner_format" "$name") == "$name" ]] ||
    fail 'the container does not have the integration-test ownership label'
original=$(container_id)
mv distrobox.ini saved.ini
"$binary" -- true
[[ $(container_id) == "$original" ]] || fail 'an existing container was not reused'
printf '[wrong-section]\nimage=%s\n' "$image" > distrobox.ini
if "$binary" rebuild --dry-run > plan 2> diagnostics; then fail 'preview accepted an invalid manifest'; fi
if "$binary" rebuild > output 2> diagnostics; then fail 'rebuild accepted an invalid manifest'; fi
[[ ! -s plan && $(container_id) == "$original" ]] || fail 'invalid rebuild changed container state'
mv saved.ini distrobox.ini

"$binary" stop
"$binary" stop
[[ $("$engine" container inspect --format '{{.State.Running}}' "$name") == false ]] || fail 'container is still running'
# Distrobox mounts /tmp from the host. Use the container's own writable /var/tmp.
marker="/var/tmp/$name-marker"
"$binary" -- sh -c 'printf original > "$1"' _ "$marker"
[[ $(container_id) == "$original" ]] || fail 'the stopped container was not restarted'
printf original > mounted-marker
chmod 0644 -- mounted-marker
mounted=$("$binary" -- cat "$work/mounted-marker") || fail 'could not read the mounted marker before snapshot'
[[ "$mounted" == original ]] || fail 'the mounted marker did not contain the original value'
if [[ "$snapshot_mode" == stopped ]]; then "$binary" stop; fi
printf 'Checking snapshots on %s with the container %s\n' "$engine" "$snapshot_mode"
snapshot_started=true
key=$("$binary" snapshot)
[[ "$key" =~ ^[0-9a-f]{64}$ && $("$binary" snapshot list) == "$key" ]] || fail 'snapshot was not listed'

"$binary" -- sh -c 'printf modified > "$1"' _ "$marker"
printf modified > mounted-marker
mkdir -p "foreign/$name"
cp distrobox.ini "foreign/$name/"
(
    cd -- "foreign/$name"
    [[ -z $("$binary" snapshot list) ]] || fail 'foreign snapshot was listed'
    if "$binary" snapshot rm "$key" > output 2> diagnostics; then fail 'foreign snapshot was removed'; fi
    if "$binary" rollback "$key" > output 2> diagnostics; then fail 'foreign snapshot was restored'; fi
)
[[ $(container_id) == "$original" ]] || fail 'foreign rollback replaced the container'
"$binary" rollback "$key"
[[ $("$binary" -- cat "$marker") == original ]] || fail 'rollback did not restore the filesystem'
mounted=$("$binary" -- cat "$work/mounted-marker") || fail 'could not read the mounted marker after rollback'
[[ "$mounted" == modified ]] || fail 'rollback changed mounted data'
if "$binary" snapshot rm "$key" > output 2> diagnostics; then fail 'snapshot in use was removed'; fi
[[ $("$binary" snapshot list) == "$key" ]] || fail 'failed removal lost the snapshot'

"$binary" rm
"$binary" rm
[[ $("$binary" status) == "$status" && $("$binary" snapshot list) == "$key" ]] || fail 'container removal lost its snapshot'
"$binary" rollback "$key"
[[ $("$binary" -- cat "$marker") == original ]] || fail 'rollback did not restore a missing container'
"$binary" rm
"$binary" snapshot rm "$key"
[[ -z $("$binary" snapshot list) ]] || fail 'snapshot removal did not take effect'

post_install_marker="/var/tmp/$name-post-install"
cat > box_post_install.sh <<EOF
#!/bin/sh
set -eu
printf '%s\\n' "\$PWD" >> "$post_install_marker"
EOF
"$binary" rebuild --allow-post-install
[[ $("$binary" -- cat "$post_install_marker") == "$work" ]] || fail 'rebuild did not run the post-install script in the project directory'
replacement=$(container_id)
"$binary" rebuild --dry-run > plan
[[ $(container_id) == "$replacement" ]] || fail 'preview replaced an existing container'
[[ $("$binary" -- sh -c 'wc -l < "$1"' _ "$post_install_marker") == 1 ]] || fail 'preview executed the post-install script'
rm box_post_install.sh
"$binary" rebuild
[[ $(container_id) != "$replacement" ]] || fail 'rebuild did not replace an existing container'
[[ $("$engine" container inspect --format '{{.State.Running}}' "$name") == false ]] || fail 'rebuild without a post-install script started the container'
printf 'Real project container checks passed on %s.\n' "$engine"
