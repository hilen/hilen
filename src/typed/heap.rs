//! Heaps and `Weak` values. A heap is 1 real: the bits of the address of a
//! block of the C runtime, which holds the value, a mark that the owner
//! still holds it, and how many `Weak` values point to it. A heap has 1
//! owner and is never copied, a value that holds one moves. When the
//! owner drops it, the lists inside the value are dropped, and the block
//! stays until the last `Weak` goes. So a `Weak` always reads a block,
//! and finds there whether its value is gone. An empty `Weak` is 0.

use std::ops::Range;

use super::Expr;

#[derive(Clone)]
pub enum HeapOp {
    /// `Heap(x)`: a new block that the value moves into.
    New(Box<Expr>),
    /// The value of a heap, or the one a `Weak` points to, read where it
    /// is. Through a `Weak` it stops the program when the value is gone.
    Deref { base: Box<Expr>, weak: bool },
    /// A `Weak` that points to the heap the value is, which is read where
    /// it is.
    Weak(Box<Expr>),
    /// `w.get` of a `Weak`: `Some` with the value it points to, read where
    /// it is, or `None` when it is empty or its value is gone.
    Get(Box<Expr>),
    /// Some reals of a local that hold a heap, which move out of it. The
    /// local has no value there after it.
    Move { local: usize, reals: Range<usize> },
}
