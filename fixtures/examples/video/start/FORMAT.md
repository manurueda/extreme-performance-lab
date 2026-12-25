# The file

It is the same since 1.0. There are vans with every version, and each one opens the files of the others.

A **number** is written in groups of seven bits, the lowest first, and all but the last have the highest bit set. A number **with a sign** is written as 0, -1, 1, -2, 2... A **text** is its length and its UTF-8.

1. `POCKET1` and an end of line.
2. The header of the clip, a text.
3. How coarse the steps are, a number from 1 to 64. We write 16.
4. How many frames there are, a number.
5. The frames, each one with
   - what was behind `FRAME` in the clip, a text;
   - 1 if it needs no other, and then everything is 128 before its blocks. 0 if it goes on from what was shown before;
   - its blocks: those of light, then those of blue, then those of red, each plane by rows from the top left.

## The planes

Light goes from 16 to 235, and colour from 16 to 240 around 128.

Colour has half of the columns and half of the rows, rounded up. From left to right, a sample is where the first of its two columns is. From top to bottom, it is in the middle of its two rows.

Each plane is made larger to the right and down until it has whole blocks of 8 by 8, with its last column and its last row again and again.

## The blocks

First how many levels are not zero, a number. Then for each of them how many zeros there are before it, a number, and the level, with its sign. The levels go from the slowest wave to the fastest: by the sum of its column and its row, and those with the same sum from the top.

A level is how many steps there are of its wave (DCT-II, orthonormal). The step of the wave in column `u` and row `v` is `(8 + 2 · (u + v)) · coarse / 16`, to the nearest whole number and at least 1. What comes out of the waves, to the nearest whole number, is added to what was shown, and stays between 0 and 255.
