# Tab row

`TabRow` is a row of tabs like a browser, at the top of a page. The code is
`hilen/src/ui/views/complex/tab_row/`. The app owns the list of tabs: it gives them with
`set_tabs` and hears what the user asks, the row never changes the list by itself.

- `selected` is a left click on an open tab, the row marks it. `set_selected` marks a
  tab with no event.
- `close_tapped` is the `×` of an open tab or a middle click on it. A middle click
  reaches no view, `input/input.rs`, so the row hears it through
  `UIEvents::touch_began`, by the rules of a press: shown, under the
  point and not covered by a view in front, like a modal.
- `add_tapped` is the `+` after the open tabs.
- `restore_tapped` is a click on a closed tab. A closed tab, `RowTab::closed`, waits
  narrow and red at the right end of the row with `↺` in place of its `×`.
- `moved` is a drag that moved a tab, as 1 remove and 1 insert. The row shows the new
  order already.

## Sizes

They count in cells, the step from 1 `0` to the next in the font of the row, so a row
in a mono font looks like the strip of a terminal. 2 hidden centered labels measure it,
a centered label has no text inset in its size. An open tab is as wide as its title and
at least 12 cells, the `×` takes 3, a closed tab 4 to 10, the `+` 3, the gap 1. When
the row is full the widest tabs shrink first to 1 width, `cap_for`, never below 7
cells, and their titles end in an ellipsis. A tab has 0.05 of the row height above and
below it and top corners round by 0.0875 of it, a row of 3.2 rows of text has the look
of the strip of the Alacritty fork.

## Drag

Each tab is a `Drag::source_at` and the row its target. A press on the `×` or on a
closed tab lifts nothing. The picture is a copy of the tab kept in the row by
`DragStart::within`, the slot of the held tab stays empty, and it swaps with an open
neighbor once its middle passes the middle of that neighbor. Escape puts it back.

## Tests

`Tab row test`, `Tab row hover`, `Tab row drag`, `Tab row full` and `Tab row over strip`,
the press on the `+` in front of a strip that moves the window, next to the code,
and unit tests of the shrink and of the index after a move.
