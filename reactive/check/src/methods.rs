/// Methods of craft_reactive and craft_ui whose closures receive a context
/// (`Cx`, `Ctx`, `Ui`, `Sub`, `Scoped` or a row): a closure parameter bound
/// by a call to one of these is a context. Kept in sync with the sources by
/// `tests/context_methods.rs`.
pub const CONTEXT_METHODS: &[&str] = &[
    "action", "active", "animated", "animated_from", "animated_with", "area", "areas",
    "aria_label_with", "aria_value", "aria_value_text", "bar", "bars", "candlestick", "catch",
    "check_item", "checked", "collapsed", "content_case", "content_match", "content_or_default",
    "count", "current_with", "derive", "derive_in_place", "design_view", "disabled",
    "disabled_items", "distinct", "drag_data", "effect", "empty", "enable", "enter", "expanded",
    "family", "filter", "filter_map", "for_each", "fraction", "group_by", "handler",
    "hidden_unless", "icon_step", "indeterminate", "inert", "item", "items_with", "keyed",
    "keywords", "label_with", "labeled", "line", "lines", "loading", "map", "mount", "mount_under",
    "mount_window", "new", "on", "on_activate", "on_cancel", "on_change", "on_cleanup", "on_click",
    "on_click_event", "on_close_request", "on_complete", "on_confirm", "on_ok", "on_open",
    "on_resize", "on_select", "on_settled", "on_submit", "optimistic", "overlay_with", "paint",
    "partition", "pie", "pies", "project", "provide", "provide_icons", "provide_recipe",
    "provide_rule", "provide_strings", "provide_theme", "provide_with", "radar", "radars",
    "recursive_family", "refine", "refine_from", "region", "resource", "root", "rule", "scope",
    "scope_in", "sections", "select", "selected", "show", "sort_by", "split", "state", "step",
    "style_with", "sum", "switch", "tab_stop", "task", "text", "tooltip_if", "transaction", "view",
    "virtual_list_by", "which", "window", "with_root", "writable",
];
