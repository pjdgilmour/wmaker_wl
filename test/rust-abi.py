#!/usr/bin/env python3
"""Compare installed WUtil and wraster shared libraries against a C build."""
from ctypes import (CDLL, POINTER, Structure, byref, c_char_p, c_float, c_int,
                    c_uint, c_void_p, create_string_buffer, memmove, string_at)
from pathlib import Path
from random import Random
import sys


class Image(Structure):
    # Public prefix of RImage. The library owns and releases the allocation.
    _fields_ = [("data", c_void_p), ("width", c_int), ("height", c_int),
                ("format", c_int)]


def functions(folder):
    raster = CDLL(str(folder / "libwraster.so.6"))
    util = CDLL(str(folder / "libWUtil.so.5"))
    argv = POINTER(c_char_p)
    image = POINTER(Image)
    for func, ret, args in [
        (util.wtokensplit, None, (c_char_p, POINTER(argv), POINTER(c_int))),
        (util.wtokenfree, None, (argv, c_int)),
        (raster.RCreateImage, image, (c_uint, c_uint, c_int)),
        (raster.RFlipImage, image, (image, c_int)),
        (raster.RRotateImage, image, (image, c_float)),
        (raster.RScaleImage, image, (image, c_uint, c_uint)),
        (raster.RBlurImage, c_int, (image,)),
        (raster.RReleaseImage, None, (image,)),
        (raster.RCombineAlpha, None, (c_void_p, c_void_p) + (c_int,) * 6),
    ]:
        func.restype = ret
        func.argtypes = args

    def tokens(line):
        data = create_string_buffer(line)
        words, count = argv(), c_int()
        util.wtokensplit(data, byref(words), byref(count))
        try:
            return words[:count.value] if count.value else []
        finally:
            util.wtokenfree(words, count)

    def transform(src, width, height, alpha, mode):
        source = raster.RCreateImage(width, height, alpha)
        assert source
        memmove(source.contents.data, src, len(src))
        try:
            result = (raster.RFlipImage(source, mode) if mode < 4
                      else raster.RRotateImage(source, mode))
            assert result
            try:
                im = result.contents
                assert im.width * im.height == width * height
                return im.width, im.height, im.format, string_at(im.data, len(src))
            finally:
                raster.RReleaseImage(result)
        finally:
            raster.RReleaseImage(source)

    def alpha(src, offset, channels, opacity):
        # Include overlap, padding and an untouched guard on both sides.
        buf = create_string_buffer(src)
        raster.RCombineAlpha(byref(buf, 8), byref(buf, offset), channels == 4,
                             5, 3, 3, 2, opacity)
        return buf.raw

    def filter_image(data, width, height, alpha, target):
        src = raster.RCreateImage(width, height, alpha)
        assert src
        try:
            memmove(src.contents.data, data, len(data))
            if target is None:
                assert raster.RBlurImage(src) == 1
                return string_at(src.contents.data, len(data))
            dst = raster.RScaleImage(src, *target)
            assert dst
            try:
                im = dst.contents
                assert (im.width, im.height) == target
                assert im.format == src.contents.format
                assert string_at(src.contents.data, len(data)) == data
                return string_at(im.data, im.width * im.height * (3 + alpha))
            finally:
                raster.RReleaseImage(dst)
        finally:
            raster.RReleaseImage(src)

    return tokens, transform, alpha, filter_image


def compare(before, after):
    old = functions(before)
    new = functions(after)
    rng = Random(960)
    for i in range(1000):
        command = bytes(rng.choices(b'abc\t  /%"\\\'0' + "á".encode(), k=i % 85))
        assert old[0](command) == new[0](command), command
        data = rng.randbytes(160)
        args = data, (7, 8, 9, 88)[i % 4], rng.choice((3, 4)), i % 256
        assert old[2](*args) == new[2](*args), i
    for w, h in [(1, 1), (1, 9), (9, 1), (15, 18), (64, 64), (257, 127)]:
        for alpha in (0, 1):
            data = rng.randbytes(w * h * (3 + alpha))
            for mode in (0, 1, 2, 3, 90, 180, 270):
                args = data, w, h, alpha, mode
                assert old[1](*args) == new[1](*args), (w, h, alpha, mode)
    for i in range(1000):
        w, h, alpha = rng.randint(3, 128), rng.randint(3, 128), i % 2
        data = rng.randbytes(w * h * (3 + alpha))
        args = data, w, h, alpha, (rng.randint(1, 192), rng.randint(1, 192))
        assert old[3](*args) == new[3](*args), args[1:]
        # Subsequent filtered rows in the original C read outside the scratch
        # allocation. Restrict this differential test to the defined domain.
        args = data[:w * 3 * (3 + alpha)], w, 3, alpha, None
        assert old[3](*args) == new[3](*args), args[1:]
    print("4,084 public ABI comparisons passed")


if __name__ == "__main__":
    compare(*(Path(path).resolve() for path in sys.argv[1:]))
