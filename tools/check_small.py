#!/usr/bin/env python3
"""Solves tiny boards in the plainest way, to check the solver in crates/exact, with which it shares nothing.

    check_small.py ROWSxCOLUMNS PIECES       for example: check_small.py 2x3 KPPkpp

Pieces are letters: K general, G advisor, M elephant, R chariot, N horse, C cannon, P soldier; capitals are red, small letters black.
Prints what each first flip is worth, as a fraction. It writes out all positions that can come up, takes all of them for a draw, and then
corrects each one by its best move, over and over, until nothing changes. After n rounds a value is right for a game that stops as a draw
after n turns, and with a finite number of positions there is a last change. Slow, and hard to get wrong.
"""

import sys
from collections import Counter
from fractions import Fraction

ORDER = "PCNRMGK"


def captures(hunter, prey):
    """By stepping onto it"""
    h, p = ORDER.index(hunter.upper()), ORDER.index(prey.upper())
    if hunter in "Cc":
        return False
    if hunter in "Kk" and prey in "Pp":
        return False
    if hunter in "Pp" and prey in "Kk":
        return True
    return h >= p


def solve(rows, columns, pieces):
    squares = [(r, c) for r in range(rows) for c in range(columns)]

    def turns(state):
        """All that can be done: each is a list of (chance, next state)."""
        board, bag, red = state
        at = dict(zip(squares, board, strict=True))
        found = []

        def after(changes, turned=None):
            new = "".join(changes.get(s, at[s]) for s in squares)
            rest = "".join(sorted((Counter(bag) - Counter(turned or "")).elements()))
            return new, rest, (not red) if red is not None else turned.islower()

        for s in squares:
            if at[s] == "?":
                found.append([(Fraction(n, len(bag)), after({s: p}, p)) for p, n in Counter(bag).items()])
            elif at[s] != "." and at[s].isupper() == red:
                for d in ((0, 1), (1, 0), (0, -1), (-1, 0)):
                    line = [(s[0] + k * d[0], s[1] + k * d[1]) for k in range(1, 9)]
                    line = [t for t in line if t in at]
                    if line and (at[line[0]] == "." or at[line[0]] != "?" and at[line[0]].isupper() != red and captures(at[s], at[line[0]])):
                        found.append([(Fraction(1), after({s: ".", line[0]: at[s]}))])
                    if at[s] in "Cc":
                        met = [t for t in line if at[t] != "."]
                        if len(met) > 1 and at[met[1]] != "?" and at[met[1]].isupper() != red:
                            found.append([(Fraction(1), after({s: ".", met[1]: at[s]}))])
        return found

    start = ("?" * len(pieces) + "." * (len(squares) - len(pieces)), "".join(sorted(pieces)), None)
    graph, todo = {}, [start]
    while todo:
        state = todo.pop()
        if state in graph:
            continue
        graph[state] = turns(state)
        todo += [t for turn in graph[state] for _, t in turn if t not in graph]

    def best(value, state):
        # The one who turns over the first piece is the other colour of who comes next, so the sign always changes.
        return max((sum(chance * -value[t] for chance, t in turn) for turn in graph[state]), default=Fraction(-1))

    value = dict.fromkeys(graph, Fraction(0))
    rounds = 0
    while True:
        new = {state: best(value, state) for state in graph}
        rounds += 1
        if new == value:
            break
        value = new
    return len(graph), rounds, [sum(chance * -value[t] for chance, t in turn) for turn in graph[start]]


if __name__ == "__main__":
    size, letters = sys.argv[1:3]
    count, rounds, firsts = solve(*map(int, size.split("x")), letters)
    print(f"{count} positions, {rounds} rounds", file=sys.stderr)
    print(" ".join(map(str, firsts)))
