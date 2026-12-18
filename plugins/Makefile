PREFIX ?= /usr
DESTDIR ?=
DATADIR ?= $(PREFIX)/share
LIBEXECDIR ?= $(PREFIX)/libexec/lunox/plugins
PLUGINDIR ?= $(DATADIR)/lunox/plugins
SCHEMA_DIR ?= $(DATADIR)/glib-2.0/schemas
CARGO ?= cargo

BINARY_PLUGINS = panel clock workspaces taskbar app-menu wallpaper switcher notifications audio network battery layout notification-menu tray separator
PLUGINS = $(BINARY_PLUGINS)
OLD_SCHEMA_FILES = org.lunox.lushell.gschema.xml
SCHEMA_FILES = $(wildcard */*.gschema.xml)

all: build

build:
	$(CARGO) build --release
	@for plugin in $(PLUGINS); do \
		if ls "$$plugin"/*.gschema.xml >/dev/null 2>&1; then \
			glib-compile-schemas --strict --dry-run "$$plugin" || exit 1; \
		fi; \
	done

test:
	$(CARGO) test

install:
	@for plugin in $(BINARY_PLUGINS); do \
		if [ ! -x "target/release/lunox-$$plugin" ]; then \
			echo "target/release/lunox-$$plugin is missing: run 'make' as your user before 'sudo make install'" >&2; \
			exit 1; \
		fi; \
	done
	for plugin in $(BINARY_PLUGINS); do \
		install -Dm755 "target/release/lunox-$$plugin" '$(DESTDIR)$(LIBEXECDIR)/'"lunox-$$plugin"; \
	done
	for plugin in $(PLUGINS); do \
		rm -rf '$(DESTDIR)$(PLUGINDIR)/'"$$plugin"; \
		install -d '$(DESTDIR)$(PLUGINDIR)/'"$$plugin"; \
		sed -e 's|@LIBEXECDIR@|$(LIBEXECDIR)|g' "$$plugin/$$plugin.desktop" > '$(DESTDIR)$(PLUGINDIR)/'"$$plugin/$$plugin.desktop"; \
		chmod 644 '$(DESTDIR)$(PLUGINDIR)/'"$$plugin/$$plugin.desktop"; \
		for file in "$$plugin"/*.ui "$$plugin"/*.css "$$plugin"/*.gschema.xml; do \
			if [ -f "$$file" ]; then install -m644 "$$file" '$(DESTDIR)$(PLUGINDIR)/'"$$plugin/"; fi; \
		done; \
		if ls "$$plugin"/*.gschema.xml >/dev/null 2>&1; then \
			glib-compile-schemas --strict '$(DESTDIR)$(PLUGINDIR)/'"$$plugin"; \
		fi; \
	done
	for schema in $(OLD_SCHEMA_FILES); do rm -f '$(DESTDIR)$(SCHEMA_DIR)/'"$$schema"; done
	install -d '$(DESTDIR)$(SCHEMA_DIR)'
	for schema in $(SCHEMA_FILES); do \
		install -m644 "$$schema" '$(DESTDIR)$(SCHEMA_DIR)/'"org.lunox.plugins.$$(basename "$$schema")"; \
	done
	@if [ -z '$(DESTDIR)' ]; then glib-compile-schemas '$(SCHEMA_DIR)'; fi

uninstall:
	for plugin in $(BINARY_PLUGINS); do rm -f '$(DESTDIR)$(LIBEXECDIR)/'"lunox-$$plugin"; done
	for plugin in $(PLUGINS); do rm -rf '$(DESTDIR)$(PLUGINDIR)/'"$$plugin"; done
	for schema in $(SCHEMA_FILES); do rm -f '$(DESTDIR)$(SCHEMA_DIR)/'"org.lunox.plugins.$$(basename "$$schema")"; done
	@if [ -z '$(DESTDIR)' ] && [ -d '$(SCHEMA_DIR)' ]; then glib-compile-schemas '$(SCHEMA_DIR)'; fi

.PHONY: all build test install uninstall
