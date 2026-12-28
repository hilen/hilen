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

The implicit closure parameters `a` and `b` cannot hide a name already in
scope. Use a named parameter when a local, parameter or field has that name.

Write a closure in braces wherever a function value is expected.
For example, write `apply({ value in value + step }, count)` for a closure
before another argument, or `advance: I64 -> I64 = { a + step }` for a local
function value. A closure can also be a field value, a field or parameter
default, or an element of an array of functions.
In a space-separated array, write `[save ({ a + step })]` when a brace
closure follows a function name. The parentheses keep the two values apart.

The last argument can follow the call. Write `rows.map { a.id }` for a
call with one argument, or `transaction(conn) { apply(a, op) }` for a call
with other arguments. A function or method can still be passed by name,
as in `on_tap(save)`.

A trailing closure can start with a struct literal, as in
`items.map { Row { title: a } }`. If the braces also form valid match
arms, they form a match. To pass an empty struct literal as a closure
result in that case, write `items.map { (Row {}) }`.

An expression that stands for a closure needs braces. Write
`advance: I64 -> I64 = { a + step }`. Use
[`hl closures --rewrite`](self-hosting.md#find-and-rewrite-bare-closures)
to update existing code.

When a method takes ownership of a parent value, the caller keeps the
child's other fields for cleanup. It retains the parent only after the
remaining arguments succeed. An error in a later argument must leave
the caller able to release the whole child.

## Parent methods

Write a signature on its own line in a struct's method block to let a
child fill it in. The child method takes the same parameter types in the
same order and gives the same result type. A method with a body is
inherited as written.

A child inherits template methods from every parent in its chain. Inside
a child method, call them by name or through `self`. Other code can call
them on a child value. Type arguments are inferred as for calls on the
parent. A template method called on a child uses that child as its
receiver, including when it calls a method the child filled in.
An existing child method takes precedence over a parent template with
the same name.

```hilen
View { page: I64 = 9 }

View {
    setup
    arrange
    wants_frames -> Bool
    apply_styles(styles: Styles) -> Result
}

Styles { accent: Text }
Shell: View { ready: Bool }

Shell {
    setup { page = 0 }
}
```

On a plain parent value, the method does nothing and gives the default of
its result type. A child that omits the method behaves the same way.
For example, `wants_frames` gives `false` and `apply_styles` gives `Ok`.
If the result type has no default, only a child method can give the value.
Each child must then fill in the method.

Calls on a child use its method. The type of the receiver selects the
method in ordinary code, in templates and through reflection. Inside a
method of the parent, calling a method declared without a body on `self`
is an error. This also applies when the call leaves out `self`. A child
can inherit the calling method, and the parent cannot select the child's
implementation from there.

## Branches and loops

A read of an `if` or `match` result borrows the selected value when it can.
An assignment that takes ownership moves the selected value. A local
moved on any path that reaches the next statement cannot be read there.

An `if` or `while` with an `is` pattern borrows the subject when the
body only reads its bindings. Moving a binding follows the same rules as
moving it in a `match` arm.

The [native resource test](../tests/integration/moves.hl) moves a file
from a pair inside `Result<Option<Pair>>`. It checks that the caller can
still use the returned file and that both files close once on success
and early exit. Shopping borrows its GPU surface from an option across
frames. The macOS desktop check covers the first presentation, a redraw
after resizing and a clean exit.

A `for` loop borrows the array when the body reads or clones its elements.
Moving an element consumes the array, even if the move is conditional.
The loop drops the unvisited elements when it exits early.

## Heaps

A declaration such as `View in Heap` puts every instance on the heap.
Descendants such as `Button: View` inherit the storage rule. Each child
field owns its own allocation. Moving an owner preserves weak references.
Use `self.weak` inside a method to refer to the current instance.
Assigning, passing, or capturing a `Weak<T>` copies the weak reference.
The copies all expire with the owner. An omitted `Weak<T>` field is empty.

A closure inside a heap method can read and change the fields of `self`
and call its methods. The closure captures `self` weakly, even with an explicit
capture list. If the receiver has expired, the closure skips its body and
returns the default of its result type. For example, an optional result gives
`None` and an array result gives an empty array. A `Result` with a text
error gives `Err("the owner of the closure is gone")`. A closure that
captures a heap `self` must give a type with a default, a `Result` with a
text error, or `Void`.

Name a closure parameter when its shorthand name `a` or `b` already has
a meaning in the surrounding scope. In nested array callbacks, use a
named outer parameter such as `{ part in ... }` to leave `a` available
to the inner callback.

Passing a method name to a callback also captures the receiver weakly.
The method can take the same parameters as the callback. A method with
no parameters ignores the callback's arguments. A method that returns
`Void` can handle a callback that returns `Void` or `Bool`. The latter
returns true after the call and false if the receiver has expired.

When a call passes a temporary `Heap<T>` to a `Weak<T>` parameter, the
caller keeps the heap alive through the call. A weak reference returned
by the function expires when the caller releases that temporary.

`h.take()` consumes the heap and gives its value to the caller.
It does not clone or drop that value. Weak references to the heap expire
immediately. A loop or call using the heap prevents extraction.

A guard such as `id = opened else { return }` borrows the payload of a
field when the new name is only read. The field can change after the last
read. On a heap, write `opened.clone()` in the guard to take ownership of
the payload. If the borrow prevents an earlier change, the error points to
the line that needs the clone. A read through a weak reference keeps the
payload alive for the scope of the guard.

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

## Discard an assigned value

Write `_ = value` to evaluate a value once and discard it immediately.
Any cleanup for that value runs before the next statement. The right side
must produce a value.

An assignment that introduces a name must read it somewhere. A plain
reassignment does not read it. This rule also covers typed declarations
and names introduced by a guard. It excludes parameters, loop bindings
and pattern bindings.

To keep a resource alive until the end of a block, finish with an
explicit call such as `file.close()` or `guard.unlock()`. Cleanup on
early exits still follows the value's drop rules. Use
[`hl unread`](self-hosting.md#find-unread-assignments) to find unread names
in code that predates the rule.
