#!/bin/sh
# Builds a Debian package of Lucent into target/deb.
#
#   tools/deb.sh            # or: make deb
#
# The libraries it depends on, and their versions, are read from the program
# itself, so build it on the oldest Debian it should run on.
#
# Needs dpkg-dev besides what Lucent itself needs to build.
set -eu
umask 022

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
id=com.sergiogimenez.Lucent
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
revision=${REVISION:-1}
arch=$(dpkg --print-architecture)

cargo build --release --locked

work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT INT TERM
pkg="$work/pkg"
doc="$pkg/usr/share/doc/lucent"

install -Dm755 target/release/lucent "$pkg/usr/bin/lucent"
install -Dm644 "data/$id.desktop" "$pkg/usr/share/applications/$id.desktop"
install -Dm644 "data/$id.svg" "$pkg/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "data/$id.metainfo.xml" "$pkg/usr/share/metainfo/$id.metainfo.xml"

mkdir -p "$doc"
{
    echo "Lucent: https://github.com/sergio-gimenez/lucent"
    echo
    cat LICENSE
    echo
    echo "The program includes MathJax (Apache License 2.0, full text in"
    echo "/usr/share/common-licenses/Apache-2.0) and Mermaid, under this license:"
    echo
    cat assets/web/mermaid/LICENSE
} >"$doc/copyright"

# dpkg-shlibdeps wants a source package around it.
mkdir -p "$work/src/debian"
printf 'Source: lucent\n\nPackage: lucent\nArchitecture: any\n' >"$work/src/debian/control"
depends=$(cd "$work/src" && dpkg-shlibdeps -O "$pkg/usr/bin/lucent" | sed -n 's/^shlibs:Depends=//p')
[ -n "$depends" ]

mkdir -p "$pkg/DEBIAN"
(cd "$pkg" && find usr -type f -print0 | sort -z | xargs -0 md5sum) >"$pkg/DEBIAN/md5sums"
cat >"$pkg/DEBIAN/control" <<CONTROL
Package: lucent
Version: $version-$revision
Architecture: $arch
Maintainer: Sergio Gimenez <sergio-gimenez@users.noreply.github.com>
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Depends: $depends
Recommends: fonts-inter
Section: editors
Priority: optional
Homepage: https://lucent.sergiogimenez.com
Description: simple, fast and beautiful Markdown editor for GNOME
 Lucent hides the Markdown marks while you write and draws math and
 diagrams in place, in a translucent window. It has four views (Write,
 Source, Split and Preview), LaTeX, Mermaid, six color schemes and
 optional vim motions.
CONTROL

mkdir -p target/deb
out="target/deb/lucent_$version-${revision}_$arch.deb"
dpkg-deb --root-owner-group --build "$pkg" "$out" >/dev/null
echo "$out"

# The same package under the fixed name that docs/install.sh downloads.
cp "$out" "target/deb/lucent_$arch.deb"
(cd target/deb && sha256sum "lucent_$arch.deb" >"lucent_$arch.deb.sha256")
