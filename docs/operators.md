# Operators

## Testing a case in a condition

Use `is` to test an enum case in an `if` or `while` condition.
Name the values the case holds to use them inside the body.
The names are local to that body. For a case with [named fields](packages.md#enums-with-named-fields),
choose which fields to bind by their declared names. Use the case name alone
for a case without a payload or to leave out all of its named fields.
An `else if` can test another case.

```hilen
if opened is Some(id) {
    print(id)
} else {
    print("no open item")
}

while items.pop() is Some(item) {
    print(item)
}
```

Each condition evaluation reads its subject once. The loop ends when the
case does not match. An `is` pattern must be the whole condition.
It cannot be combined with `and`, `or` or `not`.
`is` is a keyword. The reflection method still takes the form
`case.is(value)`.

## Hexadecimal whole numbers

Start a hexadecimal literal with `0x`, as in `0xF2F2F6`. Use at least
one digit. The digits are `0` through `9`, `a` through `f` and
`A` through `F`. The literal follows the same type rules as a decimal
whole number.

## Returning an error with `?`

`read()?` gives the value inside `Ok` or returns `Err` from the
surrounding function. `Result<T>` uses `Text` as its error type.
When both results have the same error type, `?` returns the error as it is.

When the error types differ, `?` wraps the error if exactly one case of
the function's error type owns a single value of the passed error type.
For example, if `read` gives `Result<I64>`, this function returns
`Err(AppError.Other(message))` on failure.

```hilen
AppError {
    Other(Text)
    SessionEnded
}

load -> Result<I64, AppError> = Ok(read()?)
```

If no case fits or more than one case fits, match the result by hand.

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
