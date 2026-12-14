## Process this file with automake to produce Makefile.in

AUTOMAKE_OPTIONS =

BUILT_SOURCES = config-paths.h

DISTCLEANFILES = config-paths.h

config.h: config-paths.h

config-paths.h: Makefile
	@echo "Generating $@"
	@echo '/* this is a generated file - do not edit */' > $@
	@echo '' >> $@
	@echo '/* define where the translations are stored */' >> $@
	@echo '#define LOCALEDIR "$(localedir)"' >> $@
	@echo '' >> $@
	@echo '/* define an extra path for pixmaps */' >> $@
	@echo '#define PIXMAPDIR "$(pixmapdir)"' >> $@
	@echo '' >> $@
	@echo '/* where shared data is stored */' >> $@
	@echo '#define PKGDATADIR "$(datadir)/$(PACKAGE_TARNAME)"' >> $@
	@echo '' >> $@
	@echo '/* where the global defaults are stored */' >> $@
	@echo '#define PKGCONFDIR "$(pkgconfdir)"' >> $@
	@echo '' >> $@
	@echo '/* where the user data root is located */' >> $@
	@echo '#define GSUSER_SUBDIR "GNUstep"' >> $@
	@echo '' >> $@
	@echo '/* where the user defaults are stored */' >> $@
	@echo '#define DEFAULTS_SUBDIR "Defaults"' >> $@
	@echo '' >> $@
	@echo '/* where the user data are stored */' >> $@
	@echo '#define USERDATA_SUBDIR "Library"' >> $@

ACLOCAL_AMFLAGS = -I m4

# Improve coverage in 'make distcheck' by checking that translations work
AM_DISTCHECK_CONFIGURE_FLAGS = --enable-silent-rules LINGUAS='*'


SUBDIRS = wrlib WINGs src util po WindowMaker wmlib WPrefs.app doc
DIST_SUBDIRS = $(SUBDIRS) test

EXTRA_DIST = TODO BUGS BUGFORM FAQ INSTALL \
	INSTALL-WMAKER README.i18n README.definable-cursor \
	The-perfect-Window-Maker-patch.txt \
	README COPYING.WTFPL autogen.sh \
	email-clients.txt checkpatch.pl update-changelog.pl \
	script/check-cmdline-options-doc.sh \
	script/check-translation-sources.sh \
	script/check-wmaker-loaddef-callbacks.sh \
	script/generate-html-from-man.sh \
	script/generate-mapfile-from-header.sh \
	script/generate-po-from-template.sh \
	script/generate-txt-from-texi.sh \
	script/nested-func-to-macro.sh \
	script/replace-ac-keywords.sh \
	script/replace-generated-content.sh

# Sources for the shared geometry library and the optional Wayland executable.
EXTRA_DIST += Makefile.wayland test/wayland-rootmenu.py test/rust-abi.py test/wayland-convertfonts.py test/wayland-session.py test/wayland-desktop.py test/wayland-defaults.py test/wayland-iconset.py test/wayland-style.py test/wayland-wmconfig.py test/wayland-outputs.py test/wayland-hidpi.py test/wayland-selection.py rust/MAP.md rust/HANDOFF.md rust/research/backend.md rust/research/defaults.md rust/research/icons.md \
    test/wayland-smoke.py rust/geometry-rs/Cargo.toml rust/geometry-rs/Cargo.lock \
    migration/reference/geometry.c migration/reference/inputs.jsonl \
    rust/geometry-rs/rust-anything.json rust/geometry-rs/cases.jsonl \
    rust/geometry-rs/recorded-from.json rust/geometry-rs/include/geometry_rs.h \
    rust/geometry-rs/src/lib.rs rust/geometry-rs/src/port.rs \
    migration/reference/color/color.c migration/reference/color/inputs.jsonl \
    rust/color-rs/Cargo.toml rust/color-rs/Cargo.lock rust/color-rs/rust-anything.json \
    rust/color-rs/cases.jsonl rust/color-rs/recorded-from.json rust/color-rs/include/color_rs.h \
    rust/color-rs/src/lib.rs rust/color-rs/src/port.rs \
    migration/reference/yard/yard.c migration/reference/yard/inputs.jsonl \
    rust/yard-rs/Cargo.toml rust/yard-rs/Cargo.lock rust/yard-rs/rust-anything.json \
    rust/yard-rs/cases.jsonl rust/yard-rs/recorded-from.json rust/yard-rs/include/yard_rs.h \
    rust/yard-rs/src/lib.rs rust/yard-rs/src/port.rs \
    migration/reference/snap/snap.c migration/reference/snap/inputs.jsonl \
    rust/snap-rs/Cargo.toml rust/snap-rs/Cargo.lock rust/snap-rs/rust-anything.json \
    rust/snap-rs/cases.jsonl rust/snap-rs/recorded-from.json rust/snap-rs/include/snap_rs.h \
    rust/snap-rs/src/lib.rs rust/snap-rs/src/port.rs \
    migration/reference/resistance/resistance.c migration/reference/resistance/inputs.jsonl \
    rust/resistance-rs/Cargo.toml rust/resistance-rs/Cargo.lock rust/resistance-rs/rust-anything.json \
    rust/resistance-rs/cases.jsonl rust/resistance-rs/recorded-from.json rust/resistance-rs/include/resistance_rs.h \
    rust/resistance-rs/src/lib.rs rust/resistance-rs/src/port.rs \
    migration/reference/gradient/gradient.c migration/reference/gradient/inputs.jsonl \
    rust/gradient-rs/Cargo.toml rust/gradient-rs/Cargo.lock rust/gradient-rs/rust-anything.json \
    rust/gradient-rs/cases.jsonl rust/gradient-rs/recorded-from.json rust/gradient-rs/include/gradient_rs.h \
    rust/gradient-rs/src/lib.rs rust/gradient-rs/src/port.rs \
    migration/reference/scale/scale.c migration/reference/scale/inputs.jsonl \
    rust/scale-rs/Cargo.toml rust/scale-rs/Cargo.lock rust/scale-rs/rust-anything.json \
    rust/scale-rs/cases.jsonl rust/scale-rs/recorded-from.json rust/scale-rs/include/scale_rs.h \
    rust/scale-rs/src/lib.rs rust/scale-rs/src/port.rs \
    migration/reference/blur/blur.c migration/reference/blur/inputs.jsonl \
    rust/blur-rs/Cargo.toml rust/blur-rs/Cargo.lock rust/blur-rs/rust-anything.json \
    rust/blur-rs/cases.jsonl rust/blur-rs/recorded-from.json rust/blur-rs/include/blur_rs.h \
    rust/blur-rs/src/lib.rs rust/blur-rs/src/port.rs \
    migration/reference/clip/clip.c migration/reference/clip/inputs.jsonl \
    rust/clip-rs/Cargo.toml rust/clip-rs/Cargo.lock rust/clip-rs/rust-anything.json \
    rust/clip-rs/cases.jsonl rust/clip-rs/recorded-from.json rust/clip-rs/include/clip_rs.h \
    rust/clip-rs/src/lib.rs rust/clip-rs/src/port.rs \
    migration/reference/bevel/bevel.c migration/reference/bevel/inputs.jsonl \
    rust/bevel-rs/Cargo.toml rust/bevel-rs/Cargo.lock rust/bevel-rs/rust-anything.json \
    rust/bevel-rs/cases.jsonl rust/bevel-rs/recorded-from.json rust/bevel-rs/include/bevel_rs.h \
    rust/bevel-rs/src/lib.rs rust/bevel-rs/src/port.rs \
    migration/reference/alpha/alpha.c migration/reference/alpha/inputs.jsonl \
    rust/alpha-rs/Cargo.toml rust/alpha-rs/Cargo.lock rust/alpha-rs/rust-anything.json \
    rust/alpha-rs/cases.jsonl rust/alpha-rs/recorded-from.json rust/alpha-rs/include/alpha_rs.h \
    rust/alpha-rs/src/lib.rs rust/alpha-rs/src/port.rs \
    migration/reference/transform/transform.c migration/reference/transform/inputs.jsonl \
    rust/transform-rs/Cargo.toml rust/transform-rs/Cargo.lock rust/transform-rs/rust-anything.json \
    rust/transform-rs/cases.jsonl rust/transform-rs/recorded-from.json rust/transform-rs/include/transform_rs.h \
    rust/transform-rs/src/lib.rs rust/transform-rs/src/port.rs \
    migration/reference/token/token.c migration/reference/token/inputs.jsonl \
    rust/token-rs/Cargo.toml rust/token-rs/Cargo.lock rust/token-rs/rust-anything.json \
    rust/token-rs/cases.jsonl rust/token-rs/recorded-from.json rust/token-rs/include/token_rs.h \
    rust/token-rs/src/lib.rs rust/token-rs/src/port.rs \
    rust/RULES.md rust/clip-rs/README.md rust/bevel-rs/README.md \
    rust/scale-rs/README.md rust/blur-rs/README.md rust/transform-rs/include/wraster_transform.h \
    rust/wmaker-wayland/Cargo.toml rust/wmaker-wayland/Cargo.lock \
    rust/wmaker-wayland/LICENSE-Smithay rust/wmaker-wayland/LICENSE-SCTK \
    $(patsubst $(srcdir)/%,%,$(wildcard $(srcdir)/rust/wmaker-wayland/src/*.rs \
        $(srcdir)/rust/wmaker-wayland/src/bin/*.rs $(srcdir)/rust/wmaker-wayland/src/bin/wprefs/*.rs $(srcdir)/rust/wmaker-wayland/src/handlers/*.rs $(srcdir)/rust/wmaker-wayland/src/grabs/*.rs))

.PHONY: wayland
wayland:
	WMAKER_VERSION="$(VERSION)" PKG_CONFIG_PATH="$(PKG_CONFIG_PATH)" $(CARGO) build --bins --locked --release $(WAYLAND_CARGO_FLAGS) --manifest-path "$(top_srcdir)/rust/wmaker-wayland/Cargo.toml" --target-dir "$(abs_builddir)/wayland-target" $(if $(RUST_TARGET),--target $(RUST_TARGET))

if BUILD_WAYLAND
all-local: wayland

wayland_programs = wmaker-wayland wprefs-wayland wmiv-wayland wmsetbg-wayland wdread wdwrite geticonset seticons getstyle-wayland setstyle-wayland wmmenugen-wayland convertfonts
install-exec-local: wayland
	$(MKDIR_P) "$(DESTDIR)$(bindir)"
	@for program in $(wayland_programs); do \
		$(INSTALL_PROGRAM) "$(abs_builddir)/wayland-target/$(if $(RUST_TARGET),$(RUST_TARGET)/)release/$$program" "$(DESTDIR)$(bindir)/$$program" || exit 1; \
	done

uninstall-local:
	@for program in $(wayland_programs); do rm -f "$(DESTDIR)$(bindir)/$$program" || exit 1; done
endif

clean-local:
	rm -rf "$(abs_builddir)/wayland-target"


.PHONY:	coverage-reset coverage

if USE_LCOV
coverage-reset:
	find . -type f -name '*.gcda' -exec rm -f '{}' ';'
	lcov --directory . --zerocounters

coverage:
	rm -rf coverage @lcov_output_directory@
	-mkdir -p coverage @lcov_output_directory@
	lcov --compat-libtool --capture --directory . --output-file coverage/coverage.info
	genhtml --output-directory @lcov_output_directory@ coverage/coverage.info
endif

################################################################################
# Section for the I18N processing
################################################################################

# make update-lang PO=<lang>
# ==========================
# Update the PO files against the POT file in all the translation sub-directories
#
# We do not use an automatic recursive target from Automake (AM_EXTRA_RECURSIVE_TARGETS)
# because we want to check only once that the variable PO was defined; the added bonus
# being that we do not process all directories but only the related ones, which is
# faster and a lot less verbose

update-lang:
if HAVE_XGETTEXT
	@if echo "$(PO)" | grep -v '^[a-z][a-z]\(_[A-Z][A-Z]\)\?$$' > /dev/null ; then \
	  echo "Error: invalid value \"$(PO)\" for update-lang, use PO=<lang>" >&2 ; exit 1 ; \
	fi ; \
	for subdir in $(SUBDIRS_PO); do \
	  ($(am__cd) $$subdir && $(MAKE) $(AM_MAKEFLAGS) update-lang || exit $$?); \
	done

SUBDIRS_PO = wrlib/po WINGs/po po util/po WPrefs.app/po
else
	@echo "Error: the program 'xgettext' was not found by configure, it is mandatory for this operation" >&2 ; exit 1
endif

.PHONY: update-lang

################################################################################
# Section related to generating HTML content for the website
################################################################################

if WITH_WEB_REPO

SUBDIRS_WEB = doc

website:
	@for subdir in $(SUBDIRS_WEB); do \
	  ($(am__cd) $$subdir && $(MAKE) $(AM_MAKEFLAGS) website || exit $$?); \
	done

endif

.PHONY: website

################################################################################
# Section for the automated checks
################################################################################

# Create a 'silent-rule' for our make check the same way automake does
AM_V_CHKOPTS = $(am__v_CHKOPTS_$(V))
am__v_CHKOPTS_  = $(am__v_CHKOPTS_$(AM_DEFAULT_VERBOSITY))
am__v_CHKOPTS_0 = @echo "  CHK      $@" ;
am__v_CHKOPTS_1 =

check-local: configure-documentation

configure-documentation:
	$(AM_V_CHKOPTS)$(top_srcdir)/script/check-cmdline-options-doc.sh \
		--program "$(top_srcdir)/configure" --text-doc "$(top_srcdir)/INSTALL-WMAKER" \
		--ignore-prg 'with-PACKAGE,without-PACKAGE # only template names from Autoconf' \
		--ignore-prg 'program-prefix,program-suffix,program-transform-name # in INSTALL' \
		--ignore-prg 'version,quiet,srcdir,build,host,cache-file,no-create # in INSTALL' \
		--ignore-prg 'enable-silent-rules,disable-silent-rules # should be in INSTALL' \
		--ignore-prg 'enable-dependency-tracking,disable-dependency-tracking # in INSTALL' \
		--ignore-prg 'enable-shared,enable-static # should be in INSTALL' \
		--ignore-prg 'disable-option-checking,enable-fast-install # should be in INSTALL' \
		--ignore-prg 'disable-libtool-lock,with-pic,with-gnu-ld,with-sysroot # for libtool' \
		--ignore-prg 'runstatedir #new in autoconf 2.70, backported in Debian' \
		--ignore-prg 'with-aix-soname # new in libtool 2.4.4 up to 2.5.2' \
		--ignore-prg 'enable-aix-soname # renamed in libtool 2.5.3' \
		--ignore-prg 'enable-pic # new in libtool 2.5.3' \
		--ignore-prg 'enable-cxx-stdlib # new in libtool 2.6.0' \
		--ignore-prg 'with-x # no use, it would not work without X'

.PHONY: configure-documentation
