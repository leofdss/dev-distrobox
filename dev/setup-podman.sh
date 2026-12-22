#!/bin/sh
set -eu

uid=$(stat -c %u "$HOME")
user=$(id -nu "$uid")

# The outer rootless namespace splits its mappings around the invoking user.
# Give nested Podman the subordinate ranges that are actually mapped here.
for kind in uid gid; do
    awk -v user="$user" '
        $3 > 1 {
            first = ($1 == 0 ? 1 : $1)
            print user ":" first ":" ($1 + $3 - first)
        }
    ' "/proc/self/${kind}_map" > "/etc/sub${kind}"
done

install -d -m 0700 -o "$uid" -g "$(id -g "$user")" /run/dev-distrobox-podman
