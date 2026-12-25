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

When a method takes ownership of a parent value, the caller keeps the
child's other fields for cleanup. It retains the parent only after the
remaining arguments succeed. An error in a later argument must leave
the caller able to release the whole child.

## Branches and loops

A read of an `if` or `match` result borrows the selected value when it can.
An assignment that takes ownership moves the selected value. A local
moved on any path that reaches the next statement cannot be read there.

A `for` loop borrows the array when the body reads or clones its elements.
Moving an element consumes the array, even if the move is conditional.
The loop drops the unvisited elements when it exits early.

## Heaps

A declaration such as `View in Heap` puts every instance on the heap.
Descendants such as `Button: View` inherit the storage rule. Each child
field owns its own allocation. Moving an owner preserves weak references.
Use `self.weak` inside a method to refer to the current instance.

Passing a method name to a callback captures the receiver weakly. A method
with no arguments and no return value can handle a callback that returns
`Bool`. It returns true after the call and false if the receiver has expired.

When a call passes a temporary `Heap<T>` to a `Weak<T>` parameter, the
caller keeps the heap alive through the call. A weak reference returned
by the function expires when the caller releases that temporary.

`h.take()` consumes the heap and gives its value to the caller.
It does not clone or drop that value. Weak references to the heap expire
immediately. A loop or call using the heap prevents extraction.

## Shared values and borrowed results

`Shared<T>` keeps one allocation alive across explicit clones on the same
thread. A weak link expires on final release. Use weak back references to
avoid strong cycles. Do not send a shared owner to another thread.

`Borrow<T>` marks a read-only dependency on a live owner. The compiler
tracks possible inputs through direct synchronous returns, fields, optional
values and collections. Keep the owner named and alive through the last
read. A stored borrow can keep several possible sources live. A clone
produces an independent value. See [borrow storage tests](../tests/integration/borrow_storage.hl).

Use `iter_mut` for scoped updates and `get_mut` in a loop for a single
optional update. A missing entry skips the loop. The owner cannot be
resized while an item is borrowed. See [collection access](../tests/integration/collection_access.hl).

## Slices

`xs.slice(from, to)` and `text.part(from, to)` borrow a range with both
ends included. Text offsets count bytes and must respect character
boundaries. An end before the start gives an empty range.

Nested slices borrow from the original owner. The owner can change or
move after the last read. A named slice of a temporary keeps the owner
alive in the same block. Use `.clone()` to change the slice, return an
owned result or store it in an owning collection.

A slice of a field in a heap can be read until something changes that field
or the whole value. The same holds for an element with a name, like
`first = h.items[0]`. A program that reads one after such a change does not
build, and the error names the line that needs a `.clone()`. The rule looks
at the type, so a change of another heap that holds the same type counts too.

The function of `map`, `filter`, `find`, `any`, `all` and `fold` cannot
change the array it runs over. Write `h.items.clone().map(..)` when it has to.
A `for` loop over an array in a heap stops the program with an error when
its body changes that heap.

The [heap checks](../compiler/heap_loans.hl) follow implicit calls too.
Printing a value can call its `text` method. Leaving a block can call its
`drop` method. If either call can change an array while a slice is still
in use or a callback is reading it, the compiler rejects the program.
See the [examples in the heap tests](../tests/integration/heaps.hl).

## Threads

A closure that holds a `Weak` stays on its thread. The build refuses to send
it to a channel or to another thread, also when a function in between takes
it as a parameter.

The [verification guide](verification.md) explains which of these rules
have separate proofs and which still rely on the compiler.
