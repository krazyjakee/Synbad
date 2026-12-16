#!/bin/bash
set -euo pipefail
if [[ $(uname -m) != x86_64 ]]; then
  exec brew install --quiet "$@" cmake ninja qt openssl@3
fi

# Intel runners have CMake, Ninja and OpenSSL 3. New Homebrew formulae
# build Qt and its toolchain from source on Intel. Use the 2026-08-14
# snapshot with Sonoma bottles and the runner's OpenSSL version.
[[ ${GITHUB_ACTIONS:-} == true ]] || { echo "For GitHub runners only" >&2; exit 1; }
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_FROM_API=1
core="$(brew --repository)/Library/Taps/homebrew/homebrew-core"
git init -q "$core"
git -C "$core" fetch --quiet --depth=1 https://github.com/Homebrew/homebrew-core.git b79c2a69a35c89856e06d187a2918b31c9ca79a6
git -C "$core" checkout -q --detach FETCH_HEAD
brew install --force-bottle "$@" qtbase
echo "CMAKE_PREFIX_PATH=$(brew --prefix qtbase)" >> "$GITHUB_ENV"
