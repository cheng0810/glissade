#!/bin/sh
# Builds libmpv for Linux in a container, into .tools/mpv. Needs Docker with BuildKit.
set -eu
cd "$(dirname "$0")"
DOCKER_BUILDKIT=1 docker build --build-arg JOBS="${JOBS:-8}" --output type=local,dest=.tools/mpv \
    - < packaging/linux/mpv.Dockerfile
echo "Ready: $PWD/.tools/mpv/libmpv.so.2"
