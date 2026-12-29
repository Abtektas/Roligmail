#!/bin/sh
# Builds the AppImage of the commit that is checked out, for Linux on x86-64.
#
# Usage, with Docker: sh scripts/appimage.sh [folder for the result]
#
# It is built in Ubuntu 22.04, because an AppImage runs only on systems whose
# glibc is as new as the one it was built with. A build on a newer Ubuntu would
# leave out Debian 12 and others.
#
# For a release that looks for updates, set ROLIGMAIL_UPDATE_KEY to the second
# field of scripts/update.pub. ROLIGMAIL_DOCKER_ARGS has more arguments for
# `docker run`, for example for a proxy.
set -e
out=${1:-target/appimage}
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$root"
[ -z "$(git status --porcelain)" ] || echo "Changes that are not committed are left out" >&2

# From the commit, so nothing else of this computer gets in.
# shellcheck disable=SC2086
git archive HEAD | docker run --rm -i --platform linux/amd64 -v "$out:/out" \
  -e ROLIGMAIL_UPDATE_KEY -e OWNER="$(id -u):$(id -g)" $ROLIGMAIL_DOCKER_ARGS ubuntu:22.04 sh -ec '
  mkdir -p /src
  tar -x -C /src
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -q
  apt-get install -qy --no-install-recommends build-essential ca-certificates curl file patchelf \
    pkg-config xdg-utils xz-utils libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
  node=$(curl -fsS https://nodejs.org/dist/latest-v24.x/SHASUMS256.txt | grep linux-x64.tar.xz)
  cd /tmp
  curl -fsSO "https://nodejs.org/dist/latest-v24.x/${node##* }"
  echo "$node" | sha256sum -c
  tar -xJf "${node##* }" -C /usr/local --strip-components 1
  curl -fsS https://static.rust-lang.org/rustup/rustup-init.sh | sh -s -- -qy --profile minimal
  . "$HOME/.cargo/env"
  [ -n "$ROLIGMAIL_UPDATE_KEY" ] || unset ROLIGMAIL_UPDATE_KEY
  cd /src/apps/desktop
  npm ci
  # There is no FUSE in a container.
  APPIMAGE_EXTRACT_AND_RUN=1 npm run tauri build -- --bundles appimage
  cp /src/target/release/bundle/appimage/*.AppImage /out/
  chown "$OWNER" /out/*.AppImage
'
ls -l "$out"/*.AppImage
