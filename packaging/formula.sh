#!/bin/sh
# Usage: formula.sh FORMULA ARCHIVE URL
# Makes the Homebrew formula install ARCHIVE, which people will download from URL.
set -eu
sum=$(shasum -a 256 "$2" | cut -d' ' -f1)
sed -e "s|^  url \".*\"|  url \"$3\"|" -e "s|^  sha256 \".*\"|  sha256 \"$sum\"|" "$1" > "$1.new"
mv "$1.new" "$1"
grep -qF "  url \"$3\"" "$1"
grep -qF "  sha256 \"$sum\"" "$1"
