# Builds the A1 and A2 English lists from the CEFR-J Wordlist.
# Source: The CEFR-J Wordlist Version 1.5. Compiled by Yukio Tono, Tokyo University of
# Foreign Studies (via github.com/openlanguageprofiles/olp-en-cefrj). Free to use with this credit.
# Usage: python -I make_cefr_lists.py <cefrj-vocabulary-profile-1.5.csv> <StreamingGames\lists folder>
#  words_a1.txt / base_words_a1.txt   A1 words (+ their regular forms) / A1 words to scramble
#  words_a2.txt / base_words_a2.txt   A1+A2 words (+ forms) / A1+A2 words to scramble
#  words_b1.txt / base_words_b1.txt   A1+A2+B1 words (+ forms) / A1+A2+B1 words to scramble
# Regular forms (cats, played, playing, bigger) are added only if they are in words_common.txt.
import csv, os, sys

src, out = sys.argv[1], sys.argv[2]
common = set(l.strip() for l in open(os.path.join(out, "words_common.txt"), encoding="utf-8"))

def forms(w, pos):
    f = set()
    if pos in ("noun", "verb"):
        f |= {w + "s", w + "es"}
        if w.endswith("y"):
            f.add(w[:-1] + "ies")
    if pos == "verb":
        stem = w[:-1] if w.endswith("e") else w
        f |= {stem + "ed", stem + "ing", w + "d", w + w[-1] + "ed", w + w[-1] + "ing"}
        if w.endswith("y"):
            f.add(w[:-1] + "ied")
    if pos == "adjective":
        stem = w[:-1] if w.endswith("e") else w
        f |= {stem + "er", stem + "est", w + w[-1] + "er", w + w[-1] + "est"}
        if w.endswith("y"):
            f |= {w[:-1] + "ier", w[:-1] + "iest"}
    return {x for x in f if x in common}

levels = {"A1": set(), "A2": set(), "B1": set()}
words = {"A1": set(), "A2": set(), "B1": set()}
for row in csv.DictReader(open(src, encoding="utf-8")):
    lvl = row["CEFR"].strip()
    if lvl not in levels:
        continue
    for w in row["headword"].split("/"):
        w = w.strip().lower()
        if len(w) >= 3 and w.isascii() and w.isalpha():
            levels[lvl].add(w)
            words[lvl] |= {w} | forms(w, row["pos"].strip())

def write(name, items):
    open(os.path.join(out, name), "w", encoding="utf-8").write("\n".join(sorted(items)) + "\n")

write("words_a1.txt", words["A1"])
write("base_words_a1.txt", levels["A1"])
write("words_a2.txt", words["A1"] | words["A2"])
write("base_words_a2.txt", levels["A1"] | levels["A2"])
write("words_b1.txt", words["A1"] | words["A2"] | words["B1"])
write("base_words_b1.txt", levels["A1"] | levels["A2"] | levels["B1"])
print("B1:", len(levels["A1"] | levels["A2"] | levels["B1"]), "headwords,", len(words["A1"] | words["A2"] | words["B1"]), "with forms")
print("A1:", len(levels["A1"]), "headwords,", len(words["A1"]), "with forms")
print("A2:", len(levels["A1"] | levels["A2"]), "headwords,", len(words["A1"] | words["A2"]), "with forms")
