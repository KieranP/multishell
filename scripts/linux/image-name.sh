#!/bin/sh
# Prints the Linux test image's name, tagged by its Containerfile's hash, so an
# edit to that builds a new image.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
echo "multishell-linux:$(shasum -a 256 "$here/Containerfile" | cut -c1-12)"
