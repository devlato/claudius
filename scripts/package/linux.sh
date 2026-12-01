#!/bin/sh
# Makes the Linux packages from a release archive (the build with the studio window): a .deb for Debian and Ubuntu,
# an .rpm for Fedora and its relatives, and an AppImage that runs anywhere with glibc 2.38 or newer. The packages put
# the programs in /usr/bin, the web studio in /usr/share/ludwie/web, and the studio in the desktop's app menu.
#
#   scripts/package/linux.sh <ludwie-...-unknown-linux-gnu.tar.gz> <out dir>
#
# Needs dpkg-deb, rpmbuild and desktop-file-validate (on Ubuntu: apt install rpm desktop-file-utils). The AppImage
# tool and runtime are downloaded at pinned versions and checked against their SHA-256.

set -eu

if [ $# -ne 2 ]; then
    echo "usage: $0 <ludwie-...-unknown-linux-gnu.tar.gz> <out dir>" >&2
    exit 2
fi
archive=$1
out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)

name=$(basename "$archive" .tar.gz)
case $name in
    *-x86_64-unknown-linux-gnu) arch=x86_64 deb_arch=amd64 ;;
    *-aarch64-unknown-linux-gnu) arch=aarch64 deb_arch=arm64 ;;
    *) echo "linux.sh: $archive is not a Linux archive of ludwie" >&2; exit 2 ;;
esac
version=${name#ludwie-}
version=${version%-"$arch"-unknown-linux-gnu}
# a pre-release, 0.5.0-rc.1, sorts before 0.5.0 as 0.5.0~rc.1, in dpkg and rpm alike
package_version=$(printf '%s' "$version" | sed 's/-/~/')

appimagetool_version=1.9.1
runtime_version=20251108
case $arch in
    x86_64)
        appimagetool_sha256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
        runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
        ;;
    aarch64)
        appimagetool_sha256=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
        runtime_sha256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
        ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tar -xzf "$archive" -C "$tmp"
unpacked=$tmp/$name
[ -x "$unpacked/bin/ludwie" ] || { echo "linux.sh: $archive has no bin/ludwie" >&2; exit 1; }
desktop=$root/packaging/linux/ludwie-studio.desktop
desktop-file-validate "$desktop"

# the files as installed, under /usr
stage=$tmp/stage
mkdir -p "$stage/usr/bin" "$stage/usr/share/ludwie" "$stage/usr/share/applications" \
    "$stage/usr/share/icons/hicolor/scalable/apps" "$stage/usr/share/icons/hicolor/512x512/apps" \
    "$stage/usr/share/mime/packages" "$stage/usr/share/thumbnailers" "$stage/usr/share/doc/ludwie"
cp "$unpacked/bin/ludwie" "$unpacked/bin/ludwie-packs" "$stage/usr/bin/"
# the commands by their names before the rename, so that an assistant set up with /usr/bin/claudius keeps working
# (design 0031); the packages take the place of the claudius packages
ln -s ludwie "$stage/usr/bin/claudius"
ln -s ludwie-packs "$stage/usr/bin/claudius-packs"
cp -R "$unpacked/share/ludwie/web" "$stage/usr/share/ludwie/web"
cp "$desktop" "$stage/usr/share/applications/"
# the project files' type (.ludwie), which the desktop entry opens; the systems' own triggers bring it in
cp "$root/packaging/linux/ludwie-mime.xml" "$stage/usr/share/mime/packages/ludwie.xml"
# and their covers, which a file manager shows them by (`ludwie thumbnail`, run by the desktop's thumbnailer)
cp "$root/packaging/linux/ludwie.thumbnailer" "$stage/usr/share/thumbnailers/ludwie.thumbnailer"
cp "$root/packaging/icons/ludwie.svg" "$stage/usr/share/icons/hicolor/scalable/apps/ludwie.svg"
cp "$root/packaging/icons/ludwie-512.png" "$stage/usr/share/icons/hicolor/512x512/apps/ludwie.png"
for doc in README.md CHANGELOG.md LICENSE NOTICE; do
    if [ -f "$unpacked/$doc" ]; then cp "$unpacked/$doc" "$stage/usr/share/doc/ludwie/"; fi
done

summary="A beatmaker that makes songs the way a producer does"
description="ludwie picks sounds, writes drums, bass, chords and melodies with music theory, arranges them into a
song with builds and drops, mixes and masters it, listens to the result, and changes what it does not like. It
comes with a studio, a script language, a command line, and MCP tools for assistants."
mkdir -p "$out"

# Debian and Ubuntu
deb=$tmp/deb
cp -R "$stage" "$deb"
mkdir "$deb/DEBIAN"
{
    echo "Package: ludwie"
    echo "Version: $package_version"
    echo "Architecture: $deb_arch"
    echo "Maintainer: The ludwie authors <github@devlato.com>"
    echo "Installed-Size: $(du -sk "$stage" | cut -f 1)"
    echo "Depends: libc6 (>= 2.38), libasound2t64 | libasound2"
    echo "Recommends: ffmpeg"
    echo "Provides: claudius"
    echo "Conflicts: claudius"
    echo "Replaces: claudius"
    echo "Section: sound"
    echo "Priority: optional"
    echo "Homepage: https://ludwie.com"
    echo "Description: $summary"
    printf '%s\n' "$description" | sed 's/^/ /'
} > "$deb/DEBIAN/control"
dpkg-deb --build --root-owner-group "$deb" "$out/$name.deb" > /dev/null

# Fedora, openSUSE and the other rpm systems
top=$tmp/rpm
mkdir -p "$top/SPECS"
cat > "$top/SPECS/ludwie.spec" <<EOF
# the files are built already: nothing is compiled, stripped or split into debug packages
%global debug_package %{nil}
%global __os_install_post %{nil}
Name: ludwie
Version: $package_version
Release: 1
Summary: $summary
License: MIT
URL: https://ludwie.com
Provides: claudius = $package_version-1
Obsoletes: claudius < $package_version-1
Requires: alsa-lib
Requires: glibc >= 2.38
Recommends: ffmpeg

%description
$description

%install
cp -a "$stage/." %{buildroot}/

%files
/usr/bin/ludwie
/usr/bin/ludwie-packs
/usr/bin/claudius
/usr/bin/claudius-packs
/usr/share/ludwie
/usr/share/applications/ludwie-studio.desktop
/usr/share/mime/packages/ludwie.xml
/usr/share/thumbnailers/ludwie.thumbnailer
/usr/share/icons/hicolor/scalable/apps/ludwie.svg
/usr/share/icons/hicolor/512x512/apps/ludwie.png
%doc /usr/share/doc/ludwie
EOF
rpmbuild -bb --quiet --define "_topdir $top" --target "$arch" "$top/SPECS/ludwie.spec"
cp "$top"/RPMS/"$arch"/ludwie-*.rpm "$out/$name.rpm"

# the AppImage: the same files, and AppRun, which opens the studio when it is started without arguments or with a
# project to open
# GitHub's release downloads can answer with codes curl does not retry by itself, so every error is retried; the
# checksum still decides what is used
fetch() {
    curl -fsSL --proto '=https' --tlsv1.2 --retry 5 --retry-all-errors --retry-delay 5 -o "$1" "$2"
    echo "$3  $1" | sha256sum --check --strict --quiet
}
fetch "$tmp/appimagetool" \
    "https://github.com/AppImage/appimagetool/releases/download/$appimagetool_version/appimagetool-$arch.AppImage" \
    "$appimagetool_sha256"
fetch "$tmp/runtime" "https://github.com/AppImage/type2-runtime/releases/download/$runtime_version/runtime-$arch" \
    "$runtime_sha256"
chmod +x "$tmp/appimagetool"
appdir=$tmp/ludwie.AppDir
cp -R "$stage" "$appdir"
cp "$desktop" "$appdir/"
cp "$root/packaging/icons/ludwie-512.png" "$appdir/ludwie.png"
cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
case "${1-}" in
    "") set -- studio ;;
    *.ludwie | *.claudius) set -- studio "$@" ;;
esac
exec "$here/usr/bin/ludwie" "$@"
EOF
chmod +x "$appdir/AppRun"
# appimagetool is itself an AppImage: extracted instead of mounted, it needs no FUSE on the build machine
ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$tmp/appimagetool" --no-appstream --runtime-file "$tmp/runtime" \
    "$appdir" "$out/$name.AppImage" > /dev/null

for package in "$name.deb" "$name.rpm" "$name.AppImage"; do
    (cd "$out" && sha256sum "$package" > "$package.sha256")
done
echo "linux.sh: $out/$name.deb, .rpm and .AppImage"
