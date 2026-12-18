//! Keep the call and ownership model of a plain Rust function. Only the
//! signature's scope and the values leaving the function change.
use proc_macro2::TokenStream;
use quote::quote;
use syn::visit_mut::{self, VisitMut};
use syn::{Block, Error, Expr, FnArg, GenericArgument, ItemFn, Lifetime, PathArguments, ReturnType, Signature, Stmt, Type, parse_quote};

pub(super) fn expand(mut f: ItemFn, requested: Option<Lifetime>) -> syn::Result<TokenStream> {
    let sig = &mut f.sig;
    if let Some(keyword) = sig.asyncness {
        return Err(Error::new_spanned(keyword, "a component builds its view synchronously; start asynchronous work with cx.task"));
    }
    let elided = sig.generics.lifetimes().count() == 0;
    let scope = scope(sig, requested)?;
    let implicit = matches!(sig.output, ReturnType::Default);
    let mut types = ScopeTypes::new(&scope);
    types.visit_signature_mut(sig);
    if elided {
        BodyScopes(&scope).visit_block_mut(&mut f.block);
    }
    if implicit {
        sig.output = parse_quote!(-> ::craft_ui::rx::View<#scope>);
        Returns.visit_block_mut(&mut f.block);
        convert_tail(&mut f.block);
    }
    Ok(quote!(#f))
}

// The lifetime inside Ui is the scope. The temporary &mut borrow can be
// much shorter, so Rust's ordinary output lifetime elision won't do here.
fn scope(sig: &mut Signature, requested: Option<Lifetime>) -> syn::Result<Lifetime> {
    let method = sig.receiver().is_some();
    let mut context = None;
    for arg in &mut sig.inputs {
        let FnArg::Typed(arg) = arg else { continue };
        let Type::Reference(reference) = &mut *arg.ty else { continue };
        let Type::Path(path) = &mut *reference.elem else { continue };
        let Some(last) = path.path.segments.last_mut() else { continue };
        if last.ident != "Ui" && last.ident != "Sub" { continue; }
        if context.is_some() {
            return Err(Error::new_spanned(last, "a component takes at most one UI context"));
        }
        context = Some(last);
    }

    if let Some(segment) = &context {
        if let PathArguments::AngleBracketed(args) = &segment.arguments {
            if let Some(GenericArgument::Lifetime(lt)) = args.args.first() {
                if lt.ident != "_" {
                    if requested.as_ref().is_some_and(|r| r != lt) {
                        return Err(Error::new_spanned(lt, "the component scope must match the UI context"));
                    }
                    return Ok(lt.clone());
                }
            }
        }
    }
    let scope = if let Some(lt) = requested {
        lt
    } else if context.is_none() && sig.generics.lifetimes().count() == 1 {
        sig.generics.lifetimes().next().unwrap().lifetime.clone()
    } else if method
        || (context.is_none() && sig.generics.lifetimes().count() > 1) {
        return Err(Error::new_spanned(&sig.ident, "name the view scope with #[view('b)] or a parameter of type &mut Ui<'b>"));
    } else {
        let mut name = String::from("'__craft_ui");
        while sig.generics.lifetimes().any(|p| p.lifetime.ident == &name[1..]) { name.push('_'); }
        let lt = Lifetime::new(&name, sig.ident.span());
        sig.generics.params.insert(0, parse_quote!(#lt));
        lt
    };
    if let Some(segment) = context {
        match &mut segment.arguments {
            PathArguments::None if segment.ident == "Ui" => segment.arguments = PathArguments::AngleBracketed(parse_quote!(<#scope>)),
            PathArguments::AngleBracketed(args) => {
                let Some(GenericArgument::Lifetime(first)) = args.args.first_mut() else {
                    return Err(Error::new_spanned(args, "expected a scope lifetime"));
                };
                *first = scope.clone();
            }
            _ => return Err(Error::new_spanned(segment, "use &mut Ui or &mut Sub<'child, 'parent>")),
        }
    }
    Ok(scope)
}

fn convert_tail(block: &mut Block) {
    if let Some(Stmt::Expr(expr, None)) = block.stmts.last_mut() { convert(expr); }
}

// Convert each arm separately so that the two sides can be different
// builders. Never walk through a callback's own return boundary.
fn convert(expr: &mut Expr) {
    match expr {
        Expr::If(branch) => {
            convert_tail(&mut branch.then_branch);
            if let Some((_, other)) = &mut branch.else_branch { convert(other); }
        }
        Expr::Match(branch) => {
            for arm in &mut branch.arms { convert(&mut arm.body); }
        }
        Expr::Block(b) if b.label.is_none() => convert_tail(&mut b.block),
        Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) => {}
        _ => *expr = parse_quote!(::craft_ui::rx::IntoView::into_view(#expr)),
    }
}

struct Returns;
impl VisitMut for Returns {
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        match expr {
            Expr::Closure(_) | Expr::Async(_) | Expr::Const(_) => {}
            Expr::Return(ret) => if let Some(value) = &mut ret.expr {
                self.visit_expr_mut(value);
                convert(value);
            },
            _ => visit_mut::visit_expr_mut(self, expr),
        }
    }
}


// These are the framework's single-scope types. Other paths remain normal
// Rust types. A custom scoped type can write Foo<'_> to select this scope.
// In particular, we never guess the lifetime of an arbitrary type alias.
fn scoped_type(name: &str) -> bool {
    matches!(name,
        "Ui" | "Ctx" | "Brand" | "Input" | "Derived" | "Writable" |
        "Keyed" | "Projection" | "Family" | "Which" | "Optimistic" |
        "Entry" | "Chain" | "Scope" | "Child" | "Selection" | "Resource" |
        "View" | "IntoView" | "Component" | "Element" | "TextFn" |
        "Button" | "ButtonGroup" | "TextInput" | "Toasts" | "Prop" |
        "Checkbox" | "Switch" | "RadioGroup" | "Slider" | "Dialog" |
        "Popover" | "Card" | "Table" | "List" | "TagGroup" | "Select" |
        "StatusBar" | "Toolbar" | "Sidebar" | "TabBar" | "Form" |
        "Collapsible" | "Alert" | "Badge" | "MenuBar" | "DropdownMenu" |
        "NumberInput" | "CodeEditor" | "ScrollArea" | "KeyedVirtualList" |
        "Toggle" | "Accordion" | "AlertDialog" | "AspectRatio" | "Breadcrumb" |
        "Calendar" | "Carousel" | "Chart" | "ColorPicker" | "Combobox" |
        "Command" | "CommandPalette" | "ContextMenu" | "DatePicker" |
        "DescriptionList" | "DiffView" | "DragAndDrop" | "Field" | "Fieldset" |
        "GridList" | "GroupBox" | "HoverCard" | "Label" | "Link" | "Listbox" |
        "Markdown" | "MenuItem" | "OtpInput" | "Pagination" | "PopupMenu" |
        "Progress" | "Radio" | "Rating" | "Resizable" | "ResizablePanel" |
        "Sankey" | "Sheet" | "SidebarGroup" | "SidebarItem" | "SidebarTrigger" |
        "Spinner" | "Stepper" | "TimeField" | "TitleBar" | "TokenField" |
        "ToolbarGroup" | "Tree" | "ListHandle" | "SettingsGroup" |
        "SettingsItem" | "SettingsPage")
}

struct ScopeTypes<'a> {
    scope: &'a Lifetime,
    // References in a state declaration belong to its scope. Function
    // references use the ordinary Rust rules unless explicitly marked '_.
    state: bool,
    changed: bool,
}
impl<'a> ScopeTypes<'a> {
    fn new(scope: &'a Lifetime) -> Self {
        Self { scope, state: false, changed: false }
    }
    fn path(&mut self, path: &mut syn::Path) {
        if path.segments.iter().any(|s| s.ident == "looks") { return; }
        let path_qualified = path.segments.len() > 1;
        let Some(segment) = path.segments.last_mut() else { return };
        let scope = self.scope;
        let known = scoped_type(&segment.ident.to_string());
        match &mut segment.arguments {
            PathArguments::None if known && (path_qualified || !matches!(segment.ident.to_string().as_str(), "Scope" | "Child" | "Selection" | "Brand" | "Label" | "Link" | "Field" | "Card" | "Table" | "List" | "Radio")) => {
                segment.arguments = PathArguments::AngleBracketed(parse_quote!(<#scope>));
                self.changed = true;
            }
            PathArguments::AngleBracketed(args) => {
                if known && !matches!(args.args.first(), Some(GenericArgument::Lifetime(_))) {
                    args.args.insert(0, parse_quote!(#scope));
                    self.changed = true;
                }
                for arg in &mut args.args {
                    if let GenericArgument::Lifetime(lt) = arg {
                        if lt.ident == "_" {
                            *lt = scope.clone();
                            self.changed = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
impl VisitMut for ScopeTypes<'_> {
    fn visit_lifetime_mut(&mut self, lt: &mut Lifetime) {
        if lt.ident == "_" {
            *lt = self.scope.clone();
            self.changed = true;
        }
    }
    fn visit_type_path_mut(&mut self, path: &mut syn::TypePath) {
        self.path(&mut path.path);
        visit_mut::visit_type_path_mut(self, path);
    }
    fn visit_trait_bound_mut(&mut self, bound: &mut syn::TraitBound) {
        self.path(&mut bound.path);
        visit_mut::visit_trait_bound_mut(self, bound);
    }
    fn visit_type_reference_mut(&mut self, reference: &mut syn::TypeReference) {
        if reference.lifetime.as_ref().is_some_and(|lt| lt.ident == "_")
            || (self.state && reference.lifetime.is_none())
        {
            reference.lifetime = Some(self.scope.clone());
            self.changed = true;
        }
        visit_mut::visit_type_reference_mut(self, reference);
    }
    // Nested items have their own signature and do not capture the outer
    // scope. They can use #[view] independently.
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
}

// Only closure signatures need the ambient scope in a body. Other local
// annotations keep native Rust inference (including child View<'_> values).
struct BodyScopes<'a>(&'a Lifetime);
impl VisitMut for BodyScopes<'_> {
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
    fn visit_expr_closure_mut(&mut self, closure: &mut syn::ExprClosure) {
        let mut types = ScopeTypes::new(self.0);
        for input in &mut closure.inputs { types.visit_pat_mut(input); }
        types.visit_return_type_mut(&mut closure.output);
        self.visit_expr_mut(&mut closure.body);
    }
}

fn fresh_scope(generics: &syn::Generics) -> Lifetime {
    let mut name = String::from("'__craft_scope");
    while generics.lifetimes().any(|p| p.lifetime.ident == &name[1..]) { name.push('_'); }
    Lifetime::new(&name, proc_macro2::Span::call_site())
}

// A proc macro can't query rustc's trait solver. Infer only capabilities
// that follow from the syntax of known handles, shared references and
// ordinary built-in values. Unknown types can use Rust's usual derives.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Capability { Unknown, Clone, Copy }

fn capability(ty: &Type) -> Capability {
    use Capability::*;
    match ty {
        Type::Reference(r) if r.mutability.is_none() => Copy,
        Type::Ptr(_) | Type::BareFn(_) => Copy,
        Type::Array(a) => capability(&a.elem),
        Type::Tuple(t) => t.elems.iter().map(capability).min_by(|a, b| a.partial_cmp(b).unwrap()).unwrap_or(Copy),
        Type::Paren(p) => capability(&p.elem),
        Type::Path(p) if p.qself.is_none() => {
            let s = p.path.segments.last().unwrap();
            match s.ident.to_string().as_str() {
                "Input" | "Derived" | "Writable" | "Keyed" | "Projection" |
                "Family" | "Which" | "Optimistic" | "Scope" | "Child" |
                "bool" | "char" | "usize" | "isize" | "u8" | "u16" | "u32" |
                "u64" | "u128" | "i8" | "i16" | "i32" | "i64" | "i128" |
                "f32" | "f64" => Copy,
                "String" | "Rc" | "Arc" => Clone,
                "Option" | "Result" | "Vec" | "Box" => {
                    let PathArguments::AngleBracketed(args) = &s.arguments else { return Unknown };
                    let value = args.args.iter().filter_map(|a| match a {
                        GenericArgument::Type(t) => Some(capability(t)), _ => None,
                    }).min_by(|a, b| a.partial_cmp(b).unwrap()).unwrap_or(Unknown);
                    if matches!(s.ident.to_string().as_str(), "Vec" | "Box") && value == Copy { Clone } else { value }
                }
                _ => Unknown,
            }
        }
        _ => Unknown,
    }
}

// A bound that mentions a type or lifetime parameter can be conditional.
// Unlike a bound on a concrete owned type, rustc permits the implementation
// even when some (or all) instantiations do not satisfy it.
fn depends_on_parameter(ty: &Type, generics: &syn::Generics) -> bool {
    use syn::visit::{self, Visit};
    struct Depends<'a> { params: &'a syn::Generics, found: bool }
    impl<'ast> Visit<'ast> for Depends<'_> {
        fn visit_lifetime(&mut self, lt: &'ast Lifetime) {
            self.found |= self.params.lifetimes().any(|p| p.lifetime.ident == lt.ident);
        }
        fn visit_path(&mut self, path: &'ast syn::Path) {
            if let Some(first) = path.segments.first() {
                self.found |= self.params.type_params().any(|p| p.ident == first.ident)
                    || self.params.const_params().any(|p| p.ident == first.ident);
            }
            visit::visit_path(self, path);
        }
    }
    let mut depends = Depends { params: generics, found: false };
    depends.visit_type(ty);
    depends.found
}

fn cannot_copy(ty: &Type) -> bool {
    match ty {
        Type::Reference(r) => r.mutability.is_some(),
        Type::Path(p) => matches!(p.path.segments.last().unwrap().ident.to_string().as_str(),
            "String" | "Vec" | "Box" | "Rc" | "Arc" | "View" | "Element" | "Button"),
        Type::Array(a) => cannot_copy(&a.elem),
        Type::Tuple(t) => t.elems.iter().any(cannot_copy),
        _ => false,
    }
}
fn cannot_clone(ty: &Type) -> bool {
    match ty {
        Type::Reference(r) => r.mutability.is_some(),
        Type::Path(p) => matches!(p.path.segments.last().unwrap().ident.to_string().as_str(),
            "View" | "Element" | "Button"),
        Type::Array(a) => cannot_clone(&a.elem),
        Type::Tuple(t) => t.elems.iter().any(cannot_clone),
        _ => false,
    }
}

pub(super) fn expand_state(mut item: syn::ItemStruct, no_derive: bool) -> syn::Result<TokenStream> {
    let lt = fresh_scope(&item.generics);
    let mut types = ScopeTypes::new(&lt);
    types.state = true;
    for field in &mut item.fields {
        types.visit_type_mut(&mut field.ty);
    }
    if types.changed {
        item.generics.params.insert(0, parse_quote!(#lt));
    }

    // Honor explicit derives, or allow a custom implementation.
    let mut explicit = no_derive;
    for attr in &item.attrs {
        if attr.path().is_ident("derive") {
            let derives = attr.parse_args_with(syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated)?;
            explicit |= derives.iter().any(|d| d.segments.last().is_some_and(|s| s.ident == "Clone" || s.ident == "Copy"));
        }
    }
    if explicit { return Ok(quote!(#item)); }

    let mut clone_generics = item.generics.clone();
    let mut copy_generics = item.generics.clone();
    let mut clonable = true;
    let mut copyable = true;
    for field in &item.fields {
        let ty = &field.ty;
        let cap = capability(ty);
        let dependent = depends_on_parameter(ty, &item.generics);
        if cannot_clone(ty) { clonable = false; }
        else if cap < Capability::Clone {
            if dependent {
                clone_generics.make_where_clause().predicates.push(parse_quote!(#ty: ::core::clone::Clone));
            } else { clonable = false; }
        }
        if cannot_copy(ty) || cap == Capability::Clone { copyable = false; }
        else if cap < Capability::Copy {
            if dependent {
                copy_generics.make_where_clause().predicates.push(parse_quote!(#ty: ::core::marker::Copy));
            } else { copyable = false; }
        }
    }
    let name = &item.ident;
    let (_, args, _) = item.generics.split_for_impl();
    let mut result = quote!(#item);
    if clonable {
        let (imp, _, clause) = clone_generics.split_for_impl();
        let members: Vec<_> = item.fields.iter().enumerate().map(|(i, f)| {
            f.ident.clone().map(syn::Member::Named).unwrap_or_else(|| syn::Member::Unnamed(syn::Index::from(i)))
        }).collect();
        let construct = match &item.fields {
            syn::Fields::Named(_) => quote!(Self { #(#members: ::core::clone::Clone::clone(&self.#members)),* }),
            syn::Fields::Unnamed(_) => quote!(Self(#(::core::clone::Clone::clone(&self.#members)),*)),
            syn::Fields::Unit => quote!(Self),
        };
        result.extend(quote! {
            impl #imp ::core::clone::Clone for #name #args #clause {
                fn clone(&self) -> Self { #construct }
            }
        });
    }
    if clonable && copyable {
        let (imp, _, clause) = copy_generics.split_for_impl();
        result.extend(quote!(impl #imp ::core::marker::Copy for #name #args #clause {}));
    }
    Ok(result)
}

pub(super) fn expand_impl(mut item: syn::ItemImpl) -> syn::Result<TokenStream> {
    let Type::Path(path) = &mut *item.self_ty else {
        return Err(Error::new_spanned(&item.self_ty, "expected a named scoped type"));
    };
    let target = path.path.segments.last_mut().unwrap();
    let explicit = match &target.arguments {
        PathArguments::AngleBracketed(args) => match args.args.first() {
            Some(GenericArgument::Lifetime(lt)) if lt.ident != "_" => Some(lt.clone()),
            _ => None,
        },
        _ => None,
    };
    let lt = explicit.clone().unwrap_or_else(|| fresh_scope(&item.generics));
    if explicit.is_none() {
        match &mut target.arguments {
            PathArguments::None => target.arguments = PathArguments::AngleBracketed(parse_quote!(<#lt>)),
            PathArguments::AngleBracketed(args) => {
                if matches!(args.args.first(), Some(GenericArgument::Lifetime(_))) {
                    args.args[0] = parse_quote!(#lt);
                } else {
                    args.args.insert(0, parse_quote!(#lt));
                }
            }
            _ => return Err(Error::new_spanned(target, "expected a scoped type")),
        }
        item.generics.params.insert(0, parse_quote!(#lt));
    }
    let mut types = ScopeTypes::new(&lt);
    types.visit_generics_mut(&mut item.generics);
    if let Some((_, path, _)) = &mut item.trait_ {
        types.path(path);
        types.visit_path_mut(path);
    }
    for member in &mut item.items {
        let syn::ImplItem::Fn(method) = member else {
            types.visit_impl_item_mut(member);
            continue;
        };
        // A method can request the common View return type with the same
        // #[view] syntax as a free function. Typed methods stay typed.
        let implicit = method.attrs.iter().any(|a| a.path().is_ident("view"));
        method.attrs.retain(|a| !a.path().is_ident("view"));
        types.visit_signature_mut(&mut method.sig);
        BodyScopes(&lt).visit_block_mut(&mut method.block);
        if implicit && matches!(method.sig.output, ReturnType::Default) {
            let has_context = method.sig.inputs.iter().any(|arg| {
                let FnArg::Typed(arg) = arg else { return false };
                let Type::Reference(reference) = &*arg.ty else { return false };
                let Type::Path(path) = &*reference.elem else { return false };
                path.path.segments.last().is_some_and(|s| s.ident == "Ui" || s.ident == "Sub")
            });
            let output_scope = if has_context { scope(&mut method.sig, None)? } else { lt.clone() };
            method.sig.output = parse_quote!(-> ::craft_ui::rx::View<#output_scope>);
            Returns.visit_block_mut(&mut method.block);
            convert_tail(&mut method.block);
        }
    }
    Ok(quote!(#item))
}
