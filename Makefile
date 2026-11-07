PREFIX ?= /usr
DESTDIR ?=
CARGO ?= cargo

PLUGIN_FILES := manifest.json BenkeiWidget.qml i18n/en.json i18n/ja.json

.PHONY: build test install uninstall

build:
	$(CARGO) build --release --locked

test:
	$(CARGO) test --locked

install:
	install -Dm755 target/release/benkei $(DESTDIR)$(PREFIX)/bin/benkei
	install -Dm644 packaging/benkei.service $(DESTDIR)$(PREFIX)/lib/systemd/user/benkei.service
	install -Dm644 packaging/70-benkei.rules $(DESTDIR)$(PREFIX)/lib/udev/rules.d/70-benkei.rules
	install -Dm644 packaging/benkei-modules.conf $(DESTDIR)$(PREFIX)/lib/modules-load.d/benkei.conf
	install -Dm644 data/naginata.yaml $(DESTDIR)$(PREFIX)/share/benkei/naginata.yaml
	for f in $(PLUGIN_FILES); do \
		install -Dm644 omarchy-plugin/$$f $(DESTDIR)$(PREFIX)/share/benkei/omarchy-plugin/$$f; \
	done
	install -Dm644 LICENSE $(DESTDIR)$(PREFIX)/share/licenses/benkei/LICENSE

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/benkei \
		$(DESTDIR)$(PREFIX)/lib/systemd/user/benkei.service \
		$(DESTDIR)$(PREFIX)/lib/udev/rules.d/70-benkei.rules \
		$(DESTDIR)$(PREFIX)/lib/modules-load.d/benkei.conf
	rm -rf $(DESTDIR)$(PREFIX)/share/benkei $(DESTDIR)$(PREFIX)/share/licenses/benkei
