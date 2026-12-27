"""Teach a small network to say English words from their letters.

usage: python letters.py lexicon.txt letters.bin [--holdout]

The lexicon has one word per line followed by its phonemes, separated by spaces.
Each letter is matched to the sounds it makes (none to three), then a network
learns to name those sounds from the letters around it and the sounds before it.
`heart/examples/pack_words.rs` afterwards stores only the words the network gets wrong.
Needs numpy and mlx. --holdout keeps 5% of the words aside and only reports.
"""
import collections, math, random, struct, sys
import mlx.core as mx, mlx.nn as nn, mlx.optimizers as optim
import numpy as np

LETTERS = "abcdefghijklmnopqrstuvwxyz'-"
AROUND, BEFORE = 8, 3
LETTER_SIZE, SOUND_SIZE, WIDE, NARROW = 20, 20, 768, 256


def sounds(text):
    """Split phonemes into units, keeping a stress mark with the sound after it."""
    out, mark = [], ""
    for c in text:
        if c in "ˈˌ":
            mark = c
        else:
            out.append(mark + c)
            mark = ""
    return out


def plain(unit):
    return unit.lstrip("ˈˌ")


def align(word, units, score):
    """The most likely way to share the sounds out over the letters."""
    n, m = len(word), len(units)
    bare = [plain(u) for u in units]
    best = [[-1e9] * (m + 1) for _ in range(n + 1)]
    back = [[0] * (m + 1) for _ in range(n + 1)]
    best[0][0] = 0.0
    for i in range(n):
        low, high = max(0, m - 3 * (n - i)), min(m, 3 * i)
        for j in range(low, high + 1):
            here = best[i][j]
            if here < -1e8:
                continue
            for k in range(min(3, m - j) + 1):
                s = here + score(word[i], tuple(bare[j:j + k]))
                if s > best[i + 1][j + k]:
                    best[i + 1][j + k] = s
                    back[i + 1][j + k] = k
    if best[n][m] < -1e8:
        return None
    cuts, j = [], m
    for i in range(n, 0, -1):
        k = back[i][j]
        cuts.append("".join(units[j - k:j]))
        j -= k
    return cuts[::-1]


def learn_alignment(words):
    pair, alone, total = collections.Counter(), collections.Counter(), 0
    for w, units in words:
        for i, c in enumerate(w):
            for j, u in enumerate(units):
                near = math.exp(-abs(i / len(w) - j / len(units)) * 8)
                pair[c, plain(u)] += near
                alone[plain(u)] += near
    size = [math.log(p) for p in (0.15, 0.7, 0.02, 0.001)]
    per_letter = collections.Counter()
    for (c, _), v in pair.items():
        per_letter[c] += v

    def first(c, chunk):
        s = size[len(chunk)]
        for u in chunk:
            s += math.log((pair[c, u] + 1e-3) / (alone[u] + 1) + 1e-6)
        return s if chunk else s - 2.0

    score = first
    for _ in range(6):
        seen, letter = collections.Counter(), collections.Counter()
        for w, units in words:
            cuts = align(w, units, score)
            if cuts:
                for c, chunk in zip(w, cuts):
                    seen[c, tuple(plain(u) for u in sounds(chunk))] += 1
                    letter[c] += 1
        table = {k: math.log(v / letter[k[0]]) for k, v in seen.items()}

        def score(c, chunk, table=table):
            return table.get((c, chunk), -12.0 - 2 * len(chunk))
    return score


class Net(nn.Module):
    def __init__(self, classes):
        super().__init__()
        self.letter = nn.Embedding(len(LETTERS) + 1, LETTER_SIZE)
        self.sound = nn.Embedding(classes + 1, SOUND_SIZE)
        self.a = nn.Linear((2 * AROUND + 1) * LETTER_SIZE + BEFORE * SOUND_SIZE, WIDE)
        self.b = nn.Linear(WIDE, NARROW)
        self.c = nn.Linear(NARROW, classes)

    def __call__(self, letters, before):
        n = letters.shape[0]
        x = mx.concatenate([self.letter(letters).reshape(n, -1), self.sound(before).reshape(n, -1)], 1)
        return self.c(nn.relu(self.b(nn.relu(self.a(x)))))


def examples(rows):
    letters, before, target = [], [], []
    pad = [0] * AROUND
    for w, ids in rows:
        line = pad + [LETTERS.index(c) + 1 for c in w] + pad
        said = [0] * BEFORE + [i + 1 for i in ids]
        for i in range(len(w)):
            letters.append(line[i:i + 2 * AROUND + 1])
            before.append(said[i:i + BEFORE])
            target.append(ids[i])
    return np.array(letters, np.int32), np.array(before, np.int32), np.array(target, np.int32)


def say(net, words, classes):
    order = sorted(range(len(words)), key=lambda i: len(words[i]))
    out = [None] * len(words)
    for start in range(0, len(order), 4096):
        part = order[start:start + 4096]
        longest = max(len(words[i]) for i in part)
        line = np.zeros((len(part), longest + 2 * AROUND), np.int32)
        for r, i in enumerate(part):
            line[r, AROUND:AROUND + len(words[i])] = [LETTERS.index(c) + 1 for c in words[i]]
        said = np.zeros((len(part), BEFORE + longest), np.int32)
        for p in range(longest):
            y = net(mx.array(line[:, p:p + 2 * AROUND + 1]), mx.array(said[:, p:p + BEFORE]))
            said[:, BEFORE + p] = np.array(mx.argmax(y, 1)) + 1
        for r, i in enumerate(part):
            out[i] = "".join(classes[c - 1] for c in said[r, BEFORE:BEFORE + len(words[i])])
    return out


def main(source, target, holdout):
    random.seed(1)
    np.random.seed(1)
    mx.random.seed(1)
    words = []
    for line in open(source, encoding="utf8"):
        w, *p = line.split()
        if all(c in LETTERS for c in w):
            words.append((w, sounds("".join(p))))
    random.shuffle(words)
    score = learn_alignment(words[:12000])
    aligned = [(w, align(w, u, score)) for w, u in words]
    count = collections.Counter(c for _, cuts in aligned if cuts for c in cuts)
    classes = sorted(c for c, n in count.items() if n >= 25)
    index = {c: i for i, c in enumerate(classes)}
    rows = [(w, [index[c] for c in cuts]) for w, cuts in aligned if cuts and all(c in index for c in cuts)]
    print(f"{len(words)} words, {len(rows)} usable, {len(classes)} sounds")
    kept = []
    if holdout:
        names = {w for w, _ in words[:len(words) // 20]}
        kept = [(w, "".join(u)) for w, u in words if w in names]
        rows = [r for r in rows if r[0] not in names]
    x, b, y = examples(rows)
    net = Net(len(classes))
    epochs, batch = 24, 4096
    steps = epochs * (len(y) // batch)
    opt = optim.AdamW(learning_rate=optim.cosine_decay(2e-3, steps, 2e-5), weight_decay=1e-3)
    grad = nn.value_and_grad(net, lambda n, x, b, y: nn.losses.cross_entropy(n(x, b), y, reduction="mean"))

    for epoch in range(epochs):
        order, total = np.random.permutation(len(y)), 0.0
        for s in range(len(y) // batch):
            i = order[s * batch:(s + 1) * batch]
            loss, g = grad(net, mx.array(x[i]), mx.array(b[i]), mx.array(y[i]))
            opt.update(net, g)
            mx.eval(net.parameters(), opt.state, loss)
            total += loss.item()
        if epoch % 6 == 5:
            print(f"epoch {epoch + 1}: {total / (len(y) // batch):.4f}", flush=True)

    def report(name, pairs):
        got = say(net, [w for w, _ in pairs], classes)
        strip = lambda t: t.replace("ˈ", "").replace("ˌ", "")
        right = sum(g == p for g, (_, p) in zip(got, pairs)) / len(pairs)
        near = sum(strip(g) == strip(p) for g, (_, p) in zip(got, pairs)) / len(pairs)
        print(f"{name}: {right:.1%} exactly right, {near:.1%} apart from stress")

    if holdout:
        report("unseen words", kept)
        return
    report("known words", [(w, "".join(u)) for w, u in words])
    with open(target, "wb") as f:
        f.write(struct.pack("<4s7H", b"LET1", AROUND, BEFORE, LETTER_SIZE, SOUND_SIZE, WIDE, NARROW, len(classes)))
        for c in classes:
            text = c.encode()
            f.write(bytes([len(text)]) + text)
        for w in (net.letter.weight, net.sound.weight, net.a.weight, net.b.weight, net.c.weight):
            w = np.array(w)
            scale = np.abs(w).max(1) / 127 + 1e-12
            f.write(scale.astype("<f4").tobytes() + np.rint(w / scale[:, None]).astype(np.int8).tobytes())
        for bias in (net.a.bias, net.b.bias, net.c.bias):
            f.write(np.array(bias).astype("<f4").tobytes())


main(sys.argv[1], sys.argv[2], "--holdout" in sys.argv)
