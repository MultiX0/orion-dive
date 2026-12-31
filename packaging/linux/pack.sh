#!/bin/sh
# pack.sh ARCH BUNDLE OUT
#
# Makes two files out of what `flutter build linux --release` leaves in app/build/linux/ARCH/release/bundle:
# a package for Debian, Ubuntu and Raspberry Pi OS, and one single file (AppImage) for every other Linux.
# ARCH is x64 or arm64. The first bytes of an AppImage are a small program that mounts the rest. Where it lies is
# said in APPIMAGE_RUNTIME, it comes from https://github.com/AppImage/type2-runtime. Without it only the package is made.
set -eu

here=$(dirname "$(readlink -f "$0")")
arch=$1
bundle=$(readlink -f "$2")
mkdir -p "$3"
out=$(readlink -f "$3")

id=io.github.multix0.orion_dive
version=$(sed -n 's/^version: *\([0-9.]*\).*/\1/p' "$here/../../app/pubspec.yaml")
date=$(date -u -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y-%m-%d)
case $arch in
  x64) debian=amd64 machine=x86_64 ;;
  arm64) debian=arm64 machine=aarch64 ;;
  *) echo "ARCH is x64 or arm64" >&2; exit 2 ;;
esac
[ -x "$bundle/lib/orion-dived" ] || { echo "$bundle is not a finished bundle" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
chmod 755 "$work"

# The same tree for both.
tree=$work/tree
share=$tree/usr/share
mkdir -p "$tree/usr/lib/orion-dive" "$tree/usr/bin"
cp -r "$bundle/." "$tree/usr/lib/orion-dive"
ln -s ../lib/orion-dive/orion_dive "$tree/usr/bin/orion-dive"
ln -s ../lib/orion-dive/lib/orion-dived "$tree/usr/bin/orion-dived"
install -Dm644 "$here/$id.desktop" "$share/applications/$id.desktop"
install -Dm644 "$here/../icon.svg" "$share/icons/hicolor/scalable/apps/$id.svg"
for size in 32 48 64 128 256; do
  mkdir -p "$share/icons/hicolor/${size}x$size/apps"
  rsvg-convert -w $size -h $size -o "$share/icons/hicolor/${size}x$size/apps/$id.png" "$here/../icon.svg"
done
mkdir -p "$share/metainfo" "$share/doc/orion-dive"
sed "s/@VERSION@/$version/; s/@DATE@/$date/" "$here/$id.metainfo.xml" > "$share/metainfo/$id.metainfo.xml"
cp "$here/../../LICENSE" "$share/doc/orion-dive/copyright"
gzip -9n > "$share/doc/orion-dive/changelog.gz" <<END
orion-dive ($version) stable; urgency=medium

  * What is new stands on https://github.com/MultiX0/orion-dive/releases

 -- MultiX0 <MultiX0@users.noreply.github.com>  $(date -u -R -d "$date")
END
find "$tree" -type d -exec chmod 755 {} +
find "$tree" -type f -exec chmod 644 {} +
chmod 755 "$tree/usr/lib/orion-dive/orion_dive" "$tree/usr/lib/orion-dive/lib/orion-dived"

# The newest glibc that any of the files asks for.
glibc=$(find "$tree/usr/lib" -type f \( -name '*.so' -o -name 'orion*dive*' \) -exec readelf -V {} + 2>/dev/null | grep -o 'GLIBC_2\.[0-9]*' | sort -uV | tail -1 | cut -d_ -f2)

mkdir -p "$tree/DEBIAN"
cat > "$tree/DEBIAN/control" <<END
Package: orion-dive
Version: $version
Architecture: $debian
Maintainer: MultiX0 <MultiX0@users.noreply.github.com>
Section: net
Priority: optional
Installed-Size: $(du -sk --exclude=DEBIAN "$tree" | cut -f1)
Depends: libc6 (>= $glibc), libstdc++6, libgtk-3-0t64 | libgtk-3-0, libasound2t64 | libasound2
Recommends: at-spi2-core, xdg-utils, libglib2.0-bin
Homepage: https://github.com/MultiX0/orion-dive
Description: Control your own computers from anywhere by talking to them
 Say what you want on your phone, a handheld or another computer. You see the
 screen of your computer live, you see what is about to be touched, and you can
 take over at any moment.
 .
 Install it on two devices, enter a code, and one can control the other. There
 is no account. The devices talk to each other directly and encrypted, and you
 use your own keys for the model and the voice.
END
# Only the removal ends the program in the background. After an update the next window brings its own.
cat > "$tree/DEBIAN/prerm" <<'END'
#!/bin/sh
set -e
if [ "$1" = remove ]; then
  start-stop-daemon --stop --quiet --oknodo --retry 5 --exec /usr/lib/orion-dive/lib/orion-dived || true
fi
END
chmod 755 "$tree/DEBIAN/prerm"
dpkg-deb --root-owner-group -Zxz --build "$tree" "$out/orion-dive_${version}_$debian.deb"
rm -r "$tree/DEBIAN"

[ -n "${APPIMAGE_RUNTIME:-}" ] || exit 0
install -m755 "$here/AppRun" "$tree/AppRun"
cp "$share/applications/$id.desktop" "$share/icons/hicolor/scalable/apps/$id.svg" "$tree"
cp "$share/icons/hicolor/256x256/apps/$id.png" "$tree/.DirIcon"
mksquashfs "$tree" "$work/image" -all-root -noappend -quiet -no-progress -comp zstd -Xcompression-level 19 -b 1M
image=$out/Orion-Dive-$version-$machine.AppImage
cat "$APPIMAGE_RUNTIME" "$work/image" > "$image"
chmod 755 "$image"
echo "$image"
