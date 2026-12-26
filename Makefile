# Usage:  make && sudo make install          (into /usr/local)
#         make install PREFIX=~/.local       (current user only)
# Packagers can set PREFIX, DESTDIR and CARGO_FLAGS (for example --offline).

ID      := io.github.irondead5.Vetrata
PREFIX  ?= /usr/local
DESTDIR ?=
CARGO   ?= cargo
CARGO_FLAGS ?=

TARGET  := $(or $(CARGO_TARGET_DIR),target)
BIN     := $(TARGET)/release/vetrata
OUT     := build
LINGUAS := $(shell cat po/LINGUAS)
SIZES   := 16 24 32 48 64 128 256 512
PO      := $(LINGUAS:%=po/%.po)
MO      := $(LINGUAS:%=$(OUT)/locale/%/LC_MESSAGES/vetrata.mo)
SHARE   := $(DESTDIR)$(PREFIX)/share

.PHONY: all bin data check install uninstall pot clean

all: bin data

bin:
	$(CARGO) build --release $(CARGO_FLAGS)

data: $(MO) $(OUT)/$(ID).desktop $(OUT)/$(ID).metainfo.xml

$(OUT)/locale/%/LC_MESSAGES/vetrata.mo: po/%.po
	@mkdir -p $(@D)
	msgfmt --check -o $@ $<

$(OUT)/$(ID).desktop: data/$(ID).desktop.in $(PO) po/LINGUAS
	@mkdir -p $(@D)
	msgfmt --desktop --template=$< -d po -o $@

$(OUT)/$(ID).metainfo.xml: data/$(ID).metainfo.xml.in $(PO) po/LINGUAS
	@mkdir -p $(@D)
	msgfmt --xml --template=$< -d po -o $@

check: data
	$(CARGO) test $(CARGO_FLAGS)
	desktop-file-validate $(OUT)/$(ID).desktop
	appstreamcli validate --no-net $(OUT)/$(ID).metainfo.xml

# Does not build the program, so that it can run as root after `make`.
install: data
	install -Dm755 $(BIN) $(DESTDIR)$(PREFIX)/bin/vetrata
	install -Dm644 $(OUT)/$(ID).desktop $(SHARE)/applications/$(ID).desktop
	install -Dm644 $(OUT)/$(ID).metainfo.xml $(SHARE)/metainfo/$(ID).metainfo.xml
	for s in $(SIZES); do \
	  install -Dm644 data/icons/$${s}x$$s/$(ID).png \
	    $(SHARE)/icons/hicolor/$${s}x$$s/apps/$(ID).png || exit 1; \
	done
	for l in $(LINGUAS); do \
	  install -Dm644 $(OUT)/locale/$$l/LC_MESSAGES/vetrata.mo \
	    $(SHARE)/locale/$$l/LC_MESSAGES/vetrata.mo || exit 1; \
	done
	install -Dm644 LICENSE $(SHARE)/licenses/vetrata/LICENSE

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/vetrata
	rm -f $(SHARE)/applications/$(ID).desktop $(SHARE)/metainfo/$(ID).metainfo.xml
	rm -f $(foreach s,$(SIZES),$(SHARE)/icons/hicolor/$(s)x$(s)/apps/$(ID).png)
	rm -f $(LINGUAS:%=$(SHARE)/locale/%/LC_MESSAGES/vetrata.mo)
	rm -f $(SHARE)/licenses/vetrata/LICENSE

# Collects the texts again and brings every translation up to date.
pot:
	xgettext --files-from=po/POTFILES --from-code=UTF-8 --add-comments=Translators \
	  --keyword=gettext --keyword=ngettext:1,2 --keyword=N_ \
	  --package-name=vetrata --copyright-holder=irondead5 \
	  --msgid-bugs-address=https://github.com/irondead5/vetrata/issues \
	  -o po/vetrata.pot
	for l in $(LINGUAS); do msgmerge --quiet --update --backup=none po/$$l.po po/vetrata.pot; done

clean:
	rm -rf $(OUT)
	$(CARGO) clean
