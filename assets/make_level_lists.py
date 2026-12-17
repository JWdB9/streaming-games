# Builds the Spanish level lists and the English dirty-words list.
# Usage: python -I make_level_lists.py <folder with dirty_en.txt> <StreamingGames\lists folder>
#
# Spanish levels are an approximation by word frequency (base_words_es.txt is in frequency
# order, most used first): the scrambled words are the 1,000 / 2,000 / 3,500 most used
# Spanish words, the valid guesses a larger band (2,500 / 5,000 / 8,000) so rounds have
# enough answers.
#
# Dirty: valid guesses = all common English words + single dirty words + sexy_words.txt;
# scrambled words = sexy_words.txt only (a hand-made list of sex/sexy words, next to this script). Source: List of Dirty, Naughty, Obscene, and Otherwise Bad Words
# (github.com/LDNOOBW, CC-BY 4.0), minus the slurs and abuse words in EXCLUDE.
import os, sys

src, out = sys.argv[1], sys.argv[2]

def read(name):
    return [l.strip() for l in open(os.path.join(out, name), encoding="utf-8") if l.strip()]

def write(name, items):
    open(os.path.join(out, name), "w", encoding="utf-8").write("\n".join(items) + "\n")

es = read("base_words_es.txt")  # frequency order
for level, base_n, valid_n in [("a1", 1000, 2500), ("a2", 2000, 5000), ("b1", 3500, 8000)]:
    write(f"base_words_es_{level}.txt", es[:base_n])
    write(f"words_es_{level}.txt", sorted(set(es[:valid_n])))
    print(f"es {level}: scramble {base_n}, valid {min(valid_n, len(es))}")

# Left out of the dirty list: racial, ethnic, homophobic and disability slurs, hate symbols,
# anything about children, rape, incest or animals, gore/shock sites and site names.
EXCLUDE = set("""
beaner beaners coons darkie faggot jigaboo jiggaboo jiggerboo negro nigga nigger pikey raghead
slanteye towelhead wetback honkey tranny shemale spastic bulldyke carpetmuncher fudgepacker
neonazi swastika nambla pedobear pedophile paedophile jailbait lolita shota daterape raping
rapist bestiality beastiality zoophilia incest goatse goatcx tubgirl acrotomophilia
vorarephilia coprolagnia coprophilia dolcett santorum bangbros bangbus thumbzilla voyeurweb
worldsex babeland goregasm
""".split())
common = set(read("words_common.txt"))
dirty = set()
for line in open(os.path.join(src, "dirty_en.txt"), encoding="utf-8"):
    w = line.strip().lower()
    if len(w) >= 3 and w.isascii() and w.isalpha() and w not in EXCLUDE:
        dirty.add(w)
here = os.path.dirname(os.path.abspath(__file__))
sexy = set(l.strip().lower() for l in open(os.path.join(here, "sexy_words.txt"), encoding="utf-8") if l.strip()) - EXCLUDE
write("words_dirty.txt", sorted((common | dirty | sexy) - EXCLUDE))
write("base_words_dirty.txt", sorted(w for w in sexy if len(w) >= 5))
print("dirty:", len(dirty | sexy), "words,", sum(len(w) >= 5 for w in sexy), "to scramble")
