PREFIX ?= $(HOME)/.local

.PHONY: build run install uninstall test docs docs-serve shots deb

build:
	cargo build --release

run:
	cargo run --release -- $(FILE)

test:
	cargo test

# A Debian package, in target/deb. Install it with: sudo apt install ./target/deb/lucent_amd64.deb
deb:
	tools/deb.sh

# The website, built into public/ with the Zensical that docs/requirements.txt pins.
docs: .venv-docs
	.venv-docs/bin/zensical build --strict

docs-serve: .venv-docs
	.venv-docs/bin/zensical serve

.venv-docs: docs/requirements.txt
	python3 -m venv .venv-docs
	.venv-docs/bin/pip install --quiet -r docs/requirements.txt
	touch .venv-docs

# Every screenshot in docs/assets, taken from a debug build.
shots:
	tools/shots/shots.sh

install: build
	install -Dm755 target/release/lucent $(PREFIX)/bin/lucent
	install -Dm644 data/com.sergiogimenez.Lucent.desktop $(PREFIX)/share/applications/com.sergiogimenez.Lucent.desktop
	install -Dm644 data/com.sergiogimenez.Lucent.svg $(PREFIX)/share/icons/hicolor/scalable/apps/com.sergiogimenez.Lucent.svg
	install -Dm644 data/com.sergiogimenez.Lucent.metainfo.xml $(PREFIX)/share/metainfo/com.sergiogimenez.Lucent.metainfo.xml
	-update-desktop-database $(PREFIX)/share/applications
	-gtk-update-icon-cache -f -t $(PREFIX)/share/icons/hicolor

uninstall:
	rm -f $(PREFIX)/bin/lucent \
	      $(PREFIX)/share/applications/com.sergiogimenez.Lucent.desktop \
	      $(PREFIX)/share/metainfo/com.sergiogimenez.Lucent.metainfo.xml \
	      $(PREFIX)/share/icons/hicolor/scalable/apps/com.sergiogimenez.Lucent.svg
