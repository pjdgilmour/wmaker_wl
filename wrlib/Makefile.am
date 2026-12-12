## automake input file for wrlib

SUBDIRS = . po
DIST_SUBDIRS = $(SUBDIRS) tests

dist-hook:
	rm -f $(distdir)/tests/Makefile

AUTOMAKE_OPTIONS =

EXTRA_DIST = tests

lib_LTLIBRARIES = libwraster.la

libwraster_la_LDFLAGS = -version-info @WRASTER_VERSION@

CLEANFILES = wraster.h wraster-color.s wraster-gradient.s wraster-alpha.s wraster-transform.s wraster-scale.s wraster-blur.s wraster-bevel.s
EXTRA_DIST += wraster.h.in

if HAVE_LD_VERSION_SCRIPT
libwraster_la_LDFLAGS += -Wl,--version-script=libwraster.map
EXTRA_libwraster_la_DEPENDENCIES = libwraster.map
CLEANFILES += libwraster.map
endif

BUILT_SOURCES = wraster.h
nodist_include_HEADERS = wraster.h

libwraster_la_SOURCES = 	\
	imgformat.h 	\
	raster.c 	\
	alpha_combine.c \
	draw.c		\
	color.c		\
	load.c 		\
	save.c		\
	gradient.c 	\
	xpixmap.c	\
	convert.h 	\
	convert.c 	\
	context.c 	\
	misc.c 		\
	scale.c		\
	scale.h		\
	rotate.c	\
	rotate.h	\
	flip.c		\
	convolve.c	\
	save_xpm.c	\
	wr_i18n.h	\
	xutil.c		\
	xutil.h		\
	load_ppm.c

if USE_GIF
libwraster_la_SOURCES += load_gif.c
endif

if USE_JPEG
libwraster_la_SOURCES += load_jpeg.c
libwraster_la_SOURCES += save_jpeg.c
endif

if USE_JXL
libwraster_la_SOURCES += load_jxl.c
endif

if USE_PNG
libwraster_la_SOURCES += load_png.c
libwraster_la_SOURCES += save_png.c
endif

if USE_TIFF
libwraster_la_SOURCES += load_tiff.c
endif

if USE_XPM
libwraster_la_SOURCES += load_xpm.c
else
libwraster_la_SOURCES += load_xpm_normalized.c
endif

if USE_WEBP
libwraster_la_SOURCES += load_webp.c
endif

if USE_MAGICK
libwraster_la_SOURCES += load_magick.c
endif

AM_CFLAGS = @MAGICKFLAGS@
# Let libtool assemble the same position-independent Rust code for its shared
# and static libraries. Both keep the public struct-based C entry points.
color_dir = $(top_srcdir)/rust/color-rs
nodist_libwraster_la_SOURCES = wraster-color.s wraster-gradient.s wraster-alpha.s wraster-transform.s wraster-scale.s wraster-blur.s wraster-bevel.s
wraster-color.s: $(color_dir)/src/lib.rs $(color_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name color_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(color_dir)/src/lib.rs

gradient_dir = $(top_srcdir)/rust/gradient-rs
wraster-gradient.s: $(gradient_dir)/src/lib.rs $(gradient_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name gradient_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(gradient_dir)/src/lib.rs

scale_dir = $(top_srcdir)/rust/scale-rs
wraster-scale.s: $(scale_dir)/src/lib.rs $(scale_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name scale_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(scale_dir)/src/lib.rs

blur_dir = $(top_srcdir)/rust/blur-rs
wraster-blur.s: $(blur_dir)/src/lib.rs $(blur_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name blur_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(blur_dir)/src/lib.rs

bevel_dir = $(top_srcdir)/rust/bevel-rs
wraster-bevel.s: $(bevel_dir)/src/lib.rs $(bevel_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name bevel_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(bevel_dir)/src/lib.rs

alpha_dir = $(top_srcdir)/rust/alpha-rs
wraster-alpha.s: $(alpha_dir)/src/lib.rs $(alpha_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name alpha_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(alpha_dir)/src/lib.rs

transform_dir = $(top_srcdir)/rust/transform-rs
wraster-transform.s: $(transform_dir)/src/lib.rs $(transform_dir)/src/port.rs
	$(AM_V_GEN)$(RUSTC) --edition=2024 --crate-name transform_rs --crate-type=lib \
	  -C opt-level=3 -C relocation-model=pic -C panic=abort --emit=asm \
	  $(if $(RUST_TARGET),--target $(RUST_TARGET)) -o $@ $(transform_dir)/src/lib.rs

AM_CPPFLAGS = -I$(bevel_dir)/include -I$(scale_dir)/include -I$(blur_dir)/include -I$(transform_dir)/include -I$(alpha_dir)/include -I$(gradient_dir)/include -I$(color_dir)/include $(DFLAGS) @HEADER_SEARCH_PATH@

libwraster_la_LIBADD = @LIBRARY_SEARCH_PATH@ @GFXLIBS@ @MAGICKLIBS@ @XLIBS@ @LIBXMU@ -lm

pkgconfigdir = $(libdir)/pkgconfig
pkgconfig_DATA = wrlib.pc

DISTCLEANFILES = $(pkgconfig_DATA)

wrlib.pc: Makefile
	@echo "Generating $@"
	@echo 'Name: wrlib' > $@
	@echo 'Description: Image manipulation and conversion library' >> $@
	@echo 'Version: $(VERSION)' >> $@
	@echo 'Libs: $(lib_search_path) -lwraster' >> $@
	@echo 'Libs.private: $(GFXLIBS) $(MAGICKLIBS) $(XLIBS) -lm' >> $@
	@echo 'Cflags: $(inc_search_path)' >> $@

wraster.h: wraster.h.in $(top_builddir)/config.h
	$(AM_V_GEN)$(top_srcdir)/script/replace-ac-keywords.sh \
		--header "$(top_builddir)/config.h" \
		--filter "USE_XSHM" \
		-o $@  $<


if HAVE_LD_VERSION_SCRIPT
libwraster.map: $(nodist_include_HEADERS) $(top_srcdir)/script/generate-mapfile-from-header.sh
	$(AM_V_GEN)$(top_srcdir)/script/generate-mapfile-from-header.sh \
		-n LIBWRASTER -v $(WRASTER_VERSION) $<  >  $@
endif

check_PROGRAMS = wraster-color-test
wraster_color_test_SOURCES = tests/check-color.c ../migration/reference/color/color.c
wraster_color_test_CPPFLAGS = -I$(top_builddir)/wrlib @XCFLAGS@ \
	-Dwr_rgb_to_hsv=reference_rgb_to_hsv -Dwr_hsv_to_rgb=reference_hsv_to_rgb
wraster_color_test_LDADD = libwraster.la
check-local: wraster-color-test$(EXEEXT)
	./wraster-color-test$(EXEEXT)
