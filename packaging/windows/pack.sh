#!/bin/sh
# pack.sh BUNDLE OUT
#
# Makes the installer for Windows out of what `flutter build windows --release` leaves in app/build/windows/x64/runner/Release.
# Needs makensis (https://nsis.sourceforge.io), which runs on Windows and on Linux.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
bundle=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
version=$(sed -n 's/^version: *\([0-9.]*\).*/\1/p' "$here/../../app/pubspec.yaml")
[ -f "$bundle/orion-dived.exe" ] || { echo "$bundle is not a finished bundle" >&2; exit 1; }

# The uninstaller removes exactly the files that were installed, so nothing else in the folder can be lost.
list=$(mktemp)
trap 'rm "$list"' EXIT
cd "$bundle"
find . -type f | sed 's#^\./##; s#/#\\#g; s#.*#Delete "$INSTDIR\\&"#' > "$list"
find . -mindepth 1 -type d | sort -r | sed 's#^\./##; s#/#\\#g; s#.*#RMDir "$INSTDIR\\&"#' >> "$list"

# On Windows makensis finds files only by paths with backslashes.
native() { if command -v cygpath > /dev/null; then cygpath -w "$1"; else echo "$1"; fi; }
makensis -V2 -DVERSION="$version" -DBUNDLE="$(native "$bundle")" -DFILES="$(native "$list")" -DOUT="$(native "$out/Orion-Dive-$version-setup.exe")" "$(native "$here/orion-dive.nsi")"
echo "$out/Orion-Dive-$version-setup.exe"
