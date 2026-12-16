#!/bin/sh
# Installs CrowMD, a Markdown editor for GNOME, on Debian 13 or newer:
#
#   curl -fsSL https://crowmd.sergiogimenez.com/install.sh | sh
#
# It downloads the latest .deb from GitHub, checks its SHA-256 and installs it
# with apt. Run it again to update. To remove CrowMD: sudo apt remove crowmd
set -eu

base=${CROWMD_BASE_URL:-https://github.com/sergio-gimenez/crowmd/releases/latest/download}
guide=https://crowmd.sergiogimenez.com/start/

fail() {
    echo "crowmd: $1" >&2
    echo "Other ways to install it: $guide" >&2
    exit 1
}

# In a function, so that a download cut short runs nothing.
main() {
    command -v apt-get >/dev/null || fail "this installer needs Debian, or a system based on it."
    arch=$(dpkg --print-architecture)
    [ "$arch" = amd64 ] || fail "there is no package for $arch yet, only for amd64."
    command -v curl >/dev/null || fail "curl is missing."

    if [ "$(id -u)" = 0 ]; then
        sudo=
    else
        command -v sudo >/dev/null || fail "run this as root, or install sudo."
        sudo=sudo
    fi

    dir=$(mktemp -d)
    trap 'rm -rf "${dir:?}"' EXIT
    trap 'exit 1' INT TERM
    chmod 755 "$dir" # apt reads the package as its own user

    deb=crowmd_amd64.deb
    echo "Downloading CrowMD..."
    curl -fsSL -o "$dir/$deb" "$base/$deb" || fail "couldn't download $base/$deb"
    curl -fsSL -o "$dir/$deb.sha256" "$base/$deb.sha256" || fail "couldn't download the checksum."
    (cd "$dir" && sha256sum --check --status "$deb.sha256") ||
        fail "the download doesn't match its checksum, so nothing was installed."

    echo "Installing $(dpkg-deb -f "$dir/$deb" Package Version | tr '\n' ' ')..."
    # One broken repository makes this fail, often one CrowMD doesn't need.
    $sudo apt-get update -qq ||
        echo "crowmd: apt couldn't refresh every repository (see above). Going on." >&2
    # This script is standard input; keep apt away from it.
    $sudo apt-get install -y "$dir/$deb" </dev/null ||
        fail "apt couldn't install it (see above). CrowMD needs Debian 13 or newer."

    echo "Done. Open CrowMD from your applications, or run: crowmd notes.md"
}

main "$@"
