PREFIX ?= $(HOME)/.local

.PHONY: build run install uninstall test

build:
	cargo build --release

run:
	cargo run --release -- $(FILE)

test:
	cargo test

install: build
	install -Dm755 target/release/lucent $(PREFIX)/bin/lucent
	install -Dm644 data/com.sergiogimenez.Lucent.desktop $(PREFIX)/share/applications/com.sergiogimenez.Lucent.desktop
	install -Dm644 data/com.sergiogimenez.Lucent.svg $(PREFIX)/share/icons/hicolor/scalable/apps/com.sergiogimenez.Lucent.svg
	-update-desktop-database $(PREFIX)/share/applications
	-gtk-update-icon-cache -f -t $(PREFIX)/share/icons/hicolor

uninstall:
	rm -f $(PREFIX)/bin/lucent \
	      $(PREFIX)/share/applications/com.sergiogimenez.Lucent.desktop \
	      $(PREFIX)/share/icons/hicolor/scalable/apps/com.sergiogimenez.Lucent.svg
