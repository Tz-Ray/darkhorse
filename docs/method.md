# How it works

## The rules used here

The rules differ from place to place. These are used here:

- The first piece that is turned over decides the colours: whoever turned it over plays that colour.
- A piece captures a neighbour of the same or a lower rank: general, advisor, elephant, chariot, horse, cannon, soldier. The soldier also captures
  the general, and the general cannot capture soldiers.
- A cannon captures only by a jump over exactly one piece, face up or face down, in a straight line. Then it takes anything that is face up.
- Whoever cannot move loses.
- After 40 turns without a capture or a flip the game is a draw. I found no agreed number, so this one is mine. If whoever is next cannot move,
  that comes first and is a loss.

`crates/banqi/tests/again.rs` contains the rules a second time, written as plainly as possible and without looking at speed. Random games
have to go the same way in both.

## Small boards, exactly

Turning a piece over and capturing cannot be taken back, but steps can. So the game falls apart into parts: all positions with the same squares
face down and the same pieces. Inside a part there are only steps, and whatever leaves it leads to a smaller part that has been solved already.

A flip is a fair draw from the h pieces that are still face down. So the value of a position is a multiple of 1/h!, and the solver keeps h!
times the value as a whole number. Nothing is ever rounded.

Inside a part both players can step for ever, so there is no end to work back from. But it is known what each way out is worth. Whoever has the
best way out of all cannot do better, so that position is solved, and it says something about every position that leads to it. Then comes the
second-best way out, and so on. What is left at the end goes on for ever and counts as 0. (With the 40-turn rule it is a draw as well.)

Knowing that a position is won is not enough to win it: one could step to and fro for ever, always in won positions. So the solver also keeps
after how many steps at most the part is left, and the perfect player always takes a way that gets shorter.

**Checks.** `tools/check_small.py` shares no code with the solver. It goes through all positions with Python fractions, round after round until
nothing changes. Both agree on every board tried, up to six pieces on 2×3. A test lets the perfect player play against somebody who moves at
random: it wins whatever is won.

**One difference to the page.** The solver does not know the 40-turn rule. A won position that needs more than 40 quiet turns would be a draw on
the page. If that ever matters in a game, the page shows it as a line of its own, “The clock”.

## Endgames

With everything face up there is no chance left. The tables are filled from the end: whoever cannot move has lost in 0 turns, whoever can move
to a loss in n turns wins in n + 1, and so on. What is never reached is a draw.

Many endgames are the same one. What counts is who can capture whom and who is a cannon, so 882 sets of four pieces need only 75 tables. The
small-board solver and these tables have to agree wherever both know the answer.

Some wins take longer than 40 quiet turns, so with the rule above they are draws in a real game.

## The network

It looks at a position twice, once from each side. For each thing that is true (“my horse is on square 12”, “three of their soldiers are still
face down”) it adds one row of 64 numbers. Both sums go through a layer of 32 and give one number between −1 and 1. A move changes only a
few of these facts, so the sums are updated and not computed again. The idea comes from shogi and chess programs, where it is called NNUE.

It learns from its own games only, as TD-Gammon did for backgammon: play, then move the guess for each position towards what a turn later looked
like and how the game ended. No human games and no rules of thumb are in it. 

**One idea that did not work.** Games between beginners mostly end as draws, and a draw teaches little. So half of the training games begin in a
random position with few pieces, where somebody soon wins. It did not help. On the small board, where the truth is known, 15.43 % of the moves were
not the best ones after 400,000 games, against 12.65 % with usual beginnings only (both with `--generations 200 --trust 0.5`, and with `--strange 0`
for the usual ones). On the big board there was no gain after 40,000 games: −0.036 ± 0.019 a game, over 2,000 games between the two. That is one
network of each kind, so it may be chance, but nothing speaks for the idea. The network here was taught with it.

The slopes are written by hand in Rust. `train/check.py` computes guesses and slopes for the same positions with PyTorch and compares them.

## The search

For my moves the best counts, for theirs the worst, and for a flip the mean over everything that can turn up. Lines that cannot change the answer are
left out, with alpha and beta for moves and with Ballard's *-minimax (1983) for chance. A test compares it with the plain sum over everything.
On the page, solved endgames with up to three pieces answer instead of the network, and those with four if the position it is asked about has four.

## Luck and mistakes

All in points, where a win is 100, a draw 50 and a loss 0:

- **mistake** = what the best move was worth, minus what the played move was worth. Never below zero.
- **luck** = what the position is worth after a piece turned up, minus what the flip was worth on average. It can go either way, and on average it
  is zero.

On the solved board that explains everything: the value at the beginning, plus all luck, minus all mistakes, is the result, to the last digit.
A test checks that. On the big board there is a rest, because the network changes its mind from turn to turn. The page shows it as “misjudged” and
does not hide it in one of the others.

## What it cannot do

- The big board is not solved, and nobody knows how far the network is from perfect play there. On the small board it can be measured, see the README.
- It has not been tested against other Banqi programs or strong players.
- The search follows only the two best-looking flips in inner positions. The first position looks at all of them.
- The exact values hold for these rules. Other rules, such as cannons that capture like other pieces, give other values.

## Sources

- Rules: [Banqi on Wikipedia](https://en.wikipedia.org/wiki/Banqi)
- B. W. Ballard, *The \*-minimax search procedure for trees containing chance nodes*, Artificial Intelligence 21 (1983)
- G. Tesauro, *Temporal difference learning and TD-Gammon*, Communications of the ACM 38 (1995)
- Y. Nasu, *Efficiently updatable neural-network-based evaluation functions for computer shogi* (2018)
