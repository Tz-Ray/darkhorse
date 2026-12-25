# darkhorse

**[Play it in the browser](https://tz-ray.github.io/darkhorse/)**

Chinese dark chess, and a question: when you win, how much of it was luck?

In Banqi (暗棋) all 32 pieces lie face down on half a xiangqi board, shuffled. On your turn you turn one over, step, or capture.
Nobody knows what will turn up, so a good player can lose and a bad one can win. This program plays the game, and after every turn
it says how many points were chance and how many were a mistake.

There are two boards to play on:

- **Small board** (2×4, eight pieces). The browser solves the whole game first: 9,044,106 positions, with chance, in whole numbers.
  Its opponent never makes a mistake, and every number on the page is exact.
- **Big board** (4×8, all 32 pieces). Too large to solve. A small neural network that learned only from games against itself judges the
  positions, and a search looks ahead from there. Its numbers are estimates, and the page says so.

Both run in the page itself. There is no server.

## What came out

Values are for whoever begins: 1 is a certain win, −1 a certain loss, 0 even. K general, G advisor, C cannon, P soldier; both sides have the
same pieces.

| Board | Pieces of each side | Worth | Positions |
| --- | --- | ---: | ---: |
| 2×4 | K G C P | 1/630 | 9,044,106 |
| 3×3 | K G C P | 613/5040 | 27,873,586 |
| 2×5 | K C P P P | 31/6300 | 107,065,184 |
| 3×4 | K C P P | 193/840 | 148,220,242 |
| 2×5 | K G C P P | 3727/226800 | 712,608,404 |

So on these boards beginning helps, but on the small one by almost nothing: 50.08 points of 100. Where you begin matters more. On 2×4 a flip in
a corner is worth −347/2880, about 6 points less than one in the middle.

Endgames on the big board, everything face up. With four pieces there are 85,584,800 positions, in 75 tables that stand for 882 sets of pieces:

- One piece hunts a weaker one: count the steps between them. If the number is odd and it is the hunter's turn, or even and it is the other
  one's turn, the hunter always gets it. Otherwise it never does. (The hunter must not be a cannon: alone, it has nothing to jump over.)
- With two equal pieces the same rule decides who gets whom, so they never draw. Two cannons always do.
- The longest win takes 121 turns, for example with a general and a cannon against an advisor and a cannon.

The network in `nets/4x8.net` has played 800,000 games against itself:

- Against one that has learned nothing, both looking one move ahead, it won 396 of 400 games, drew 4 and lost none.
- Looking at 3,000 positions for each move beats the same network looking one move ahead: 88 won, 10 drawn, 2 lost.
- Against itself after 240,000 games, both looking one move ahead, it won 620 of 1,000 games, drew 140 and lost 240. So it was still learning.
- How far that is from perfect play on the big board, nobody knows. On the 2×4 board it can be measured: networks taught in the same way there
  pick a move that is not the best one in about 13 of 100 turns when they look only one move ahead. That costs about 2 points of 100 a turn.

How it all works, how it was checked and what it cannot do: [docs/method.md](docs/method.md).

## Try it

You need Rust 1.97 or newer, and Node 24 or newer for the page.

```sh
cargo run --release -- solve --board 2x4 --pieces KGCP     # solve a small game
cargo run --release -- endgames --most 3                   # solve endgames on the big board
cargo run --release -- learn nets/mine --generations 50    # teach a network
cargo run --release -- duel nets/4x8.net random:1          # let two of them play

rustup target add wasm32-unknown-unknown
cd web && npm ci && npm run engine && npm run build        # the page, in web/dist/index.html
```

`cargo test --release` runs the tests. Two checks use other people's arithmetic: `python3 tools/check_small.py 2x3 KCPkcp` solves a small
game again in plain Python with fractions, and `uv run --project train --locked python train/check.py` asks PyTorch whether the guesses and
slopes of the network are right.

## What is where

| | |
| --- | --- |
| `crates/banqi` | the rules |
| `crates/exact` | small boards with chance, and endgames |
| `crates/mind` | the network, how it learns, and the search |
| `crates/cli` | the commands above |
| `crates/web`, `web/` | the engine for the browser, and the page |
| `nets/` | what it has learned |

MIT licence.
