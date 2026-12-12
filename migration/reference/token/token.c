/* WINGs/string.c wtokennext reference. The original allocates a zeroed
 * strlen(word)+1 buffer with wmalloc and returns an interior pointer through
 * next. Use a bounded caller-owned buffer and return its input offset instead
 * (zero for NULL). A short buffer truncates only the output. */
#include <stddef.h>

#define PRC_ALPHA	0
#define PRC_BLANK	1
#define PRC_ESCAPE	2
#define PRC_DQUOTE	3
#define PRC_EOS		4
#define PRC_SQUOTE	5

typedef struct {
	short nstate;
	short output;
} DFA;

static DFA mtable[9][6] = {
	{{3, 1}, {0, 0}, {4, 0}, {1, 0}, {8, 0}, {6, 0}},
	{{1, 1}, {1, 1}, {2, 0}, {3, 0}, {5, 0}, {1, 1}},
	{{1, 1}, {1, 1}, {1, 1}, {1, 1}, {5, 0}, {1, 1}},
	{{3, 1}, {5, 0}, {4, 0}, {1, 0}, {5, 0}, {6, 0}},
	{{3, 1}, {3, 1}, {3, 1}, {3, 1}, {5, 0}, {3, 1}},
	{{-1, -1}, {0, 0}, {0, 0}, {0, 0}, {0, 0}, {0, 0}},	/* final state */
	{{6, 1}, {6, 1}, {7, 0}, {6, 1}, {5, 0}, {3, 0}},
	{{6, 1}, {6, 1}, {6, 1}, {6, 1}, {5, 0}, {6, 1}},
	{{-1, -1}, {0, 0}, {0, 0}, {0, 0}, {0, 0}, {0, 0}},	/* final state */
};

size_t wm_token_next(const unsigned char *word, size_t len, unsigned char *dest, size_t capacity)
{
	size_t pos = 0, used = 0;
	int state, ctype;
	if (!word)
		len = 0;
	if (!dest)
		capacity = 0;

	state = 0;
	while (1) {
		if (pos >= len || word[pos] == 0)
			ctype = PRC_EOS;
		else if (word[pos] == '\\')
			ctype = PRC_ESCAPE;
		else if (word[pos] == '"')
			ctype = PRC_DQUOTE;
		else if (word[pos] == '\'')
			ctype = PRC_SQUOTE;
		else if (word[pos] == ' ' || word[pos] == '\t')
			ctype = PRC_BLANK;
		else
			ctype = PRC_ALPHA;

		if (mtable[state][ctype].output && used + 1 < capacity)
			dest[used++] = word[pos];
		state = mtable[state][ctype].nstate;
		pos++;
		if (mtable[state][0].output < 0) {
			break;
		}
	}

	if (capacity)
		dest[used] = 0;
	return ctype == PRC_EOS ? 0 : pos;
}
