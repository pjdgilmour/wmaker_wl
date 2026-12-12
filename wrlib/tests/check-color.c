/* Compare the public libwraster ABI with the recorded C implementation. */
#include <stdio.h>
#include <X11/Xlib.h>
#include <wraster.h>

unsigned int reference_rgb_to_hsv(unsigned int rgb);
unsigned int reference_hsv_to_rgb(unsigned int hsv);

int main(void)
{
	unsigned int input;
	for (input = 0; input <= 0xffffff; input++) {
		RColor rgb = { input >> 16, input >> 8, input, 0xa5 };
		RHSVColor hsv;
		RRGBtoHSV(&rgb, &hsv);
		unsigned int result = ((unsigned int)hsv.hue << 16) | (hsv.saturation << 8) | hsv.value;
		if (result != reference_rgb_to_hsv(input)) {
			fprintf(stderr, "RGB mismatch for %#x\n", input);
			return 1;
		}
	}
	for (input = 0; input < (360u << 16); input++) {
		RHSVColor hsv = { input >> 16, input >> 8, input };
		RColor rgb = { 0, 0, 0, 0xa5 };
		RHSVtoRGB(&hsv, &rgb);
		unsigned int result = (rgb.red << 16) | (rgb.green << 8) | rgb.blue;
		if (result != reference_hsv_to_rgb(input) || rgb.alpha != 0xa5) {
			fprintf(stderr, "HSV or alpha mismatch for %#x\n", input);
			return 1;
		}
	}
	puts("All 16777216 RGB and 23592960 HSV colours match the C reference");
	return 0;
}
