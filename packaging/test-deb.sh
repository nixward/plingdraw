#!/bin/bash
# Installs a package in a new container, and uses the program there on a virtual screen.
#
# packaging/test-deb.sh PACKAGE [IMAGE] [PICTURE]
#
# IMAGE is ubuntu:22.04 unless there is another, as that is the oldest one that should work. PICTURE
# is where to write what was on the screen. Needs Docker.
set -euo pipefail
deb=$(realpath "${1:?usage: test-deb.sh PACKAGE [IMAGE] [PICTURE]}")
image=${2:-ubuntu:22.04}
picture=${3:-}
cd "$(dirname "$0")/.."

container=$(docker create -i "$image" bash -s)
trap 'docker rm -f "$container" > /dev/null' EXIT
docker cp -q "$deb" "$container:/plingdraw.deb"
docker cp -q tests/data/port_saved.aff "$container:/drawing.aff"
docker start -ai "$container" <<'INSIDE'
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive DISPLAY=:9
apt-get update -qq
# By itself and without what it recommends, to find out whether its dependencies are complete.
apt-get install -qq -y --no-install-recommends /plingdraw.deb > /dev/null
plingdraw --version
apt-get install -qq -y --no-install-recommends \
    xvfb xdotool imagemagick libgl1-mesa-dri > /dev/null

Xvfb :9 -screen 0 1280x800x24 2> /dev/null &
for _ in {1..50}; do xdotool getmouselocation > /dev/null 2>&1 && break; sleep 0.1; done
cd /tmp
plingdraw /drawing.aff &
program=$!
# Waits for a window with this title.
window() {
    for _ in {1..100}; do
        kill -0 "$program" || { echo "The program stopped" >&2; return 1; }
        xdotool search --onlyvisible --name "$1" && return
        sleep 0.2
    done
    echo "There is no window with the title $1" >&2
    return 1
}
id=$(window '^drawing\.aff - plingdraw$' | head -1)
xdotool windowfocus "$id"
sleep 2
import -window root /screen.png
colours=$(identify -format %k /screen.png)
echo "Colours on the screen: $colours"
[[ $colours -gt 50 ]]

# Selects everything, deletes it and saves.
before=$(stat -c %s /drawing.aff)
xdotool key ctrl+a; sleep 0.5
xdotool key Delete
window '^\*drawing\.aff - plingdraw$' > /dev/null
xdotool key ctrl+s
window '^drawing\.aff - plingdraw$' > /dev/null
[[ $(stat -c %s /drawing.aff) -lt $before ]]
xdotool key ctrl+q
wait "$program"
echo "The package works"
INSIDE
if [[ -n $picture ]]; then
    docker cp -q "$container:/screen.png" "$picture"
fi
