# Ownership

## Calls

A function that only reads an argument borrows it. A direct call that
changes an argument updates the caller's variable, field or collection
element. The caller still owns it. Pass a `.clone()` to change a separate
copy. If the function moves the argument, it takes ownership even if it
also changes the value.

A call cannot borrow the same value for both reading and writing or
for two writes. Separate fields and distinct constant array indexes can
change together. A function that needs a mutable borrow must be called
directly. It cannot be passed as a function value or scheduled.

## Branches and loops

A read of an `if` or `match` result borrows the selected value when it can.
An assignment that takes ownership moves the selected value. A local
moved on any path that reaches the next statement cannot be read there.

A `for` loop borrows the array when the body reads or clones its elements.
Moving an element consumes the array, even if the move is conditional.
The loop drops the unvisited elements when it exits early.

## Heaps

When a call passes a temporary `Heap<T>` to a `Weak<T>` parameter, the
caller keeps the heap alive through the call. A weak reference returned
by the function expires when the caller releases that temporary.

`h.take()` consumes the heap and gives its value to the caller.
It does not clone or drop that value. Weak references to the heap expire
immediately. A loop or call using the heap prevents extraction.

## Slices

`xs.slice(from, to)` and `text.part(from, to)` borrow a range with both
ends included. Text offsets count bytes and must respect character
boundaries. An end before the start gives an empty range.

Nested slices borrow from the original owner. The owner can change or
move after the last read. A named slice of a temporary keeps the owner
alive in the same block. Use `.clone()` to change the slice, return it,
store it in an owning collection or keep a slice of a field in a heap.
