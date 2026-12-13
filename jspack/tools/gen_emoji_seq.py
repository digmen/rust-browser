#!/usr/bin/env python3
# Генератор src/emoji_seq.bin: последовательности эмодзи для свойств строк \p{RGI_Emoji} и др. (флаг v).
# Вход: emoji-sequences.txt и emoji-zwj-sequences.txt с https://www.unicode.org/Public/17.0.0/emoji/
# Формат: 6 наборов подряд (Basic_Emoji, Emoji_Keycap_Sequence, RGI_Emoji_Flag_Sequence, RGI_Emoji_Modifier_Sequence,
# RGI_Emoji_Tag_Sequence, RGI_Emoji_ZWJ_Sequence); набор = число строк (varint), у каждой — длина и знаки (varint).
import sys
names = ["Basic_Emoji", "Emoji_Keycap_Sequence", "RGI_Emoji_Flag_Sequence", "RGI_Emoji_Modifier_Sequence", "RGI_Emoji_Tag_Sequence", "RGI_Emoji_ZWJ_Sequence"]
sets = {n: [] for n in names}
for path in sys.argv[1:-1]:
    for line in open(path, encoding="utf-8"):
        line = line.split("#")[0].strip()
        if not line: continue
        f = [x.strip() for x in line.split(";")]
        if len(f) < 2 or f[1] not in sets: continue
        cps = f[0]
        if ".." in cps:
            a, b = cps.split("..")
            for c in range(int(a, 16), int(b, 16) + 1): sets[f[1]].append([c])
        else:
            sets[f[1]].append([int(x, 16) for x in cps.split()])
out = bytearray()
def vi(v):
    while True:
        b = v & 127; v >>= 7
        if v: out.append(b | 128)
        else: out.append(b); return
for n in names:
    vi(len(sets[n]))
    for s in sets[n]:
        vi(len(s))
        for c in s: vi(c)
open(sys.argv[-1], "wb").write(out)
print(len(out), {n: len(sets[n]) for n in names})
