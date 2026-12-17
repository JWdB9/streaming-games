# Builds the extra word lists from downloaded sources.
# Usage: python -I make_lists.py <folder with en_50k.txt, es_50k.txt, es_dict.json> <StreamingGames\lists folder>
#  words_common.txt   English words that are both in ENABLE (words.txt) and in the 50k most-used words
#  base_words.txt     the 20k most-used of those (the English words that get scrambled)
#  words_es.txt       Spanish words in the 50k most-used that are also in the Spanish dictionary
#  base_words_es.txt  the 10k most-used of those (the ones that get scrambled)
# Accents are dropped (canción -> cancion); ñ is kept as its own letter.
import json, sys, os, unicodedata

src, out = sys.argv[1], sys.argv[2]

def freq(path):
    words = []
    for line in open(path, encoding="utf-8"):
        parts = line.split()
        if parts:
            words.append(parts[0].lower())
    return words

def plain(w):
    # Strip accents but keep ñ.
    w = w.replace("ñ", "\0")
    w = "".join(c for c in unicodedata.normalize("NFD", w) if unicodedata.category(c) != "Mn")
    return w.replace("\0", "ñ")

def ok(w, letters):
    return 3 <= len(w) <= 12 and all(c in letters for c in w)

az = set("abcdefghijklmnopqrstuvwxyz")
enable = set(l.strip() for l in open(os.path.join(out, "words.txt"), encoding="utf-8"))
en = [w for w in freq(os.path.join(src, "en_50k.txt")) if ok(w, az) and w in enable]
open(os.path.join(out, "words_common.txt"), "w", encoding="utf-8").write("\n".join(sorted(set(en))) + "\n")
# The 20k most-used of those, most used first: the English words that get scrambled.
seen_en, base_en = set(), []
for w in en:
    if w not in seen_en:
        seen_en.add(w)
        base_en.append(w)
open(os.path.join(out, "base_words.txt"), "w", encoding="utf-8").write("\n".join(base_en[:20000]) + "\n")

es_letters = az | {"ñ"}
dictionary = set(plain(w.lower()) for w in json.load(open(os.path.join(src, "es_dict.json"), encoding="utf-8")))
# Names and English slang from subtitles (e.g. "james") get through the Spanish dictionary.
# Leave out words that are not English dictionary words yet rank higher in English
# subtitles than in Spanish ones; Spanish words used in English films ("gracias") stay.
en_rank = {}
for i, w in enumerate(freq(os.path.join(src, "en_50k.txt"))):
    en_rank.setdefault(w, i)
es_rank = {}
for i, w in enumerate(freq(os.path.join(src, "es_50k.txt"))):
    es_rank.setdefault(plain(w), i)
english_names = set(w for w, r in en_rank.items() if w not in enable and r < es_rank.get(w, 10**9))
seen, es = set(), []
for w in freq(os.path.join(src, "es_50k.txt")):
    p = plain(w)
    if ok(p, es_letters) and p in dictionary and p not in seen and p not in english_names:
        seen.add(p)
        es.append(p)
open(os.path.join(out, "words_es.txt"), "w", encoding="utf-8").write("\n".join(sorted(es)) + "\n")
open(os.path.join(out, "base_words_es.txt"), "w", encoding="utf-8").write("\n".join(es[:10000]) + "\n")
dropped = [plain(w) for w in freq(os.path.join(src, "es_50k.txt")) if plain(w) in english_names and plain(w) in dictionary]
print("dropped", len(dropped), "e.g.", " ".join(dropped[:70]))
print("english common:", len(set(en)), " spanish:", len(es), " with ñ:", sum("ñ" in w for w in es))
