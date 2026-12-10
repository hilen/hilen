use nonempty::NonEmpty;
use parking_lot::{MappedMutexGuard, Mutex, MutexGuard};

use crate::{
    deps::{
        hreads::{after, from_main, is_main_thread},
        refs::{RawPointer, Weak},
    },
    gm::flat::Point,
    ui::{
        CodeEditor, LongPress, NO_TOUCH_ID, UIManager, View, ViewFrame, WeakView, depth_key,
        touch_layer::{Scrollable, TouchLayer},
        view::{ViewData, ViewSubviews},
    },
    window::slots::{self, MAX_WINDOWS, within},
};

/// 1 stack per window, see `window::slots`, with the generation of its slot.
/// Behind a mutex, a test turns touch on from its own thread.
static STACKS: [Mutex<Option<(u32, TouchStack)>>; MAX_WINDOWS] = [const { Mutex::new(None) }; MAX_WINDOWS];

pub struct TouchStack {
    stack: NonEmpty<TouchLayer>,
}

impl TouchStack {
    fn init() -> Self {
        Self {
            stack: NonEmpty::new(UIManager::root_view().weak_view().into()),
        }
    }

    /// The stack of the current window.
    pub(crate) fn get() -> MappedMutexGuard<'static, Self> {
        let slot = slots::current();
        let generation = slots::generation(slot);
        let mut stack = STACKS[slot].lock();
        if stack.as_ref().is_none_or(|(made_in, _)| *made_in != generation) {
            *stack = Some((generation, Self::init()));
        }
        MutexGuard::map(stack, |stack| {
            &mut stack.as_mut().expect("The stack was just made").1
        })
    }

    /// A view registers in the stack of the window it is in, also when the
    /// code that adds it runs for another window, like a timer of the main
    /// window that fills an extra one. Another thread works on the main
    /// window, as it always did.
    fn in_window_of<R>(view: WeakView, action: impl FnOnce() -> R) -> R {
        if !is_main_thread() {
            return action();
        }
        within(UIManager::slot_of(view), action)
    }

    /// The freed registrations go in every window.
    pub(crate) fn clear_freed_everywhere() {
        for slot in crate::window::open_slots() {
            within(slot, || Self::get().clear_freed());
        }
    }

    /// The stack of a window that closes goes with it.
    #[cfg(all(not_wasm, feature = "gpu"))]
    pub(crate) fn forget_window(slot: usize) {
        drop(STACKS[slot].lock().take());
    }
}

impl TouchStack {
    fn layer_for(&mut self, view: WeakView) -> &mut TouchLayer {
        for layer in self.stack.iter_mut().rev() {
            let root_raw = layer.root.raw();
            let mut cur: WeakView = view;
            while cur.is_ok() {
                if cur.raw() == root_raw {
                    return layer;
                }
                cur = *cur.superview();
            }
        }

        unreachable!("Failed to find touch layer for view: {}", view.label())
    }
}

impl TouchStack {
    pub(crate) fn touch_views() -> impl Iterator<Item = WeakView> {
        Self::get().stack.last().views().into_iter().rev()
    }

    /// The hover view under `point` in the top layer. The high priority
    /// tier wins first. Otherwise the view drawn in front wins, a child
    /// in front of its parent, so a button inside a hoverable row gets
    /// the hover and not the row. Registration order would pick the row,
    /// since a parent's setup runs after its children's. A view clipped
    /// out of a scroll view is not drawn at `point` and never hovers there.
    ///
    /// A touch view drawn in front of the hover view at `point`, and not
    /// inside it, takes the pointer, and nothing hovers. The rows of an open
    /// drop down take no hover, and the field under the list lit up through
    /// them.
    pub(crate) fn hover_view_at(point: Point) -> Option<WeakView> {
        let this = Self::get();
        let layer = this.stack.last();
        let under =
            |view: &WeakView| view.is_ok() && !view.is_hidden_in_tree() && view.contains_visible(point);

        let found = layer
            .high_hovered()
            .iter()
            .rev()
            .find(|view| under(view))
            .copied()
            .or_else(|| {
                let mut front: Option<WeakView> = None;
                for view in layer.plain_hovered().iter().rev().filter(|view| under(view)) {
                    if front.is_none_or(|front| depth_key(*view) < depth_key(front)) {
                        front = Some(*view);
                    }
                }
                front
            })?;

        let key = depth_key(found);
        let covered = layer
            .views()
            .iter()
            .any(|other| under(other) && depth_key(*other) < key && !is_inside(*other, found));
        (!covered).then_some(found)
    }

    /// The view under `point` that takes a pinch, the one drawn in front
    /// when several do, in the top layer.
    pub(crate) fn pinch_view_at(point: Point) -> Option<WeakView> {
        let this = Self::get();
        let mut front: Option<WeakView> = None;
        for view in this.stack.last().pinched() {
            if view.is_ok()
                && !view.is_hidden_in_tree()
                && view.contains_visible(point)
                && front.is_none_or(|front| depth_key(*view) < depth_key(front))
            {
                front = Some(*view);
            }
        }
        front
    }

    pub(crate) fn scrolls() -> impl Iterator<Item = Weak<dyn Scrollable>> {
        Self::get().stack.last().scrolls().into_iter()
    }

    pub(crate) fn enable_scroll(scroll: Weak<dyn Scrollable>) {
        Self::in_window_of(scroll, || Self::get().layer_for(scroll).add_scroll(scroll));
    }

    pub(crate) fn enable_for(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add(view));
    }

    /// The view its layer asks after every other one, like the scrim of
    /// a modal, see `TouchLayer::add_backdrop`.
    pub(crate) fn enable_for_backdrop(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add_backdrop(view));
    }

    pub(crate) fn enable_for_low_priority(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add_low_priority(view));
    }

    pub(crate) fn enable_for_high_priority(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add_high_priority(view));
    }

    pub(crate) fn enable_hover(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add_hover(view));
    }

    pub(crate) fn enable_pinch(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add_pinch(view));
    }

    pub(crate) fn enable_hover_high_priority(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).add_hover_high_priority(view));
    }

    pub(crate) fn disable_for(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).remove(view));
    }

    pub(crate) fn disable_input(view: WeakView) {
        Self::in_window_of(view, || Self::get().layer_for(view).remove_input(view));
    }

    /// Moves every registration under `view` to the front of its layer,
    /// keeping their relative order, so a view drawn over its siblings,
    /// like a pinned sticky table row, also wins their touches.
    pub(crate) fn raise_subtree(view: WeakView) {
        Self::in_window_of(view, || {
            let mut this = Self::get();
            let layer = this.layer_for(view);
            let extracted = layer.extract_under(view);
            layer.absorb(extracted);
        });
    }

    /// Puts `view` in front of every touch view under `root` and no
    /// further, see `TouchLayer::raise_over`.
    pub(crate) fn raise_over(view: WeakView, root: WeakView) {
        Self::in_window_of(view, || {
            // Only the layer that listens for `view` moves it, so a view
            // that is in no layer right now changes nothing.
            for layer in Self::get().stack.iter_mut() {
                layer.raise_over(view, root);
            }
        });
    }

    /// Puts an overlay on top of the touch stack: only views under it
    /// receive touches until the matching `pop_layer`. Registrations
    /// already sitting under the new root migrate into the layer, so a
    /// pre-built overlay keeps its buttons and scrolls when it opens.
    pub fn push_layer(view: WeakView) {
        Self::in_window_of(view, || {
            let mut this = Self::get();
            let mut layer: TouchLayer = view.into();
            layer.keys = UIManager::selected_view();
            for existing in this.stack.iter_mut() {
                layer.absorb(existing.extract_under(view));
            }
            this.stack.push(layer);
        });
    }

    pub fn touch_root_name_for(view: WeakView) -> String {
        Self::in_window_of(view, || Self::get().layer_for(view).root_name().to_string())
    }

    /// Removes the top overlay layer. Its surviving registrations go
    /// back to the layer below, so an overlay that merely hides can
    /// reopen with its views still registered. A code editor that had the
    /// keys when the layer opened has them again, see `give_keys_back`.
    pub fn pop_layer(view: WeakView) {
        Self::in_window_of(view, || {
            let keys = {
                let mut this = Self::get();
                let mut pop = this.stack.pop().unwrap();
                assert_eq!(
                    pop.root.raw(),
                    view.raw(),
                    "Inconsistent pop_touch_view call. Expected: {} got: {}",
                    pop.root_name(),
                    view.label()
                );
                let remaining = pop.drain();
                this.stack.last_mut().absorb(remaining);
                pop.keys
            };
            give_keys_back(keys);
        });
    }

    /// How many overlay layers sit over the root layer right now.
    pub(crate) fn overlay_count() -> usize {
        Self::get().stack.len() - 1
    }

    pub fn root_name() -> String {
        Self::get().stack.last().root_name().to_string()
    }

    /// Whether a key binding of `subscriber` answers right now. With an
    /// overlay open a view outside it is silent, the way touches stop at
    /// the top layer, so the Escape of a screen does not leave it under an
    /// open alert. A view that holds the top layer still answers, an app
    /// shell keeps its shortcuts over a pushed screen, and so does a
    /// subscriber that is not a view in the tree. Public so an app holds
    /// an input that is no key to the same rule, like the Back button of a
    /// mouse heard through `UIEvents::touch_began`.
    pub fn key_reaches(subscriber: RawPointer) -> bool {
        if !Self::in_key_window(subscriber) {
            return false;
        }
        // No stack yet means no interface, a keymap of its own in a test.
        let top = {
            let stack = STACKS[slots::current()].lock();
            let Some((_, stack)) = stack.as_ref() else {
                return true;
            };
            if stack.stack.len() == 1 {
                return true;
            }
            stack.stack.last().root
        };

        if reaches_up(top, subscriber) {
            return true;
        }
        match find_view(UIManager::root_view().weak_view(), subscriber) {
            Some(view) => reaches_up(view, top.raw()),
            None => true,
        }
    }

    /// A view of another window is silent, the keys go to the window that
    /// has them. The keymap is 1 for the app, and an Escape in an extra
    /// window must not reach the main one.
    fn in_key_window(subscriber: RawPointer) -> bool {
        if !is_main_thread() {
            return true;
        }
        let slots = crate::window::open_slots();
        if slots.len() == 1 {
            return true;
        }
        let current = slots::current();
        let owner = slots.into_iter().find(|slot| {
            within(*slot, || {
                find_view(UIManager::root_view().weak_view(), subscriber).is_some()
            })
        });
        owner.is_none_or(|owner| owner == current)
    }

    /// The root of the top layer, the subtree that owns input right now.
    /// Tab traversal walks it so a modal cycles only its own fields.
    pub(crate) fn top_layer_root() -> WeakView {
        Self::get().stack.last().root
    }

    /// True when a began touch at `point` must not go to `view`, because
    /// another touch view is drawn in front of it there. Touch views are
    /// asked in the order they were added, which knows nothing of a button
    /// placed over a map, or of a strip that turned its touch on after the
    /// buttons in front of it. A view inside `view` does not cover it, so
    /// a row keeps the press over its own children as before. A view
    /// inside a flat layer is covered by any touch view over that layer.
    pub(crate) fn covered(view: WeakView, point: Point) -> bool {
        // A view that is not under the point takes no began touch anyway.
        if !view.is_ok() || view.is_hidden_in_tree() || !view.contains_visible(point) {
            return false;
        }
        let key = depth_key(view);
        let (layer, own) = key;
        let flat = layer.to_bits() != own.to_bits();
        // The backdrop lies behind everything of its layer and covers the
        // whole window, it covers no view, see `TouchLayer::add_backdrop`.
        let backdrop = Self::get().stack.last().backdrop();
        Self::touch_views().any(|other| {
            other.is_ok()
                && backdrop.is_none_or(|backdrop| backdrop.raw() != other.raw())
                && !other.is_hidden_in_tree()
                && other.contains_visible(point)
                && if flat {
                    depth_key(other).0 < layer
                } else {
                    depth_key(other) < key && !is_inside(other, view)
                }
        })
    }

    /// A scroll drag claimed the touch: views that captured it on began
    /// must let it go so the release doesn't end as a tap.
    pub(crate) fn cancel_touch(id: usize) {
        LongPress::cancel(id);

        for view in Self::touch_views() {
            if view.is_ok() && view.__base_view().__touch_id == id {
                view.__base_view().__touch_id = NO_TOUCH_ID;
            }
        }
    }

    /// A text selection claimed the touch: a scroll view that followed it
    /// must let it go, so the finger moves the selection and not the list.
    pub(crate) fn release_scrolls(id: usize) {
        for scroll in Self::scrolls() {
            if scroll.is_ok() && scroll.__base_view().__touch_id == id {
                scroll.__base_view().__touch_id = NO_TOUCH_ID;
            }
        }
    }

    pub(crate) fn clear_freed(&mut self) {
        self.stack.tail.retain(|a| a.root.is_ok());

        for layer in self.stack.iter_mut() {
            layer.clear_freed();
        }
    }

    pub fn dump() -> Vec<Vec<String>> {
        from_main(|| {
            UIManager::free_deleted_views();
            TouchStack::get().clear_freed();

            let mut result = vec![];

            for layer in &Self::get().stack {
                let mut layer_vec = vec![];

                layer_vec.push(format!("Layer: {}", layer.root_name()));

                for view in layer.views() {
                    assert!(view.is_ok(), "Null view in touch stack");
                    layer_vec.push(view.label().to_string());
                }

                result.push(layer_vec);
            }

            result
        })
    }
}

/// Whether `target` is `view` or one of the views that hold it.
fn reaches_up(view: WeakView, target: RawPointer) -> bool {
    let mut current = view;
    while current.is_ok() {
        if current.raw() == target {
            return true;
        }
        current = *current.superview();
    }
    false
}

fn find_view(view: WeakView, target: RawPointer) -> Option<WeakView> {
    if view.raw() == target {
        return Some(view);
    }
    view.subviews().iter().find_map(|sub| find_view(sub.weak_view(), target))
}

/// A layer is gone, and `keys` had the keys when it opened. A code editor
/// gets them back, the way the focus ring goes back to its view. Before,
/// the text field of a dialog took the keys and nothing gave them back:
/// after Escape in a dialog the code took no key until a press on it. A
/// live view that holds the keys by then keeps them, like one the answer
/// of the dialog gave them to. A text field is left as it was, on a phone
/// its keys bring the screen keyboard up.
///
/// The look comes after the event that closed the layer: a press outside
/// a dialog closes it and then selects the view it landed on, the scrim,
/// which is removed a moment later.
fn give_keys_back(keys: WeakView) {
    if !keys.is_ok() {
        return;
    }
    let Some(editor) = keys.downcast_view::<CodeEditor>() else {
        return;
    };
    after(0.0, move || {
        if !keys.is_ok() || keys.is_hidden_in_tree() {
            return;
        }
        TouchStack::in_window_of(keys, || {
            let selected = UIManager::selected_view();
            if selected.is_ok() && !selected.is_hidden_in_tree() {
                return;
            }
            editor.focus();
        });
    });
}

/// `view` is `outer` or lies inside it.
fn is_inside(view: WeakView, outer: WeakView) -> bool {
    let mut cur = view;
    while cur.is_ok() {
        if cur.raw() == outer.raw() {
            return true;
        }
        cur = *cur.superview();
    }
    false
}
