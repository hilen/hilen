# Operators

## Changing a value in place

`x += y`, `x -= y`, `x *= y`, `x /= y`, `x %= y` and `x ^= y` give `x` the
value of `x + y`, `x - y` and so on. Each one follows the rules of its binary
operator. The types must fit, a whole number is checked for overflow, and
`/` and `%` stop on a division by 0. A type gets these forms from its own
binary method, like `-` or `*`. The result must have the type of `x`.

The target is found once. In `items[next()] -= 1`, `next` runs 1 time. The
right side runs before the target is found.

`+=` adds to the end of a `Text` or an array in place, with no copy. A type
can define its own `+=` method. It has no method of its own for the other
forms.

`x++` and `x--` add 1 to a number or take 1 from it.

## Spaces around a minus

A minus has 1 reading, so the spaces around it are strict. A spelling that
could be read 2 ways does not build.

- A unary minus touches its value: `-b`. `- b` does not build.
- A binary minus has the same space on both sides: `a - b` or `a-b`.
  `a -b` and `a- b` do not build.
- In a list or in the values of a case, `-b` after a space starts the next
  value. `[a -b]` holds 2 values, and `Shape.Rect(3 -4)` gets 3 and -4.
- `--` only lowers a value by 1, and it touches that value: `x--`. `a--b`,
  `a --b` and `--b` do not build. Write `a - -b` and `-(-b)`.
- `a - - b` does not build. Write `a - -b`.
- `++` touches the value it raises: `x++`. `x ++` and `x --` do not build.
