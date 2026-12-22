//! Compare incremental sidebar layout and paint with a fresh paint. Exercise
//! both the old and new positions of text and the active row after a move.
use craft_ui::a11y::Role;
use craft_ui::components::IconName;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use craft_ui::strings::KitMessage;
use craft_ui::web::WebApp;

#[test]
fn collapse_after_resize_preserves_selection_and_repaints_both_edges() {
    for (compositing, scale) in [(false, 1.), (true, 1.25)] {
        craft_ui::debug::set_compositing(compositing);
        let mut web = WebApp::rx(900., 480., |cx| {
            let rail = cx.input(false);
            let width = cx.input(272.);
            let selected = cx.input(0usize);
            let mut group = SidebarGroup::untitled();
            for i in 0..60 {
                group = group.child(
                    SidebarItem::new(Text::data(format!("Project {i}")))
                        .value(i)
                        .icon(IconName::Folder),
                );
            }
            row()
                .size_full()
                .child(
                    Sidebar::new()
                        .label(Text::untranslated("Projects"))
                        .selection(selected)
                        .resizable(width)
                        .rail(rail)
                        .group(group),
                )
                .child(
                    column().flex_1().child(SidebarTrigger::new(rail)).child(
                        column()
                            .flex_1()
                            .overflow_y_scroll()
                            .children((0..60).map(|i| {
                                row()
                                    .flex_shrink_0()
                                    .h(px(40.))
                                    .child(Text::data(format!("Document {i}")))
                            })),
                    ),
                )
                .into()
        });
        web.set_pixel_scale(scale);
        web.check_frames();
        web.frame(0.);
        let grip = Role::Separator.named(KitMessage::ResizeHandle);
        let toggle = Role::Button.named(KitMessage::ToggleSidebar);
        let nav = Role::Navigation.labeled("Projects");
        let mut now = 0.;
        let mut paint = |app: &mut WebApp, expected: f32| {
            now += 16.;
            assert!(app.frame(now).is_some());
            // Layout snaps edges to the nearest physical pixel.
            assert_eq!(
                app.harness().bounds(nav).width,
                (expected * scale).round() / scale
            );
            assert_eq!(app.harness().exists(grip), expected != 56.);
        };
        for (delta, width, index) in [(16., 288., 1), (-47., 241., 2), (31., 272., 0)] {
            web.harness().drag_by(grip, (delta, 0.));
            paint(&mut web, width);
            web.harness().click(toggle);
            paint(&mut web, 56.);
            let item = format!("Project {index}");
            web.harness().click(Role::Button.labeled(&item));
            paint(&mut web, 56.);
            web.harness().click(toggle);
            paint(&mut web, width);
            assert!(
                web.harness()
                    .accessibility()
                    .iter()
                    .any(|n| n.role == Role::Button && n.name == item && n.selected == Some(true))
            );
        }
        craft_ui::debug::set_compositing(false);
    }
}
