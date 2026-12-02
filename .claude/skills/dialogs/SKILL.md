---
name: dialogs
description: How to build or change a dialog in crates/xenadmin (a modal, wizard, Properties dialog, confirmation, alert settings) so that it sizes right inside the main window. Use before adding or editing a `dialog_window`, its layout, its buttons or its fields.
---

# Dialogs in xenadmin

Dialogs are egui windows inside the main window (`window_frame/dialog.rs`),
in the desktop's look or egui's.

A dialog is never bigger than the main window: it stops 16 points from the
main window's edges, and its contents scroll beyond that.

An auto-sized dialog's window is sized to what its contents use, every
frame. Contents that take all the space they are offered make the window
grow until it reaches the main window's size. Configure IP Addresses did
this with a vertical separator and ended up as tall as the main window.

## Building a dialog

- Use `crate::window_frame::dialog_window(title)`, never `egui::Window`.
  - Builder methods: `.id`, `.open(&mut bool)`, `.collapsible(false)`,
    `.resizable`, `.fixed_size`, `.default_width`, `.min_width`,
    `.max_width`, `.inner_margin`, `.anchor`.
  - Draw it with `.show(ctx, |ui| …)`.
- Pick how it is sized:
  - **Auto-sized** (`.resizable(false)`, no fixed size): sized to its
    contents every frame. Follow the rules under "Nothing that fills the
    space" below.
  - **`.fixed_size([w, h])`** (the wizards): the size of the area the
    contents get, made smaller when the main window is. The page scrolls
    with `ScrollArea::vertical().max_height(…)`.
  - **`.resizable(true)`**: the user sizes it, up to the main window. Give
    its list a `ScrollArea` and the dialog a `.min_width`.
- Give the dialog `.open(&mut bool)` to have a close button in its header.
  Without it, the dialog closes only through its own buttons.
- Add the buttons with `crate::controls::dialog_buttons`. The row puts them
  in the desktop's order.

  ```rust
  dialog_buttons(ui, |row| {
      if row.add_enabled(ButtonRole::Primary, valid, egui::Button::new(t.ok)).clicked() { … }
      if row.button(ButtonRole::Cancel, t.cancel).clicked() { … }
  });
  ```

## Nothing that fills the space it is given

These rules apply to auto-sized dialogs.

| Don't | Do |
|---|---|
| `ui.separator()` inside `horizontal` / `horizontal_top`. The vertical line takes all the height left. | `controls::divider_gap(ui)` in the row, then `controls::paint_divider(ui, x, row.response.rect)` after it. |
| `ui.available_height()` or `ui.available_size()` as a size; `ui.allocate_space(ui.available_size())`. | Fixed sizes, or the contents' own size. |
| `Layout::bottom_up`, `.with_main_justify(true)` or `Layout::centered_and_justified` for the body. | A top-down body, and `dialog_buttons` for the bottom row. |
| `ScrollArea` without a height limit. | `ScrollArea::vertical().max_height(N)`, or make the dialog fixed-size or resizable. |

Some of these are safe:

- A horizontal separator (`ui.separator()` in a vertical layout).
- A vertical separator in a `fixed_size` dialog.

Example, a list of pages beside a page (Configure IP Addresses, the network
Properties):

```rust
let mut divider = 0.0;
let row = ui.horizontal_top(|ui| {
    ui.vertical(|ui| {
        ui.set_width(170.0);
        if let Some(page) = crate::controls::page_list(ui, &d.selected, pages) {
            d.selected = page;
        }
    });
    divider = crate::controls::divider_gap(ui);
    ui.vertical(|ui| { /* the page */ });
});
crate::controls::paint_divider(ui, divider, row.response.rect);
```

## Fields

- **A `TextEdit` in a `Grid`'s middle column:** use `ui.add_sized`.
  - Example: `ui.add_sized([140.0, ui.spacing().interact_size.y], TextEdit::singleline(&mut text))`.
  - Why: a `TextEdit` takes the lesser of its desired width and the width
    available. That column only offers the width it had the frame before,
    which starts at egui's 40-point minimum and stays there.
- **A list of pages:** use `controls::page_list`.

## Checking

- **In the app:** open the dialog in a main window bigger than the dialog.
  An auto-sized dialog must fit its contents, with no empty space below its
  buttons, and keep its size while you wait.
- **In a test:** the tests' harness draws dialogs the way the app does.
  Read the dialog's window size with
  `ctx.memory(|m| m.area_rect(id))`, where `id` is the one given to
  `.id(…)`, and check that it is smaller than the main window.
