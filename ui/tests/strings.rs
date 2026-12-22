//! Phase D's gates (`docs/history/STYLING.md` §5): recipes and strings injected per
//! subtree, a complete French translation, the identity and pseudo
//! locales, messages' keys, and one component driven by a signal, a store
//! field and `controlled(…)`.

use craft_ui::components::ButtonVariant;
use craft_ui::rx::components::{AlertDialog, Button, Checkbox};
use craft_ui::exhaustive;
use craft_ui::looks::{self, ButtonOptions};
use craft_ui::name::Message;
use craft_ui::prelude::*;
use craft_ui::recipe::{Kit, Look, Recipe};
use craft_ui::strings::{self, KitMessage, Locale, Strings};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Branded,
    Plain,
    Agree,
}
impl Names<kind::Id> for Ids {}

/// French for every kit message. Matched exhaustively: when the kit adds a
/// message, this stops compiling until it is translated.
struct French;

impl Strings<KitMessage> for French {
    fn text(&self, message: &KitMessage) -> String {
        match message.as_exhaustive() {
            exhaustive::KitMessageRef::Close => "Fermer".into(),
            exhaustive::KitMessageRef::Clear => "Effacer".into(),
            exhaustive::KitMessageRef::MarkdownNote => "Remarque".into(),
            exhaustive::KitMessageRef::MarkdownTip => "Conseil".into(),
            exhaustive::KitMessageRef::MarkdownImportant => "Important".into(),
            exhaustive::KitMessageRef::MarkdownWarning => "Avertissement".into(),
            exhaustive::KitMessageRef::MarkdownCaution => "Attention".into(),
            exhaustive::KitMessageRef::Commands => "Commandes".into(),
            exhaustive::KitMessageRef::CommandSearch => "Tapez une commande ou recherchez…".into(),
            exhaustive::KitMessageRef::Minimize => "Réduire".into(),
            exhaustive::KitMessageRef::Maximize => "Agrandir".into(),
            exhaustive::KitMessageRef::Restore => "Restaurer".into(),
            exhaustive::KitMessageRef::CloseWindow => "Fermer la fenêtre".into(),
            exhaustive::KitMessageRef::ResizeHandle => "Redimensionner".into(),
            exhaustive::KitMessageRef::Calendar => "Calendrier".into(),
            exhaustive::KitMessageRef::CalendarGridName(name, month) => format!("{name}, {month}"),
            exhaustive::KitMessageRef::TodayDate(date) => format!("Aujourd’hui, {date}"),
            exhaustive::KitMessageRef::PickDate => "Choisir une date".into(),
            exhaustive::KitMessageRef::DateMonth => "Mois".into(),
            exhaustive::KitMessageRef::DateDay => "Jour".into(),
            exhaustive::KitMessageRef::DateYear => "Année".into(),
            exhaustive::KitMessageRef::DateMonthPlaceholder => "mm".into(),
            exhaustive::KitMessageRef::DateDayPlaceholder => "jj".into(),
            exhaustive::KitMessageRef::DateYearPlaceholder => "aaaa".into(),
            exhaustive::KitMessageRef::DateRequired => "Saisissez une date complète.".into(),
            exhaustive::KitMessageRef::DateRangeRequired => "Saisissez une période complète.".into(),
            exhaustive::KitMessageRef::StartDate => "Date de début".into(),
            exhaustive::KitMessageRef::EndDate => "Date de fin".into(),
            exhaustive::KitMessageRef::StartTime => "Heure de début".into(),
            exhaustive::KitMessageRef::EndTime => "Heure de fin".into(),
            exhaustive::KitMessageRef::OpenCalendar => "Ouvrir le calendrier".into(),
            exhaustive::KitMessageRef::ToggleSidebar => "Afficher ou masquer la barre latérale".into(),
            exhaustive::KitMessageRef::SelectAllRows => "Sélectionner toutes les lignes".into(),
            exhaustive::KitMessageRef::SelectRow => "Sélectionner la ligne".into(),
            exhaustive::KitMessageRef::NoRows => "Aucune ligne".into(),
            exhaustive::KitMessageRef::Hour => "Heure".into(),
            exhaustive::KitMessageRef::Minute => "Minute".into(),
            exhaustive::KitMessageRef::Second => "Seconde".into(),
            exhaustive::KitMessageRef::Period => "AM ou PM".into(),
            exhaustive::KitMessageRef::Am => "AM".into(),
            exhaustive::KitMessageRef::Pm => "PM".into(),
            exhaustive::KitMessageRef::Formatted(text) => text.clone(),
            exhaustive::KitMessageRef::PickColor => "Choisir une couleur".into(),
            exhaustive::KitMessageRef::Hue => "Teinte".into(),
            exhaustive::KitMessageRef::Saturation => "Saturation".into(),
            exhaustive::KitMessageRef::Lightness => "Luminosité".into(),
            exhaustive::KitMessageRef::Opacity => "Opacité".into(),
            exhaustive::KitMessageRef::Brightness => "Brillance".into(),
            exhaustive::KitMessageRef::ColorRed => "Rouge".into(),
            exhaustive::KitMessageRef::ColorGreen => "Vert".into(),
            exhaustive::KitMessageRef::ColorBlue => "Bleu".into(),
            exhaustive::KitMessageRef::HexCode => "Code hexadécimal".into(),
            exhaustive::KitMessageRef::ColorRequired => "Saisissez une couleur.".into(),
            exhaustive::KitMessageRef::Carousel => "Carrousel".into(),
            exhaustive::KitMessageRef::CodeEditor => "Éditeur de code".into(),
            exhaustive::KitMessageRef::LineColumn(l, c) => format!("Ligne {l}, col. {c}"),
            exhaustive::KitMessageRef::SelectedChars(n) => format!("{n} sélectionnés"),
            exhaustive::KitMessageRef::SelectedLines(l, c) => format!("{l} lignes, {c} caractères sélectionnés"),
            exhaustive::KitMessageRef::PlainText => "Texte brut".into(),
            exhaustive::KitMessageRef::Changes => "Modifications".into(),
            exhaustive::KitMessageRef::OldLine => "Ancienne ligne".into(),
            exhaustive::KitMessageRef::NewLine => "Nouvelle ligne".into(),
            exhaustive::KitMessageRef::DiffCode => "Code".into(),
            exhaustive::KitMessageRef::BeforeText => "Avant".into(),
            exhaustive::KitMessageRef::AfterText => "Après".into(),
            exhaustive::KitMessageRef::AddedLine => "ajoutée".into(),
            exhaustive::KitMessageRef::DeletedLine => "supprimée".into(),
            exhaustive::KitMessageRef::MovedLine => "déplacée".into(),
            exhaustive::KitMessageRef::ShowUnchanged(n) => format!("Afficher {n} lignes inchangées"),
            exhaustive::KitMessageRef::ExpandRow(n) => format!("Développer {n}"),
            exhaustive::KitMessageRef::CollapseRow(n) => format!("Réduire {n}"),
            exhaustive::KitMessageRef::Expand => "Développer".into(),
            exhaustive::KitMessageRef::Collapse => "Réduire".into(),
            exhaustive::KitMessageRef::ChangeOf(n, of) => format!("Modification {n} sur {of}"),
            exhaustive::KitMessageRef::ChangeCount(n) => format!("Modifications : {n}"),
            exhaustive::KitMessageRef::NoChanges => "Aucune modification".into(),
            exhaustive::KitMessageRef::SlideOf(n, of) => format!("Diapositive {n} sur {of}"),
            exhaustive::KitMessageRef::SortedAscending => "tri croissant".into(),
            exhaustive::KitMessageRef::SortedDescending => "tri décroissant".into(),
            exhaustive::KitMessageRef::Chart => "Graphique".into(),
            exhaustive::KitMessageRef::Ok => "Valider".into(),
            exhaustive::KitMessageRef::Cancel => "Annuler".into(),
            exhaustive::KitMessageRef::Previous => "Précédent".into(),
            exhaustive::KitMessageRef::Next => "Suivant".into(),
            exhaustive::KitMessageRef::Page(n) => format!("Page {n}"),
            exhaustive::KitMessageRef::Pagination => "Pagination".into(),
            exhaustive::KitMessageRef::Breadcrumb => "Fil d'Ariane".into(),
            exhaustive::KitMessageRef::Select => "Choisir…".into(),
            exhaustive::KitMessageRef::Search => "Rechercher…".into(),
            exhaustive::KitMessageRef::NoMatches => "Aucun résultat".into(),
            exhaustive::KitMessageRef::ShowOptions => "Afficher les options".into(),
            exhaustive::KitMessageRef::Cut => "Couper".into(),
            exhaustive::KitMessageRef::Copy => "Copier".into(),
            exhaustive::KitMessageRef::Paste => "Coller".into(),
            exhaustive::KitMessageRef::SelectAll => "Tout sélectionner".into(),
            exhaustive::KitMessageRef::TextActions => "Actions sur le texte".into(),
            exhaustive::KitMessageRef::SelectionStart => "Début de la sélection".into(),
            exhaustive::KitMessageRef::SelectionEnd => "Fin de la sélection".into(),
            exhaustive::KitMessageRef::Loading => "Chargement".into(),
            exhaustive::KitMessageRef::Progress => "Progression".into(),
            exhaustive::KitMessageRef::Meter => "Mesure".into(),
            exhaustive::KitMessageRef::Steps => "Étapes".into(),
            exhaustive::KitMessageRef::StepCompleted => "Terminé".into(),
            exhaustive::KitMessageRef::StepCurrent => "Actuel".into(),
            exhaustive::KitMessageRef::StepIncomplete => "Non terminé".into(),
            exhaustive::KitMessageRef::Notifications => "Notifications".into(),
            exhaustive::KitMessageRef::Increase => "Augmenter".into(),
            exhaustive::KitMessageRef::Decrease => "Diminuer".into(),
            exhaustive::KitMessageRef::NumberField => "Champ numérique".into(),
            exhaustive::KitMessageRef::NumberRangeError => "Saisissez un nombre dans la plage et le pas autorisés.".into(),
            exhaustive::KitMessageRef::Required => "obligatoire".into(),
            exhaustive::KitMessageRef::ChooseAnOption => "Choisissez l’une de ces options.".into(),
            exhaustive::KitMessageRef::SearchRequired => "Saisissez un terme de recherche.".into(),
            exhaustive::KitMessageRef::Dismiss => "Ignorer".into(),
            exhaustive::KitMessageRef::Icon(icon) => format!("Icône {}", icon.name()),
            exhaustive::KitMessageRef::Initials(initials) => initials.clone(),
            exhaustive::KitMessageRef::EscapeKey => "Échap".into(),
            exhaustive::KitMessageRef::SpaceKey => "Espace".into(),
            exhaustive::KitMessageRef::HomeKey => "Début".into(),
            exhaustive::KitMessageRef::EndKey => "Fin".into(),
            exhaustive::KitMessageRef::PageUpKey => "Pg préc".into(),
            exhaustive::KitMessageRef::PageDownKey => "Pg suiv".into(),
            exhaustive::KitMessageRef::MenuKey => "Menu".into(),
            exhaustive::KitMessageRef::ControlKey => "Ctrl".into(),
            exhaustive::KitMessageRef::AltKey => "Alt".into(),
            exhaustive::KitMessageRef::ShiftKey => "Maj".into(),
            exhaustive::KitMessageRef::SuperKey => "Super".into(),
            exhaustive::KitMessageRef::EnterKey => "Entrée".into(),
            exhaustive::KitMessageRef::TabKey => "Tab".into(),
            exhaustive::KitMessageRef::BackspaceKey => "Retour arrière".into(),
            exhaustive::KitMessageRef::DeleteKey => "Suppr".into(),
            exhaustive::KitMessageRef::RatingOf(value, max) => format!("{value} sur {max}"),
            exhaustive::KitMessageRef::OneTimeCode => "Code à usage unique".into(),
            exhaustive::KitMessageRef::DragStarted => "Glissement commencé. Appuyez sur Tab pour aller à une cible, puis sur Entrée pour déposer, ou sur Échap pour annuler.".into(),
            exhaustive::KitMessageRef::DropComplete => "Dépôt terminé.".into(),
            exhaustive::KitMessageRef::DropCanceled => "Dépôt annulé.".into(),
            exhaustive::KitMessageRef::DropOnCollection => "Déposer sur".into(),
            exhaustive::KitMessageRef::DropOn(x) => format!("Déposer sur {x}"),
            exhaustive::KitMessageRef::InsertBefore(x) => format!("Insérer avant {x}"),
            exhaustive::KitMessageRef::InsertBetween(a, b) => format!("Insérer entre {a} et {b}"),
            exhaustive::KitMessageRef::InsertAfter(x) => format!("Insérer après {x}"),
            exhaustive::KitMessageRef::DropIndicator => "indicateur de dépôt".into(),
            exhaustive::KitMessageRef::LongPressPreview => "Appuyez longuement pour ouvrir l’aperçu".into(),
            exhaustive::KitMessageRef::DragHint => "Appuyez sur Entrée pour commencer à glisser.".into(),
            exhaustive::KitMessageRef::DragHintAlt => "Appuyez sur Alt + Entrée pour commencer à glisser.".into(),
            exhaustive::KitMessageRef::DropHint => "Appuyez sur Entrée pour déposer.".into(),
            exhaustive::KitMessageRef::DragTouchHint => "Touchez deux fois pour commencer à glisser.".into(),
            exhaustive::KitMessageRef::DragLongPress => "Appuyez longuement pour commencer à glisser.".into(),
            exhaustive::KitMessageRef::DragLongPressMany(a0) => format!("Appuyez longuement pour glisser {a0} éléments sélectionnés."),
            exhaustive::KitMessageRef::DragCancelHint => "Glissement en cours. Cliquez pour annuler.".into(),
            exhaustive::KitMessageRef::DragCancelTouchHint => "Glissement en cours. Touchez deux fois pour annuler.".into(),
            exhaustive::KitMessageRef::DropClickHint => "Cliquez pour déposer.".into(),
            exhaustive::KitMessageRef::DropTouchHint => "Touchez deux fois pour déposer.".into(),
            exhaustive::KitMessageRef::DragStartedAccessible => "Glissement commencé. Accédez à une cible, puis cliquez ou appuyez sur Entrée pour déposer.".into(),
            exhaustive::KitMessageRef::DragStartedTouch => "Glissement commencé. Accédez à une cible, puis touchez deux fois pour déposer.".into(),
            exhaustive::KitMessageRef::DraggedItems(n) => format!("{n} éléments"),
            exhaustive::KitMessageRef::DragSelectedItems(n) => format!("Glisser {n} éléments sélectionnés"),
            exhaustive::KitMessageRef::LoadingMore => "Chargement…".into(),
            exhaustive::KitMessageRef::ClearSearch => "Effacer la recherche".into(),
            exhaustive::KitMessageRef::RemoveTag => "Supprimer".into(),
            exhaustive::KitMessageRef::RemoveHint => "Appuyez sur Suppr ou Retour arrière pour supprimer.".into(),
            exhaustive::KitMessageRef::NoTags => "Aucune étiquette".into(),
            exhaustive::KitMessageRef::NoOptions => "Aucune option".into(),
            exhaustive::KitMessageRef::FillIn => "Veuillez remplir ce champ.".into(),
            exhaustive::KitMessageRef::Removed(x) => format!("{x} supprimé"),
        }
    }
}

/// A brand written with a fallback: primary buttons are taller, every
/// other look is the kit's, including variants the kit adds later.
struct Tall;

impl Recipe<looks::Button> for Tall {
    fn look(&self, options: &ButtonOptions, look: Look) -> Look {
        let look = Recipe::<looks::Button>::look(&Kit, options, look);
        match options.variant {
            ButtonVariant::Primary => look.h(px(77.0)),
            _ => look,
        }
    }
}

/// The same brand written exhaustively: a variant the kit adds later is a
/// compile error here, so a complete design system can't miss one.
struct TallExhaustive;

impl Recipe<looks::Button> for TallExhaustive {
    fn look(&self, options: &ButtonOptions, look: Look) -> Look {
        let look = Recipe::<looks::Button>::look(&Kit, options, look);
        match options.variant.as_exhaustive() {
            exhaustive::ButtonVariantRef::Primary => look.h(px(77.0)),
            exhaustive::ButtonVariantRef::Secondary
            | exhaustive::ButtonVariantRef::Ghost
            | exhaustive::ButtonVariantRef::Danger
            | exhaustive::ButtonVariantRef::Warning
            | exhaustive::ButtonVariantRef::Success
            | exhaustive::ButtonVariantRef::Info
            | exhaustive::ButtonVariantRef::Link
            | exhaustive::ButtonVariantRef::Text => look,
        }
    }
}

/// A branded subtree beside a plain one: the recipe and the strings apply
/// only under the scope that provides them.
#[view]
fn branded_beside_plain(cx: &mut Ui, recipe: impl Recipe<looks::Button>) {
    let open = cx.input(true);
    column()
        .child(env::refine(env::Looks::<looks::Button>::KEY, recipe, move |_| {
            env::refine(env::Messages::<KitMessage>::KEY, French, move |_| column().child(Button::new(Text::untranslated("Save")).id(Ids::Branded).primary()).child(AlertDialog::new(open).title(Text::untranslated("Supprimer ?"))))
        }))
        .child(Button::new(Text::untranslated("Save")).id(Ids::Plain).primary())
}

#[test]
fn a_subtree_overrides_button_and_strings() {
    for recipe in [0, 1] {
        env::set(env::ReducedMotion, true);
        let app = Harness::rx(600.0, 400.0, move |cx| if recipe == 0 { branded_beside_plain(cx, Tall) } else { branded_beside_plain(cx, TallExhaustive) });
        assert_eq!(app.bounds(Ids::Branded).height, 77.0, "the provided recipe styles the subtree");
        assert_ne!(app.bounds(Ids::Plain).height, 77.0, "and nothing outside it");
        assert!(app.exists("Valider") && app.exists("Annuler"), "the dialog under the French strings speaks French");
        assert!(!app.exists("OK"));
        assert!(app.exists(Role::Button.named(KitMessage::Ok)), "and is still found by its message, in any language");
    }
}

#[test]
fn outside_a_provided_scope_the_kit_speaks_english() {
    env::set(env::ReducedMotion, true);
    let app = Harness::rx(600.0, 400.0, |cx| { let open = cx.input(true); AlertDialog::new(open).title(Text::untranslated("Delete?")).into() });
    assert!(app.exists("OK") && app.exists("Cancel"));
}

#[test]
fn the_identity_locale_shows_keys_scripts_decode() {
    env::set(env::ReducedMotion, true);
    env::set(env::Locale, Locale::Identity);
    let _ = craft_ui::debug::take_warnings();
    let app = Harness::rx(600.0, 400.0, |cx| { let open = cx.input(true); AlertDialog::new(open).title(KitMessage::Pagination).into() });
    assert!(app.exists("⟦KitMessage::Ok⟧"), "a message shows its key");
    let tree = app.semantics::<KitMessage>();
    let decoded: Vec<KitMessage> = tree.walk().filter_map(|node| node.label.message().cloned()).collect();
    assert!(decoded.contains(&KitMessage::Ok) && decoded.contains(&KitMessage::Cancel), "{decoded:?}");
    assert_eq!(strings::identity_key("⟦KitMessage::Page(3)⟧").and_then(KitMessage::decode), Some(KitMessage::Page(3)));
    // A key may hold others, in its arguments; two side by side are no key.
    use craft_ui::rx::components::{ColorNameMessage, color_name};
    let name = color_name(craft_ui::style::rgb(0xff0000));
    let key = strings::identity_key(&name).and_then(ColorNameMessage::decode);
    assert_eq!(key, Some(ColorNameMessage::Name(String::new(), "⟦ColorNameMessage::Vibrant⟧".into(), "⟦ColorNameMessage::Red⟧".into())), "{name}");
    assert_eq!(strings::identity_key("⟦KitMessage::Ok⟧ ⟦KitMessage::Cancel⟧"), None);
    env::set(env::Locale, Locale::Translated);
}

#[test]
fn a_tool_locale_warns() {
    env::set(env::Locale, Locale::Pseudo);
    assert!(craft_ui::debug::take_warnings().iter().any(|warning| warning.contains("Pseudo")));
    env::set(env::Locale, Locale::Translated);
}

#[test]
fn the_pseudo_locale_is_accented_and_longer() {
    let english = KitMessage::NoMatches.english();
    let pseudo = strings::pseudo(&english);
    assert!(pseudo.starts_with('[') && pseudo.ends_with(']'));
    assert!(pseudo.chars().count() as f32 >= english.chars().count() as f32 * 1.4, "{pseudo}");
    assert!(pseudo.contains('ô'), "{pseudo}");
    env::set(env::Locale, Locale::Pseudo);
    assert_eq!(strings::text(&KitMessage::NoMatches), pseudo);
    env::set(env::Locale, Locale::Translated);
}

/// A feature's messages.
#[messages]
pub enum IssueMsg {
    #[text("New issue")] NewIssue,
    #[text("{0} issues")] Count(usize),
    #[text("{0} has {1}")] Assigned(String, usize),
    #[text("{0}")] Close(KitMessage),
}

craft_ui::message_root! {
    /// The app's root.
    pub enum AppMessage { Kit(KitMessage), Issues(IssueMsg) }
}

#[test]
fn keys_are_stable_and_round_trip() {
    let samples = [IssueMsg::NewIssue, IssueMsg::Count(3), IssueMsg::Assigned("Ana \"A\", B".into(), 2), IssueMsg::Close(KitMessage::Page(4))];
    for message in samples {
        let key = message.encode();
        assert_eq!(IssueMsg::decode(&key), Some(message.clone()), "{key}");
        assert_eq!(AppMessage::decode(&key), Some(AppMessage::Issues(message)), "the root tries each child");
    }
    assert_eq!(IssueMsg::Count(3).encode(), "IssueMsg::Count(3)");
    assert_eq!(IssueMsg::Assigned("Ana".into(), 2).english(), "Ana has 2");
    assert_eq!(KitMessage::Icon(craft_ui::components::IconName::ChevronDown).english(), "Chevron down");
    assert_eq!(AppMessage::decode("KitMessage::Close"), Some(AppMessage::Kit(KitMessage::Close)));
    assert_eq!(IssueMsg::decode("IssueMsg::Count(x)"), None, "a malformed argument");
    assert_eq!(IssueMsg::decode("Other::NewIssue"), None, "another namespace");
}

#[derive(Clone, Default)]
struct Settings {
    agreed: bool,
}

/// One checkbox, bound three ways: to a cell it writes, to a model's
/// field, and controlled (the owner decides, here refusing).
#[test]
fn one_component_with_a_cell_a_field_and_controlled() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Shown { Value }
    impl Names<kind::Id> for Shown {}
    // A cell: the checkbox writes it.
    let mut app = Harness::rx(300.0, 100.0, |cx| {
        let agreed = cx.input(false);
        column().child(Checkbox::new(agreed).id(Ids::Agree).label(Text::untranslated("Agree"))).child(text(move |cx| Text::data(format!("{}", cx[agreed]))).id(Shown::Value)).into()
    });
    app.click(Ids::Agree);
    assert_eq!(app.text(Shown::Value), "true");
    drop(app);

    // A struct's field, through a derived cell's setter.
    let mut app = Harness::rx(300.0, 100.0, |cx| {
        let settings = cx.input(Settings::default());
        column()
            .child(Checkbox::new(Binding::split(move |cx| cx[settings].agreed, move |cx, v| cx[settings].agreed = v)).id(Ids::Agree).label(Text::untranslated("Agree")))
            .child(text(move |cx| Text::data(format!("{}", cx[settings].agreed))).id(Shown::Value))
            .into()
    });
    app.click(Ids::Agree);
    assert_eq!(app.text(Shown::Value), "true");
    drop(app);

    // Controlled: the owner decides; refusing leaves it unchecked.
    let mut app = Harness::rx(300.0, 100.0, |cx| {
        let asked = cx.input(None::<bool>);
        column()
            .child(Checkbox::new(Binding::split(|_| false, move |cx, v| cx[asked] = Some(v))).id(Ids::Agree).label(Text::untranslated("Agree")))
            .child(text(move |cx| Text::data(format!("{:?}", cx[asked]))).id(Shown::Value))
            .into()
    });
    app.click(Ids::Agree);
    assert_eq!(app.text(Shown::Value), "Some(true)", "asked to check it");
    let checked = app.semantics::<KitMessage>().find(|node| node.role == Role::Checkbox).and_then(|node| node.states.checked);
    assert_eq!(checked, Some(false), "and shows the owner's value");
    drop(app);

    // Read-only and disabled still compose.
    let app = Harness::rx(300.0, 100.0, |_| Checkbox::new(Binding::split(|_| true, |_, _| {})).id(Ids::Agree).disabled(|_| true).into());
    assert!(app.exists(Ids::Agree));
}

/// The app's icon names.
#[messages]
pub enum AppIconMsg {
    #[text("Acme logo")] Logo,
}

/// An app's own icon: its path and its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum AppIcon {
    Logo,
}

impl craft_ui::components::IconKey for AppIcon {
    fn path(&self) -> &'static str {
        "M3 3h18v18H3z"
    }

    fn label(&self) -> Text {
        AppIconMsg::Logo.into()
    }
}

/// A house drawn differently: the rest of the kit's icons stay Lucide's.
struct Squares;

impl craft_ui::components::IconSet for Squares {
    fn path(&self, icon: craft_ui::components::IconName) -> Option<&'static str> {
        (icon == craft_ui::components::IconName::House).then_some("M4 4h16v16H4z")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum IconIds {
    Logo,
    Home,
    Plain,
}
impl Names<kind::Id> for IconIds {}

#[test]
fn icons_are_the_apps_or_a_set_and_always_named() {
    use craft_ui::components::IconName;
    let app = Harness::rx(400.0, 200.0, |_| {
        column()
            .child(Button::new(Text::untranslated("")).id(IconIds::Logo).icon(AppIcon::Logo))
            .child(env::refine(env::Icons, Squares, |_| Button::new(Text::untranslated("")).id(IconIds::Home).icon(IconName::House)))
            .child(Button::new(Text::untranslated("")).id(IconIds::Plain).icon(IconName::House))
            .into()
    });
    assert!(app.exists(Role::Button.named(AppIconMsg::Logo)), "an icon-only button is named by its icon's message");
    assert!(app.exists(Role::Button.named(KitMessage::Icon(IconName::House))), "the kit's icons by `KitMessage::Icon`");
    let svg = app.svg();
    assert!(svg.contains("M3 3h18v18H3z"), "the app's path is drawn");
    assert_eq!(svg.matches("M4 4h16v16H4z").count(), 1, "the set draws the house under it only");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum TokenIds {
    Roomy,
    Plain,
}
impl Names<kind::Id> for TokenIds {}

/// A recipe in tokens: its padding is the theme's `SpaceToken::Xl`.
struct Spaced;

impl Recipe<looks::Button> for Spaced {
    fn look(&self, options: &ButtonOptions, look: Look) -> Look {
        Recipe::<looks::Button>::look(&Kit, options, look).h(craft_ui::theme::space(craft_ui::theme::SpaceToken::Xl))
    }
}

#[test]
fn token_families_come_from_the_theme() {
    use craft_ui::theme::{RadiusToken, SpaceToken, TextToken};
    let theme = Theme::light();
    assert_eq!((theme.space(SpaceToken::Md), theme.radius_of(RadiusToken::Md), theme.text_step(TextToken::Sm).size), (12.0, 6.0, 14.0));
    let app = Harness::rx(400.0, 200.0, |_| {
        env::refine(env::Looks::<looks::Button>::KEY, Spaced, |_| {
            column()
                .child(env::provide(env::Theme, Theme::light().with_space(SpaceToken::Xl, 40.0).into(), |_| Button::new(Text::untranslated("Roomy")).id(TokenIds::Roomy)))
                .child(Button::new(Text::untranslated("Plain")).id(TokenIds::Plain))
                
        })
    });
    assert_eq!(app.bounds(TokenIds::Roomy).height, 40.0, "a theme scope's spacing reaches a recipe written in tokens");
    assert_eq!(app.bounds(TokenIds::Plain).height, 24.0, "the default scale elsewhere");
}

/// A script input naming an element that is not there is an error for the
/// script, not a stop for the program.
#[test]
fn a_script_input_on_a_missing_target_is_an_error() {
    let mut app = Harness::rx(200.0, 100.0, |_| column().child(Text::untranslated("Here")).into());
    let input = |app: &mut Harness, form: &str| craft_ui::remote::respond(app, &format!(r#"{{"jsonrpc":"2.0","id":1,"method":"input","params":{{"input":"{form}"}}}}"#));
    let reply = input(&mut app, "scroll:#Nothing::There:24");
    assert!(reply.contains(r#""error":{"code":-32000"#), "{reply}");
    assert!(input(&mut app, "click:Not here").contains(r#""code":-32000"#));
    assert_eq!(input(&mut app, "click:Here"), r#"{"jsonrpc":"2.0","id":1,"result":null}"#);
    assert_eq!(input(&mut app, "click:5,5"), r#"{"jsonrpc":"2.0","id":1,"result":null}"#);
}

/// Words say where they came from: the harness reports English written in
/// place (`Text::untranslated`), not messages or the user's words, which is what
/// an app's identity check asserts is empty.
#[test]
fn fixed_text_is_reported_by_its_type() {
    #[messages] enum Shown { #[text("Save")] Save }
    let app = Harness::rx(400.0, 200.0, |_| column()
        .child(label(Shown::Save))
        .child(label(Text::data("Ada Lovelace")))
        .child(label(Text::untranslated("Draft")))
        .child(Button::new(Text::untranslated("Send")))
        .into());
    assert_eq!(app.untranslated_texts(), ["Draft", "Send"]);
}

#[test]
fn messages_and_message_roots_are_children_with_stable_identity() {
    env::set(env::Locale, Locale::Identity);
    let app = Harness::rx(500.0, 200.0, |_| column()
        .child(IssueMsg::Count(3))
        .child(AppMessage::Kit(KitMessage::Close))
        .child(Text::data("report.txt"))
        .child(Text::untranslated("Work in progress"))
        .into());
    assert_eq!(app.texts(), ["⟦IssueMsg::Count(3)⟧", "⟦KitMessage::Close⟧", "report.txt", "Work in progress"]);
    assert_eq!(app.untranslated_texts(), ["Work in progress"]);
    env::set(env::Locale, Locale::Translated);
}

#[test]
fn markdown_alert_titles_are_localized_but_the_body_is_verbatim() {
    use craft_ui::rx::components::Markdown;
    let app = Harness::rx(600.0, 800.0, |_| {
        env::refine(env::Messages::<KitMessage>::KEY, French, |cx| {
            Markdown::new(cx.input(String::from("> [!WARNING]\n> Warning from Ada.")))
        })
    });
    assert!(app.exists("Avertissement"));
    assert!(app.exists(Role::Group.named(KitMessage::MarkdownWarning)));
    assert!(app.exists("Warning from Ada."));
    assert!(app.untranslated_texts().is_empty());
}

#[test]
fn a_temporary_tag_description_stays_auditable_with_the_kit_remove_hint() {
    use craft_ui::rx::components::TagGroup;
    let app = Harness::rx(400.0, 200.0, |_| {
        TagGroup::new(|_| vec!["report.txt"])
            .descriptions(|_| Some(Text::untranslated("Draft")))
            .tooltips(|_| Some(KitMessage::Close.into()))
            .on_remove(|_, _| {})
            .into()
    });
    assert_eq!(app.untranslated_texts(), [format!("Draft {}", KitMessage::RemoveHint.english())]);
}
