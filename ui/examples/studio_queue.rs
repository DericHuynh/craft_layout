//! A photo lab's order desk. The queue, editor and production report share
//! in-memory data. Orders are paid for at pickup. All prices are whole dollars.
//!
//! From `ui/`, run `cargo run --example studio_queue` to drive the app and
//! write three SVG snapshots in `target/frames/studio_queue/`. Run
//! `cargo test --example studio_queue` for keyboard and pointer workflows.
//!
//! The headless demo uses the default `std` and `font-inter` features plus
//! `tailwind`, enabled by the crate's dev-dependency. In a sibling crate use
//! `craft_ui = { path = "../ui", features = ["tailwind"] }`.

use craft_ui::{
    components::IconName,
    intl::fold,
    prelude::*,
    rx::{
        collection::Behavior,
        components::{Button, ButtonGroup, Checkbox, Field, ScrollArea, Select, Table, TextInput},
        icon,
    },
};
use std::cmp::Reverse;

#[messages]
#[derive(Copy)]
enum Paper {
    #[text("5 × 7 in")]
    Small,
    #[text("8 × 10 in")]
    Portrait,
    #[text("11 × 14 in")]
    Poster,
    #[text("16 × 20 in")]
    Gallery,
}

impl Paper {
    fn price(self) -> u32 {
        match self {
            Self::Small => 4,
            Self::Portrait => 8,
            Self::Poster => 12,
            Self::Gallery => 18,
        }
    }
}

#[messages]
#[derive(Copy)]
enum Stage {
    #[text("In queue")]
    Queued,
    #[text("Ready")]
    Ready,
    #[text("Collected")]
    Collected,
}

#[messages]
#[derive(Copy)]
enum Finish {
    #[text("Print only")]
    Print,
    #[text("Mounted")]
    Mounted,
}

#[messages]
enum Msg {
    #[text("Northlight Lab")]
    Lab,
    #[text("Orders")]
    Orders,
    #[text("Production")]
    Production,
    #[text("New order")]
    New,
    #[text("Edit order #{0}")]
    Editing(u32),
    #[text("Order queue")]
    Queue,
    #[text("Customer or order number")]
    Search,
    #[text("All stages")]
    All,
    #[text("Stage")]
    Stage,
    #[text("Rush only")]
    RushOnly,
    #[text("Clear filters")]
    Clear,
    #[text("No matching orders")]
    Empty,
    #[text("Order")]
    Order,
    #[text("#{0}")]
    Number(u32),
    #[text("Customer")]
    Customer,
    #[text("Service")]
    Service,
    #[text("Standard")]
    Standard,
    #[text("Rush")]
    Rush,
    #[text("Prints")]
    Prints,
    #[text("Total")]
    Total,
    #[text("${0}")]
    Money(u32),
    #[text("{0} shown")]
    Shown(usize),
    #[text("Select an order to see its details.")]
    SelectOrder,
    #[text("#{0}  ·  {1}")]
    Ticket(u32, String),
    #[text("Edit")]
    Edit,
    #[text("Duplicate")]
    Duplicate,
    #[text("Mark ready")]
    MarkReady,
    #[text("Collect ${0}")]
    Collect(u32),
    #[text("Payment received")]
    Paid,
    #[text("Service fee")]
    Fee,
    #[text("Rush service (+$15)")]
    AddRush,
    #[text("Cancel")]
    Cancel,
    #[text("Save order")]
    Save,
    #[text("Print size")]
    Size,
    #[text("Finish")]
    Finish,
    #[text("Add print")]
    Add,
    #[text("Add another {0}, {1}")]
    Increase(Paper, Finish),
    #[text("One fewer {0}, {1}")]
    Decrease(Paper, Finish),
    #[text("Remove {0}, {1}")]
    Remove(Paper, Finish),
    #[text("Add at least one print.")]
    NoLines,
    #[text("Enter a customer name.")]
    MissingCustomer,
    #[text("Use up to 32 characters.")]
    LongName,
    #[text("Print order")]
    Contents,
    #[text("{0} at ${1} each")]
    Quantity(u32, u32),
    #[text("{0}  ·  {1}")]
    Spec(Paper, Finish),
    #[text("Order total  ${0}")]
    Due(u32),
    #[text("Production plan")]
    Plan,
    #[text("Paper and boards for orders still in the queue.")]
    PlanHint,
    #[text("Sheets needed")]
    Sheets,
    #[text("Mounting boards")]
    Boards,
    #[text("Rush sheets")]
    Urgent,
    #[text("Ready for pickup")]
    Pickup,
    #[text("Collected sales")]
    Sales,
    #[text("View ready orders")]
    ShowReady,
    #[text("View rush orders")]
    ShowRush,
    #[text("View queue")]
    ShowQueue,
    #[text("Sheets by size")]
    Stock,
    #[text("1 sheet")]
    OneSheet,
    #[text("{0} sheets")]
    SheetCount(u32),
    #[text("1 board")]
    OneBoard,
    #[text("{0} boards")]
    BoardCount(u32),
    #[text("{0} rush")]
    RushCount(u32),
}

#[name(Id)]
enum Ids {
    Query,
    Name,
    Size,
    Finish,
    Table,
    Shown,
    Due,
    Sales,
    Pickup,
    Sheets,
    Boards,
    Urgent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Spec {
    paper: Paper,
    finish: Finish,
}

impl Spec {
    fn price(self) -> u32 {
        self.paper.price() + if self.finish == Finish::Mounted { 3 } else { 0 }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Line {
    spec: Spec,
    quantity: u32,
}

impl Line {
    fn total(self) -> u32 {
        self.quantity * self.spec.price()
    }
}

#[derive(Clone, Default, PartialEq, Model)]
struct Basket {
    customer: String,
    rush: bool,
    lines: Vec<Line>,
}

impl Basket {
    fn name_error(&self) -> Option<Msg> {
        match self.customer.trim().chars().count() {
            0 => Some(Msg::MissingCustomer),
            1..=32 => None,
            _ => Some(Msg::LongName),
        }
    }

    fn add(&mut self, spec: Spec) {
        if let Some(line) = self.lines.iter_mut().find(|line| line.spec == spec) {
            line.quantity += 1;
        } else {
            self.lines.push(Line { spec, quantity: 1 });
        }
    }

    fn subtract(&mut self, spec: Spec) {
        if let Some(line) = self.lines.iter_mut().find(|line| line.spec == spec) {
            line.quantity -= 1;
        }
        self.lines.retain(|line| line.quantity > 0);
    }

    fn count(&self) -> u32 {
        self.lines.iter().map(|line| line.quantity).sum()
    }
    fn fee(&self) -> u32 {
        if self.rush { 15 } else { 0 }
    }
    fn total(&self) -> u32 {
        self.lines.iter().map(|line| line.total()).sum::<u32>() + self.fee()
    }
}

#[derive(Clone, PartialEq)]
struct Order {
    id: u32,
    stage: Stage,
    basket: Basket,
}

fn samples() -> Vec<Order> {
    use Finish::{Mounted, Print};
    use Paper::{Gallery, Portrait, Poster, Small};
    use Stage::{Collected, Queued, Ready};
    let sample = |id, customer: &str, stage, rush, parts: &[(Paper, Finish, u32)]| Order {
        id,
        stage,
        basket: Basket {
            customer: customer.into(),
            rush,
            lines: parts
                .iter()
                .map(|&(paper, finish, quantity)| Line {
                    spec: Spec { paper, finish },
                    quantity,
                })
                .collect(),
        },
    };
    vec![
        sample(101, "Mara Bell", Collected, false, &[(Gallery, Mounted, 2)]),
        sample(102, "Orchid Books", Ready, false, &[(Portrait, Print, 4)]),
        sample(
            103,
            "Idris Kent",
            Queued,
            false,
            &[(Gallery, Mounted, 1), (Poster, Print, 3)],
        ),
        sample(104, "Sierra House", Ready, true, &[(Portrait, Mounted, 3)]),
        sample(
            105,
            "Café Lumen",
            Queued,
            false,
            &[(Small, Print, 8), (Poster, Mounted, 2)],
        ),
        sample(
            106,
            "Noor Park",
            Queued,
            true,
            &[(Portrait, Mounted, 5), (Small, Print, 2)],
        ),
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Orders,
    Editor,
    Production,
}

#[derive(Default, Model)]
struct Filters {
    query: String,
    stage: Option<Stage>,
    rush: bool,
}

impl Filters {
    fn matches(&self, order: &Order, query: &str) -> bool {
        self.stage.is_none_or(|s| order.stage == s)
            && (!self.rush || order.basket.rush)
            && (query.is_empty()
                || fold(&order.basket.customer).contains(query)
                || format!("#{}", order.id).contains(query))
    }
}

// The order desk owns both the saved records and a separate draft. Cancelling
// discards the draft without having to reverse writes to the selected order.
#[derive(Clone, Copy)]
struct Desk<'b> {
    orders: Keyed<'b, u32, Order>,
    page: Input<'b, Page>,
    filters: ModelHandle<'b, Filters>,
    selected: Input<'b, Option<u32>>,
    editing: Input<'b, Option<u32>>,
    draft: ModelHandle<'b, Basket>,
    tried: Input<'b, bool>,
    paper: Input<'b, Paper>,
    finish: Input<'b, Finish>,
}

impl<'b> Desk<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        let orders = cx.keyed::<u32, Order>();
        for order in samples() {
            cx.insert(orders, order.id, order);
        }
        Self {
            orders,
            page: cx.input(Page::Orders),
            filters: cx.model(Filters::default()),
            selected: cx.input(Some(106)),
            editing: cx.input(None),
            draft: cx.model(Basket::default()),
            tried: cx.input(false),
            paper: cx.input(Paper::Small),
            finish: cx.input(Finish::Print),
        }
    }

    fn open(self, cx: &mut Ui<'b>, id: Option<u32>, duplicate: bool) {
        let source = id.and_then(|id| cx.get(self.orders, &id));
        if !duplicate && source.is_some_and(|order| order.stage != Stage::Queued) {
            return;
        }
        let basket = source.map(|order| order.basket.clone()).unwrap_or_default();
        cx[self.draft] = basket;
        cx[self.editing] = if duplicate { None } else { id };
        cx[self.tried] = false;
        cx[self.paper] = Paper::Small;
        cx[self.finish] = Finish::Print;
        cx[self.page] = Page::Editor;
    }

    fn save(self, cx: &mut Ui<'b>) {
        cx[self.tried] = true;
        let mut basket = cx[self.draft].clone();
        if basket.name_error().is_some() || basket.lines.is_empty() {
            return;
        }
        basket.customer = basket.customer.trim().into();
        let id = cx[self.editing]
            .unwrap_or_else(|| cx.iter(self.orders).map(|(&id, _)| id).max().unwrap_or(100) + 1);
        cx.insert(
            self.orders,
            id,
            Order {
                id,
                stage: Stage::Queued,
                basket,
            },
        );
        cx[self.filters] = Filters::default();
        cx[self.selected] = Some(id);
        cx[self.page] = Page::Orders;
    }

    fn advance(self, cx: &mut Ui<'b>, id: u32) {
        let order = &mut cx[&self.orders.entry(id)];
        order.stage = match order.stage {
            Stage::Queued => Stage::Ready,
            Stage::Ready => Stage::Collected,
            Stage::Collected => return,
        };
    }

    fn queue(self, cx: &mut Ui<'b>) -> Element<'b> {
        let query = cx.derive(move |cx| fold(cx[self.filters.query].trim()));
        let shown = cx.select(self.orders, move |cx, order| {
            cx[self.filters]
                .matches(order, &cx[query])
                .then_some(Reverse(order.id))
        });
        // Keep the selected key while the filter hides it. The details
        // follow the same selection as the table and return when it clears.
        let picked = cx.derive(move |cx| shown.get(cx, &cx[self.selected]?).cloned());
        let table = Table::new(shown)
            .id(Ids::Table)
            .label(Msg::Queue)
            .selection(self.selected)
            .behavior(Behavior::Replace)
            .disallow_empty()
            .column(|c| {
                c.text(Msg::Order, |_, o| Msg::Number(o.id))
                    .sort_by_key(|o| o.id)
                    .width(px(88.))
            })
            .column(|c| {
                c.text(Msg::Customer, |_, o| Text::data(o.basket.customer.clone()))
                    .sort_by_key(|o| fold(&o.basket.customer))
                    .row_header()
                    .width(px(190.))
                    .flex(1.)
            })
            .column(|c| c.text(Msg::Stage, |_, o| o.stage).width(px(120.)))
            .column(|c| {
                c.text(Msg::Service, |_, o| {
                    if o.basket.rush {
                        Msg::Rush
                    } else {
                        Msg::Standard
                    }
                })
                .width(px(110.))
            })
            .column(|c| {
                c.text(Msg::Prints, |_, o| Text::data(o.basket.count().to_string()))
                    .sort_by_key(|o| o.basket.count())
                    .width(px(84.))
                    .align(Align::End)
            })
            .column(|c| {
                c.text(Msg::Total, |_, o| Msg::Money(o.basket.total()))
                    .sort_by_key(|o| o.basket.total())
                    .width(px(98.))
                    .align(Align::End)
            })
            .empty(Msg::Empty);

        column().gap_4().children((
            row().gap_3().items_center().children((
                label(Msg::Queue).text_2xl().font_bold(),
                text(move |cx| Msg::Shown(shown.len(cx)))
                    .id(Ids::Shown)
                    .text_sm()
                    .text_color(ColorToken::MutedForeground),
                spacer(),
                Button::new(Msg::New)
                    .icon(IconName::Plus)
                    .primary()
                    .on_press(move |cx| self.open(cx, None, false)),
            )),
            row().gap_3().items_center().children((
                div().flex_1().child(
                    TextInput::new(self.filters.query)
                        .id(Ids::Query)
                        .label(Msg::Search)
                        .placeholder(Msg::Search)
                        .search(),
                ),
                Select::new(self.filters.stage)
                    .accessibility_label(Msg::Stage)
                    .w(px(150.))
                    .placeholder(Msg::All)
                    .items(Stage::ALL)
                    .clearable(),
                Checkbox::new(self.filters.rush).label(Msg::RushOnly),
                Button::new(Msg::Clear)
                    .ghost()
                    .on_press(move |cx| cx[self.filters] = Filters::default()),
            )),
            div()
                .h(px(314.))
                .rounded_lg()
                .border_1()
                .border_color(Sides::ALL, ColorToken::Border)
                .overflow_hidden()
                .child(table),
            self.details(cx, picked),
        ))
    }

    fn details(self, cx: &mut Ui<'b>, picked: Derived<'b, Option<Order>>) -> Element<'b> {
        let active = cx.derive(picked.project(Option::is_some));
        let missing = cx.derive(picked.project(Option::is_none));
        let lines = for_each(move |cx| {
            cx[picked]
                .as_ref()
                .map(|o| o.basket.lines.clone())
                .unwrap_or_default()
        })
        .key(line_key)
        .row_element(|r| {
            let line = r.item;
            row().gap_4().items_center().children((
                text(move |cx| Msg::Spec(cx[line].spec.paper, cx[line].spec.finish)).flex_1(),
                text(move |cx| Msg::Quantity(cx[line].quantity, cx[line].spec.price())),
                text(move |cx| Msg::Money(cx[line].total()))
                    .w(px(96.))
                    .text_right()
                    .font_medium(),
            ))
        });
        let controls = row().gap_2().items_center().children((
            text(move |cx| {
                cx[picked]
                    .as_ref()
                    .map(|o| Text::from(Msg::Ticket(o.id, o.basket.customer.clone())))
                    .unwrap_or_default()
            })
            .flex_1()
            .truncate()
            .font_semibold()
            .text_lg(),
            Button::new(Msg::Duplicate)
                .icon(IconName::Copy)
                .outline()
                .on_press(move |cx| {
                    if let Some(id) = cx[picked].as_ref().map(|o| o.id) {
                        self.open(cx, Some(id), true);
                    }
                }),
            Button::new(Msg::Edit)
                .icon(IconName::Pencil)
                .outline()
                .disabled(move |cx| cx[picked].as_ref().is_none_or(|o| o.stage != Stage::Queued))
                .on_press(move |cx| {
                    if let Some(id) = cx[picked].as_ref().map(|o| o.id) {
                        self.open(cx, Some(id), false);
                    }
                }),
            Button::blank()
                .primary()
                .label_with(move |cx| match &cx[picked] {
                    Some(o) if o.stage == Stage::Ready => Msg::Collect(o.basket.total()),
                    Some(o) if o.stage == Stage::Collected => Msg::Paid,
                    _ => Msg::MarkReady,
                })
                .disabled(move |cx| {
                    cx[picked]
                        .as_ref()
                        .is_none_or(|o| o.stage == Stage::Collected)
                })
                .on_press(move |cx| {
                    if let Some(id) = cx[picked].as_ref().map(|o| o.id) {
                        self.advance(cx, id);
                    }
                }),
        ));
        column().rounded_lg().bg(ColorToken::Muted).p_4().children((
            label(Msg::SelectOrder).visible_if(missing),
            column()
                .gap_3()
                .children((
                    controls,
                    div()
                        .h(px(98.))
                        .child(ScrollArea::new(column().gap_2().text_sm().child(lines))),
                    row().items_center().gap_2().children((
                        label(Msg::Fee).text_sm(),
                        text(move |cx| {
                            Msg::Money(cx[picked].as_ref().map_or(0, |o| o.basket.fee()))
                        })
                        .text_sm(),
                        spacer(),
                        text(move |cx| {
                            Msg::Due(cx[picked].as_ref().map_or(0, |o| o.basket.total()))
                        })
                        .id(Ids::Due)
                        .font_semibold(),
                    )),
                ))
                .visible_if(active),
        ))
    }

    fn editor(self, cx: &mut Ui<'b>) -> Element<'b> {
        let draft = self.draft;
        let need_lines = cx.derive(move |cx| cx[self.tried] && cx[draft.lines].is_empty());
        let lines = for_each(draft.lines.read())
            .key(line_key)
            .row_element(move |r| {
                let line = r.item;
                let spec = r.cx[line].spec;
                let Spec { paper, finish } = spec;
                row()
                    .gap_3()
                    .p_3()
                    .items_center()
                    .rounded_lg()
                    .bg(ColorToken::Muted)
                    .children((
                        column().gap_1().flex_1().children((
                            label(Msg::Spec(paper, finish)).font_medium(),
                            text(move |cx| Msg::Quantity(cx[line].quantity, spec.price()))
                                .text_sm(),
                        )),
                        Button::icon_only(IconName::Minus, Msg::Decrease(paper, finish))
                            .outline()
                            .on_press(move |cx| cx[draft].subtract(spec)),
                        text(move |cx| Text::data(cx[line].quantity.to_string()))
                            .w(px(40.))
                            .text_center(),
                        Button::icon_only(IconName::Plus, Msg::Increase(paper, finish))
                            .outline()
                            .on_press(move |cx| cx[draft].add(spec)),
                        text(move |cx| Msg::Money(cx[line].total()))
                            .w(px(94.))
                            .text_right()
                            .font_semibold(),
                        Button::icon_only(IconName::Trash, Msg::Remove(paper, finish))
                            .ghost()
                            .on_press(move |cx| cx[draft.lines].retain(|item| item.spec != spec)),
                    ))
            });

        column().gap_5().children((
            text(move |cx| cx[self.editing].map_or(Msg::New, Msg::Editing))
                .text_2xl()
                .font_bold(),
            row().items_center().gap_6().children((
                div().flex_1().child(
                    Field::new(Msg::Customer, TextInput::new(draft.customer).id(Ids::Name))
                        .required()
                        .error(move |cx| {
                            if cx[self.tried] {
                                cx[draft].name_error()
                            } else {
                                None
                            }
                        }),
                ),
                Checkbox::new(draft.rush).label(Msg::AddRush),
            )),
            panel().children((
                label(Msg::Contents).text_lg().font_semibold(),
                row().items_end().gap_3().children((
                    div().flex_1().child(
                        Field::labelled(Msg::Size).control(
                            Select::new(self.paper.optional())
                                .id(Ids::Size)
                                .items(Paper::ALL)
                                .w_full(),
                        ),
                    ),
                    div().flex_1().child(
                        Field::labelled(Msg::Finish).control(
                            Select::new(self.finish.optional())
                                .id(Ids::Finish)
                                .items(Finish::ALL)
                                .w_full(),
                        ),
                    ),
                    Button::new(Msg::Add)
                        .icon(IconName::Plus)
                        .outline()
                        .on_press(move |cx| {
                            let spec = Spec {
                                paper: cx[self.paper],
                                finish: cx[self.finish],
                            };
                            cx[draft].add(spec);
                        }),
                )),
                label(Msg::NoLines)
                    .text_color(ColorToken::Destructive)
                    .visible_if(need_lines),
                div()
                    .h(px(252.))
                    .child(ScrollArea::new(column().gap_2().child(lines))),
                row().gap_2().items_center().children((
                    label(Msg::Fee).text_sm(),
                    text(move |cx| Msg::Money(cx[draft].fee())).text_sm(),
                    spacer(),
                    text(move |cx| Msg::Due(cx[draft].total()))
                        .text_xl()
                        .font_bold(),
                )),
            )),
            row().items_center().gap_3().children((
                spacer(),
                Button::new(Msg::Cancel)
                    .outline()
                    .on_press(move |cx| cx[self.page] = Page::Orders),
                Button::new(Msg::Save)
                    .icon(IconName::Check)
                    .primary()
                    .on_press(move |cx| self.save(cx)),
            )),
        ))
    }

    fn jump(self, stage: Stage, rush: bool, caption: Msg) -> Button<'b> {
        Button::new(caption).outline().on_press(move |cx| {
            cx[self.filters] = Filters {
                stage: Some(stage),
                rush,
                ..Filters::default()
            };
            cx[self.selected] = None;
            cx[self.page] = Page::Orders;
        })
    }

    fn production(self, cx: &mut Ui<'b>) -> Element<'b> {
        let pending = cx.filter(self.orders, |_, o| o.stage == Stage::Queued);
        let ready = cx.filter(self.orders, |_, o| o.stage == Stage::Ready);
        let paid = cx.filter(self.orders, |_, o| o.stage == Stage::Collected);
        let pickup = cx.sum(ready, |_, o| o.basket.total());
        let sales = cx.sum(paid, |_, o| o.basket.total());
        let sheets = cx.sum(pending, |_, o| o.basket.count());
        let boards = cx.sum(pending, |_, o| mounted(&o.basket, None));
        let urgent = cx.sum(
            pending,
            |_, o| if o.basket.rush { o.basket.count() } else { 0 },
        );

        let stock = Paper::ALL.map(|paper| {
            let needed = cx.sum(pending, move |_, o| quantity(&o.basket, paper));
            let mounts = cx.sum(pending, move |_, o| mounted(&o.basket, Some(paper)));
            let rush = cx.sum(pending, move |_, o| {
                if o.basket.rush {
                    quantity(&o.basket, paper)
                } else {
                    0
                }
            });
            row().items_center().gap_4().py_3().children((
                label(paper).w(px(104.)).font_medium(),
                div()
                    .flex_1()
                    .h_3()
                    .rounded_full()
                    .bg(ColorToken::Muted)
                    .child(div().h_full().rounded_full().bg(rgb(0x118477)).style_with(
                        move |cx, style| {
                            style.w(relative(cx[needed] as f32 / cx[sheets].max(1) as f32))
                        },
                    )),
                text(move |cx| match cx[needed] {
                    1 => Msg::OneSheet,
                    n => Msg::SheetCount(n),
                })
                .w(px(92.))
                .text_right(),
                text(move |cx| match cx[mounts] {
                    1 => Msg::OneBoard,
                    n => Msg::BoardCount(n),
                })
                .w(px(92.))
                .text_right(),
                text(move |cx| Msg::RushCount(cx[rush]))
                    .w(px(76.))
                    .text_right(),
            ))
        });

        column().gap_5().children((
            column().gap_1().children((
                label(Msg::Plan).text_2xl().font_bold(),
                label(Msg::PlanHint)
                    .text_sm()
                    .text_color(ColorToken::MutedForeground),
            )),
            row().gap_4().children((
                metric(Msg::Sheets, Ids::Sheets, sheets, IconName::File),
                metric(Msg::Boards, Ids::Boards, boards, IconName::Image),
                metric(Msg::Urgent, Ids::Urgent, urgent, IconName::Clock),
            )),
            panel().children((
                label(Msg::Stock).text_lg().font_semibold(),
                column().children(stock),
                row().gap_3().children((
                    self.jump(Stage::Queued, false, Msg::ShowQueue),
                    self.jump(Stage::Queued, true, Msg::ShowRush),
                )),
            )),
            row().gap_4().children((
                panel().flex_1().children((
                    label(Msg::Pickup).text_sm(),
                    text(move |cx| Msg::Money(cx[pickup]))
                        .id(Ids::Pickup)
                        .text_2xl()
                        .font_bold(),
                    self.jump(Stage::Ready, false, Msg::ShowReady),
                )),
                panel().flex_1().children((
                    label(Msg::Sales).text_sm(),
                    text(move |cx| Msg::Money(cx[sales]))
                        .id(Ids::Sales)
                        .text_2xl()
                        .font_bold(),
                )),
            )),
        ))
    }
}

fn line_key(line: &Line) -> (u8, u8) {
    (line.spec.paper as u8, line.spec.finish as u8)
}

fn quantity(order: &Basket, paper: Paper) -> u32 {
    order
        .lines
        .iter()
        .filter(|line| line.spec.paper == paper)
        .map(|line| line.quantity)
        .sum()
}

fn mounted(order: &Basket, size: Option<Paper>) -> u32 {
    order
        .lines
        .iter()
        .filter(|line| {
            line.spec.finish == Finish::Mounted && size.is_none_or(|paper| line.spec.paper == paper)
        })
        .map(|line| line.quantity)
        .sum()
}

fn panel<'b>() -> Element<'b> {
    column()
        .p_5()
        .gap_4()
        .rounded_xl()
        .border_1()
        .border_color(Sides::ALL, ColorToken::Border)
}

fn metric<'b>(label_text: Msg, id: Ids, value: Derived<'b, u32>, symbol: IconName) -> Element<'b> {
    column()
        .flex_1()
        .bg(rgb(0x123d3a))
        .text_color(rgb(0xf8fffc))
        .rounded_xl()
        .p_5()
        .gap_2()
        .children((
            row()
                .items_center()
                .gap_2()
                .children((icon(symbol).size_4(), label(label_text).text_sm())),
            text(move |cx| Text::data(cx[value].to_string()))
                .id(id)
                .text_3xl()
                .font_bold(),
        ))
}

#[view]
fn studio<'b>(cx: &mut Ui<'b>) {
    let desk = Desk::new(cx);
    let orders = cx.derive(move |cx| cx[desk.page] == Page::Orders);
    let editor = cx.derive(move |cx| cx[desk.page] == Page::Editor);
    let production = cx.derive(move |cx| cx[desk.page] == Page::Production);
    column()
        .max_w(px(1056.))
        .mx_auto()
        .p_6()
        .gap_6()
        .bg(ColorToken::Background)
        .children((
            row().items_center().gap_3().children((
                div()
                    .size_9()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .bg(rgb(0x123d3a))
                    .text_color(rgb(0xffffff))
                    .child(icon(IconName::Image).size_5()),
                label(Msg::Lab).text_xl().font_bold(),
                spacer(),
                ButtonGroup::new()
                    .outline()
                    .selected(desk.page)
                    .disabled_by(editor)
                    .option(Page::Orders, Button::new(Msg::Orders).icon(IconName::Inbox))
                    .option(
                        Page::Production,
                        Button::new(Msg::Production).icon(IconName::ChartBar),
                    ),
            )),
            desk.queue(cx).visible_if(orders),
            desk.editor(cx).visible_if(editor),
            desk.production(cx).visible_if(production),
        ))
}

fn walkthrough(save_to: Option<&std::path::Path>) {
    let mut app = Harness::rx(1100., 872., studio);
    let snapshot = |app: &Harness, name: &str| {
        if let Some(folder) = save_to {
            app.save_svg(folder.join(name));
        }
    };
    assert_eq!(app.text(Ids::Shown), "6 shown");
    snapshot(&app, "queue.svg");
    app.click(Role::Button.named(Msg::Edit))
        .click(Ids::Size)
        .click(Role::Option.named(Paper::Poster))
        .click(Role::Button.named(Msg::Add));
    assert!(app.exists("Order total  $90"));
    snapshot(&app, "editor.svg");
    app.click(Role::Button.named(Msg::Save))
        .click(Role::Radio.named(Msg::Production));
    assert_eq!(app.text(Ids::Sheets), "22");
    assert!(app.exists("1 sheet") && app.exists("1 board"));
    snapshot(&app, "production.svg");
}

fn main() {
    let path = std::path::Path::new("target/frames/studio_queue");
    walkthrough(Some(path));
    println!(
        "Saved queue, editor and production SVGs to {}",
        path.display()
    );
}

#[test]
fn edit_and_report() {
    let path = std::env::var_os("CRAFT_STUDIO_SHOTS").map(std::path::PathBuf::from);
    walkthrough(path.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_layout(app: &mut TestApp) {
        app.expect_no_overflow();
        app.expect_no_text_overlap();
        app.expect_accessible();
    }

    #[ui_test]
    #[devices(tablet, desktop)]
    #[themes(light, dark)]
    fn create_print_and_collect(app: &mut TestApp) {
        app.mount(studio);
        check_layout(app);
        app.button(Msg::New).click();
        app.button(Msg::Save).click();
        assert!(app.harness().exists("Enter a customer name."));
        assert!(app.harness().exists("Add at least one print."));
        app.get(Ids::Name)
            .type_text("June Carter")
            .expect_value("June Carter");
        app.button(Msg::Add).click();
        app.button(Msg::Increase(Paper::Small, Finish::Print))
            .press(Key::Enter);
        app.get(Ids::Size).click();
        app.control(Role::Option, Paper::Poster).click();
        app.get(Ids::Finish).click();
        app.control(Role::Option, Finish::Mounted).click();
        app.button(Msg::Add).click();
        app.checkbox(Msg::AddRush).click();
        assert!(app.harness().exists("Order total  $38"));
        check_layout(app);
        app.button(Msg::Save).click();
        app.get(Ids::Shown).expect_text("7 shown");
        app.get(Ids::Due).expect_text("Order total  $38");

        app.radio(Msg::Production).click();
        app.get(Ids::Sheets).expect_text("24");
        app.get(Ids::Boards).expect_text("9");
        app.get(Ids::Urgent).expect_text("10");
        check_layout(app);
        app.button(Msg::ShowRush).click();
        app.get(Ids::Shown).expect_text("2 shown");
        app.get("June Carter").click();
        app.button(Msg::MarkReady).click();
        app.get(Ids::Shown).expect_text("1 shown");
        assert!(!app.harness().exists("June Carter"));

        app.radio(Msg::Production).click();
        app.get(Ids::Sheets).expect_text("21");
        app.get(Ids::Pickup).expect_text("$118");
        app.button(Msg::ShowReady).click();
        app.get("June Carter").click();
        app.button(Msg::Edit).expect_state(State::Disabled, true);
        app.button(Msg::Collect(38)).press(Key::Enter);
        app.radio(Msg::Production).click();
        app.get(Ids::Sales).expect_text("$80");
        app.get(Ids::Pickup).expect_text("$80");
    }

    #[ui_test]
    fn finish_the_last_batch(app: &mut TestApp) {
        app.mount(studio);
        app.radio(Msg::Production).click();
        app.button(Msg::ShowQueue).click();
        for customer in ["Noor Park", "Café Lumen", "Idris Kent"] {
            app.get(customer).click();
            app.button(Msg::MarkReady).click();
        }
        assert!(app.harness().exists("No matching orders"));
        app.radio(Msg::Production).click();
        app.get(Ids::Sheets).expect_text("0");
        app.get(Ids::Boards).expect_text("0");
        app.get(Ids::Urgent).expect_text("0");
        app.get(Ids::Pickup).expect_text("$277");
        check_layout(app);
    }

    #[ui_test]
    fn filtering_hides_and_restores_the_same_order(app: &mut TestApp) {
        app.mount(studio);
        app.get("Café Lumen").click();
        app.expect_message(Msg::Ticket(105, "Café Lumen".into()));
        app.expect_message(Msg::Due(62));

        app.searchbox(Msg::Search).type_text("Noor");
        app.get(Ids::Shown).expect_text("1 shown");
        app.expect_message(Msg::SelectOrder);
        app.expect_no_message(Msg::Ticket(105, "Café Lumen".into()));
        app.expect_no_message(Msg::Due(62));

        app.button(Msg::Clear).click();
        app.expect_no_message(Msg::SelectOrder);
        app.expect_message(Msg::Ticket(105, "Café Lumen".into()));
        app.expect_message(Msg::Due(62));
    }

    #[ui_test]
    fn filter_sort_cancel_and_duplicate(app: &mut TestApp) {
        app.mount(studio);
        app.control(Role::ColumnHeader, Msg::Total).click();
        let names: Vec<_> = app
            .harness()
            .texts()
            .into_iter()
            .filter(|name| samples().iter().any(|o| o.basket.customer == *name))
            .collect();
        assert_eq!(names.first().unwrap(), "Orchid Books");
        app.searchbox(Msg::Search).type_text("CAFE");
        app.get(Ids::Shown).expect_text("1 shown");
        app.get("Café Lumen").click();
        app.get(Ids::Due).expect_text("Order total  $62");
        app.button(Msg::Edit).click();
        app.button(Msg::Remove(Paper::Poster, Finish::Mounted))
            .click();
        app.button(Msg::Decrease(Paper::Small, Finish::Print))
            .click();
        assert!(app.harness().exists("Order total  $28"));
        app.button(Msg::Cancel).click();
        app.get(Ids::Due).expect_text("Order total  $62");
        app.searchbox(Msg::Search).expect_value("CAFE");
        app.checkbox(Msg::RushOnly).click();
        assert!(app.harness().exists("No matching orders"));
        app.button(Msg::Clear).click();
        app.combobox(Msg::Stage).click();
        app.control(Role::Option, Stage::Collected).click();
        app.get("Mara Bell").click();
        app.button(Msg::Paid).expect_state(State::Disabled, true);
        app.button(Msg::Duplicate).click();
        app.button(Msg::Save).click();
        app.get(Ids::Shown).expect_text("7 shown");
        app.get(Ids::Due).expect_text("Order total  $42");
        app.button(Msg::Edit).expect_state(State::Disabled, false);
        app.radio(Msg::Production).click();
        app.get(Ids::Sales).expect_text("$42");
        app.get(Ids::Boards).expect_text("10");
    }
}
