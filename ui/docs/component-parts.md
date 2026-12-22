# Slots, interaction styles and component themes

Import `craft_ui::prelude::*` for the slot and styling traits. A slot accepts
a view. A part accepts styles for an element the control already owns. The
control keeps handling selection, input, focus and accessibility in either case.

## Add content to a control

```rust
use craft_ui::{components::IconName, prelude::*, rx::components::{Button, Header}};

fn with_count<'b, T: Decorated<'b>>(control: T, count: usize) -> T {
    control.leading(IconName::Inbox)
        .trailing(label(Text::data(count.to_string())))
}

fn inbox<'b>(title: Text, count: usize) -> Header<'b> {
    with_count(Header::new().title(title), count)
}

fn open<'b>(title: Text) -> Button<'b> {
    Button::new(title)
        .leading(IconName::FolderOpen)
        .hover(|s| s.opacity(0.85))
        .transition(Motion::Fast)
}
```

`HasLeading` and `HasTrailing` each require one builder method. Implement
both and the blanket implementation of `Decorated` covers the control.
Pass the control through a generic helper as `T` to keep its specific methods
available after the call.

| Control | Leading content | Trailing content |
| --- | --- | --- |
| `Header` | Start slot | End slot |
| `TextInput`, `TabBar` | Prefix | Suffix |
| `SidebarItem` | Icon or custom view, also shown in the rail | Suffix, hidden in the rail |
| `Button`, `Toggle` | Custom view in place of the icon | View after the caption |
| `StatusBar` | Append at the start | Append at the end |

Existing slot methods such as `.prefix()` or `.start()` remain available.
A repeated assignment replaces the previous view in a single slot. For an
icon-only action, keep using a named icon button so the label is available
to assistive technology.

## Style individual parts

```rust
use craft_ui::{prelude::*, rx::components::{Sidebar, SidebarPart}};

fn navigation<'b>(width: Input<'b, f32>) -> Sidebar<'b> {
    Sidebar::new()
        .resizable(width)
        .style_header(|s| s.h(px(60.0)))
        .style_item(|s| s
            .when_selected(|s| s.opacity(0.9))
            .focus_visible(|s| s.outline(2.0, colors().ring))
            .transition(Motion::Fast))
        .part(SidebarPart::Grip, |s| s.bg(colors().muted))
}

fn panel_style<T: SplitParts>(panels: T) -> T {
    panels.style_rule(|s| s.bg(colors().border))
        .style_grip(|s| s.bg(colors().background))
}
```

- `SidebarPart` has `Header`, `Footer`, `Item`, `Grip` and `Scrim`. Header
  and footer styles reach the supplied views. Item styles reach nested rows.
- `ResizablePart` has `Rule` and `Grip`. Both `Dock` and `Resizable` implement
  `SplitParts`, so a dock applies the same edits to its nested splits.
- `HasParts::part` and the named helpers edit the same `PartStyles` storage.
  Edits compose in call order. Storage stays empty until the first edit.

## Interaction states

Use `.hover()`, `.focused()`, `.focus_visible()`, `.dragging()`,
`.when_selected()`, `.when_pressed()`, `.when_disabled()` and
`.when_checked()` for conditional styles. These read the states already
set by the control. For example, `.when_disabled()` styles a disabled
control while `.disabled()` supplies the predicate that disables it.

Use `.transition(Motion::Fast)` on components, or `.transition_all(Motion::Fast)`
on both controls and elements, to ease opacity, colors and paint transforms.
Elements also accept an explicit mask such as
`.transition(Props::OPACITY, Motion::Fast)`. The mask takes priority over a
component transition. Layout sizes change immediately. Motion follows the
current theme and the reduced-motion preference.

## Configure defaults across a theme

```rust
use craft_ui::{prelude::*, rx::components::{ResizeHandle, Sidebar}};

let theme = Theme::dark()
    .component::<Sidebar>(|s| s
        .width(272.0)
        .rail_width(56.0)
        .item_height(44.0)
        .item_radius(8.0))
    .component::<ResizeHandle>(|s| s
        .thickness(1.0)
        .hover_thickness(2.0)
        .drag_thickness(3.0)
        .hit_width(20.0)
        .touch_target(40.0));
env::set(env::Theme, theme.into());
```

Component defaults use ordinary theme extensions, so a subtree can supply
its own theme via `env::provide`. A width set on the sidebar takes priority
over the theme default. Use `.resizable(272.0)` for local state or
`.resizable(nav.width)` for a binding. `.on_resize(|cx, width| ...)`
observes pointer and keyboard edits. Application writes to the field
stay silent. Replacing the width source keeps registered observers.

A thicker guide is painted over the same one-pixel reservation. The controls
on either side keep their size when the user hovers or focuses the grip.
`hit_width` controls the full-length interaction strip. `touch_target`
controls the larger target around the central grip.

See the [workspace example](../gallery/src/pages/workspace.rs), the
[sidebar story](../gallery/src/stories/navigation.rs) and the
[mounted tests](../tests/component_parts.rs).
