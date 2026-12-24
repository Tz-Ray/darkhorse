"""Checks the network of crates/mind with PyTorch: the same guesses, and the same slopes to learn from.

    uv run --project train --locked python train/check.py
"""

import subprocess
import tempfile
from pathlib import Path

import numpy as np
import torch

WIDTH, MIDDLE, MOST, PATIENCE, PIECES = 64, 32, 5, 5, 14
EMPTY, HIDDEN = 14, 15
RECORD = np.dtype([("board", "u1", 16), ("left", "u1", PIECES), ("turn", "u1"), ("quiet", "u1"), ("worth", "<f4")])


def read(numbers, squares):
    """Layer after layer, as in `Net::parts`"""
    shapes = [(15 * squares + PIECES * MOST + PATIENCE, WIDTH), (WIDTH,), (MIDDLE, 2 * WIDTH), (MIDDLE,), (MIDDLE,), ()]
    ends = np.cumsum([int(np.prod(shape)) for shape in shapes])
    assert ends[-1] == len(numbers)
    return [torch.tensor(part.reshape(shape)) for part, shape in zip(np.split(numbers, ends[:-1]), shapes, strict=True)]


def truths(record, squares, side):
    """What is true of a position, seen by a colour, written down once more and in the plainest way"""

    def own(piece):
        return piece % 7 + (0 if piece // 7 == side else 7)

    for square in range(squares):
        what = int(record["board"][square // 2]) >> 4 * (square % 2) & 15
        if what != EMPTY:
            yield 15 * square + (14 if what == HIDDEN else own(what))
    for piece, count in enumerate(map(int, record["left"])):
        if count:
            yield 15 * squares + MOST * own(piece) + count - 1
    if (quiet := int(record["quiet"])) >= 8:
        yield 15 * squares + PIECES * MOST + min(quiet // 8, PATIENCE) - 1


def guess(net, records, squares):
    rows, base, middle, middle_base, last, last_base = net
    sides = []
    for other in (0, 1):
        true = torch.zeros(len(records), len(rows))
        for i, record in enumerate(records):
            true[i, list(truths(record, squares, record["turn"] ^ other))] = 1
        sides.append((true @ rows + base).clamp(0, 1))
    return ((torch.cat(sides, 1) @ middle.T + middle_base).clamp(0, 1) @ last + last_base).tanh()


def main():
    dice = np.random.default_rng(3)
    cargo = ["cargo", "run", "--quiet", "--release"]
    with tempfile.TemporaryDirectory() as folder:
        file, lessons, slopes = (str(Path(folder) / name) for name in ("some.net", "lessons", "slopes"))
        for board, pieces, count in (("4x8", "KGGMMRRNNCCPPPPP", 20), ("2x4", "KGCP", 100)):
            squares = 32 if board == "4x8" else 8
            size = (15 * squares + PIECES * MOST + PATIENCE) * WIDTH + WIDTH + 2 * WIDTH * MIDDLE + 2 * MIDDLE + 1
            numbers = dice.normal(0, 0.2, size).astype("<f4")
            numbers.tofile(file)
            options = ["--board", board, "--pieces", pieces, "--count", str(count), "--out", lessons]
            subprocess.run([*cargo, "-p", "darkhorse", "games", file, *options], check=True)
            said = subprocess.run([*cargo, "-p", "mind", "--example", "guess", file, lessons, slopes], check=True, capture_output=True, text=True)
            rust, slope = np.array(said.stdout.split(), np.float32), read(np.fromfile(slopes, "<f4"), squares)

            net = [part.requires_grad_() for part in read(numbers, squares)]
            records = np.fromfile(lessons, RECORD)
            python = guess(net, records, squares)
            ((python - torch.from_numpy(records["worth"].copy())) ** 2).mean().backward()
            apart = np.abs(python.detach().numpy() - rust).max()
            worst = max(((a.grad - b).norm() / a.grad.norm()).item() for a, b in zip(net, slope, strict=True))
            print(f"{board}: {len(records)} positions, guesses {rust.min():+.3f} to {rust.max():+.3f} and at most {apart:.0e} apart, slopes at most {worst:.0e} apart")
            assert apart < 1e-4 and worst < 1e-3 and rust.std() > 0.1


if __name__ == "__main__":
    main()
