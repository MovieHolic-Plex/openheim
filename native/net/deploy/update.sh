#!/usr/bin/env bash
# Fetches the newest server build and puts it to work. Runs every minute from openheim-update.timer.
# Changed content only: the running server picks it up, nobody notices.
# Changed code: the world is saved and backed up, the server restarts, players reconnect by themselves.
# A build that does not answer afterwards is undone.
set -euo pipefail
cd "${OPENHEIM_HOME:-$HOME/openheim}"
url=${OPENHEIM_URL:-https://github.com/MovieHolic-Plex/openheim/releases/download/latest-build/openheim-server-linux.tar.gz}
port=${OPENHEIM_PORT:-27700}
mkdir -p versions backups world
exec 9>.lock
flock -n 9 || exit 0

# The ETag changes with every upload; asking for it costs nothing.
tag=$( (curl -fsSIL --max-time 20 "$url" 2>/dev/null || true) | tr -d '\r' | awk 'tolower($1) == "etag:" { t = $2 } END { print t }')
[ -n "$tag" ] || { echo "no build to be found"; exit 0; }
[ "$tag" != "$(cat seen 2>/dev/null || true)" ] || exit 0

new=$(mktemp -d versions/.new.XXXXXX)
trap 'rm -rf "$new"' EXIT
curl -fsSL --max-time 300 --max-filesize 200000000 -o "$new/build.tar.gz" "$url"
tar -xzf "$new/build.tar.gz" -C "$new" --no-same-owner --strip-components=1
rm "$new/build.tar.gz"
# build.txt: the commit, then a fingerprint of the server's code.
{ read -r commit; read -r code; } < "$new/build.txt"
[[ $commit =~ ^[0-9a-f]{40}$ && -x $new/openheim-server && -f $new/content/items.json ]] || { echo "this is not a server build"; exit 1; }

point() { ln -sfn "$2" "$1.new"; mv -T "$1.new" "$1"; }
# Greets the server the way a game does. The new program itself is never run outside its cage.
greets() { [ "$(timeout 3 bash -c "exec 3<>/dev/tcp/127.0.0.1/$port && printf 'OPNH\\0\\0\\0\\0' >&3 && head -c 4 <&3" 2>/dev/null)" = OPNH ]; }
# Up, and still up a few seconds later.
answers() {
  for _ in $(seq 40); do
    if greets; then pid=$(systemctl --user show -P MainPID openheim); sleep 5; greets && [ "$pid" = "$(systemctl --user show -P MainPID openheim)" ] && return 0; fi
    sleep 0.5
  done
  return 1
}

old=$(readlink current || true)
running=$(sed -n 2p current/build.txt 2>/dev/null || true)
if [ "versions/$commit" != "$old" ]; then rm -rf "versions/$commit"; mv "$new" "versions/$commit"; chmod 755 "versions/$commit"; fi
echo "$tag" > seen

if [ -n "$old" ] && [ "$code" = "$running" ] && systemctl --user -q is-active openheim; then
  point content "versions/$commit/content"
  point current "versions/$commit"
  echo "content is now $commit"
else
  systemctl --user stop openheim || true
  backup=
  # Never follow a link the caged server might have left here.
  if [ -f world/world.json ] && [ ! -L world/world.json ]; then backup=backups/$(date -u +%Y%m%d-%H%M%S)-${commit:0:8}.json; cp world/world.json "$backup"; fi
  point content "versions/$commit/content"
  point current "versions/$commit"
  systemctl --user start openheim || true
  if answers; then
    echo "server is now $commit"
  elif [ -n "$old" ]; then
    echo "$commit does not answer; going back to $old"
    systemctl --user stop openheim || true
    [ -z "$backup" ] || cp --remove-destination "$backup" world/world.json
    point content "$old/content"
    point current "$old"
    systemctl --user start openheim
    answers
    exit 1
  else
    exit 1
  fi
fi

# Keep the last few versions and backups.
keep=$(readlink current)
ls -1dt versions/*/ | sed 's:/$::' | tail -n +6 | { grep -vxF "$keep" || true; } | xargs -r rm -rf
{ ls -1t backups/*.json 2>/dev/null || true; } | tail -n +41 | xargs -r rm -f
