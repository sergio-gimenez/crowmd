#!/bin/sh
# Builds a Debian package of CrowMD into target/deb.
#
#   tools/deb.sh            # or: make deb
#
# The libraries it depends on, and their versions, are read from the program
# itself, so build it on the oldest Debian it should run on.
#
# Needs dpkg-dev besides what CrowMD itself needs to build.
set -eu
umask 022

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
id=com.sergiogimenez.CrowMD
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
revision=${REVISION:-1}
arch=$(dpkg --print-architecture)

cargo build --release --locked

work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT INT TERM
pkg="$work/pkg"
doc="$pkg/usr/share/doc/crowmd"

install -Dm755 target/release/crowmd "$pkg/usr/bin/crowmd"
install -Dm644 "data/$id.desktop" "$pkg/usr/share/applications/$id.desktop"
install -Dm644 "data/$id.svg" "$pkg/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "data/$id.metainfo.xml" "$pkg/usr/share/metainfo/$id.metainfo.xml"

mkdir -p "$doc"
{
    echo "CrowMD: https://github.com/sergio-gimenez/crowmd"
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
printf 'Source: crowmd\n\nPackage: crowmd\nArchitecture: any\n' >"$work/src/debian/control"
depends=$(cd "$work/src" && dpkg-shlibdeps -O "$pkg/usr/bin/crowmd" | sed -n 's/^shlibs:Depends=//p')
[ -n "$depends" ]

mkdir -p "$pkg/DEBIAN"
(cd "$pkg" && find usr -type f -print0 | sort -z | xargs -0 md5sum) >"$pkg/DEBIAN/md5sums"
# It was called lucent up to 0.1.1; installing this one removes that one.
cat >"$pkg/DEBIAN/control" <<CONTROL
Package: crowmd
Version: $version-$revision
Architecture: $arch
Maintainer: Sergio Gimenez <sergio-gimenez@users.noreply.github.com>
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Depends: $depends
Recommends: fonts-inter
Section: editors
Priority: optional
Conflicts: lucent
Replaces: lucent
Homepage: https://crowmd.sergiogimenez.com
Description: simple, fast and beautiful Markdown editor for GNOME
 CrowMD hides the Markdown marks while you write and draws math and
 diagrams in place. It has four views (Write, Source, Split and Preview),
 LaTeX, Mermaid, six color schemes and optional vim motions.
CONTROL

mkdir -p target/deb
out="target/deb/crowmd_$version-${revision}_$arch.deb"
dpkg-deb --root-owner-group --build "$pkg" "$out" >/dev/null
echo "$out"

# The same package under the fixed name that docs/install.sh downloads.
cp "$out" "target/deb/crowmd_$arch.deb"
(cd target/deb && sha256sum "crowmd_$arch.deb" >"crowmd_$arch.deb.sha256")
