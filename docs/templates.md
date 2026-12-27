# Templates and type constraints

A template can use one implementation for several types. The compiler builds
a concrete version for each call that needs one. A constraint narrows the
types that can be used. It adds no runtime type check.

## Aliases and groups

A single type on the right of an equals sign gives it another name.
An alias keeps the type and all its methods. Use `or` to accept either
type and `and` to require both conditions. `and` binds more tightly.

```hilen
Pixel = I32
Coordinate = I32 or F32
Position<T> = Point<T>
ScreenPoint = Point<Pixel>
```

The built-in groups are `Signed`, `Unsigned`, `Integer`, `Float` and `Number`.
`Float` includes `F32` and `F64`. `Number` includes integer and floating point
types. A package can export its own aliases and constraints.

## Behavior

A block of method signatures under a new type name describes a requirement.
`Self` names the type being checked. Matching methods and operators count
automatically, including extension methods visible at the call.

A method signature under the name of an existing struct declares a
[parent method a child can fill in](ownership.md#parent-methods).

```hilen
Addable {
    + Self -> Self
}

Measure = Coordinate and Addable

twice<T: Measure>(x: T) -> Coordinate = x + x
```

A requirement can have parameters. For example, `Drawable<Canvas>` can
require a method that takes a canvas. Requirements inferred from the
function body check the selected implementation. Only declared constraints
participate in choosing an implementation. When the argument count and
the other arguments pick a template, its signature supplies the expected
type for a callback.

## Defaults and inference

```hilen
Point<T: Number = F32> {
    x: T
    y: T
}

main {
    p = Point { x: 1 y: 2 }
    q: Point<I32> = Point { x: 3 y: 4 }
    print(p.x)
    print(q.y)
}
```

An explicit argument takes priority. A known result type can supply the
argument next. A default takes priority over inference from remaining
values. In this example the first point uses `F32` and the second uses `I32`.

A type parameter may be absent from every field or enum case. For
example, `Endpoint<In, Out> { path: Text }` keeps its input and output types
without storing values of either type. Write `Endpoint<Ask, Friends>` in
the literal or give the literal that expected type. A function taking
`Endpoint<In, Out>` can infer both arguments from the endpoint it receives.
If a value leaves a type argument unknown, give the value a type.

An awaited call can infer its result from the enclosing return type or
from a typed local. This also works with `.await?` when the enclosing
function returns a compatible result or optional value.

Each parameter written as `Number` can have a different type. Use a named
parameter such as `<T: Number>` and write both arguments as `T` when they
must agree. Fields use named parameters. A constraint on a local variable
or a return value checks the inferred concrete type.

## Default function arguments

Use `=` after a parameter's type to give it a default. Default parameters
come after required parameters. A default runs only when its argument is
omitted. Defaults can use earlier parameters and run in declaration order.

```hilen
offset(value: F32, delta: F32 = 0) = value + delta
```

Default arguments belong to the declaration and work across package boundaries.

## Choosing an implementation

```hilen
Point {
    label = "point"
}

Point<T: Float> {
    label = "floating point"
    half_x = x / 2
}

Point<F32> {
    label = "single precision"
}
```

The compiler prefers a matching implementation whose accepted types form
a strict subset of the others. A method can specialize one argument of
a type with several arguments, or match a nested type such as
`Array<Point<T>>`. The same selection rule applies to functions and
operators. If no single match wins, the compiler reports the ambiguity at
the call. An imported extension has no priority over an equally specific
method in the original package.

For a method on another package's type, use a qualified method block
such as `geo.Point<I64>`. Export `geo.Point` from the extension package.
The caller needs that package as a direct dependency.

See the [integration tests](../tests/integration/constraints.hl) for
complete programs and diagnostics.
