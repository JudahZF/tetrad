//! Reads the serde types of Rust source files into a small wire model. The serde attributes
//! are the source of truth: an attribute or shape that this model does not know is a panic,
//! so the generated files never drift silently from what serde does.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use proc_macro2::{Delimiter, Group, Ident, Literal, TokenStream, TokenTree};
use quote::ToTokens;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Expr, Fields, GenericArgument, Item, ItemEnum, ItemStruct, Lit, Meta, PathArguments,
    Token, Type,
};

/// A JSON shape on the wire.
#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Bool,
    String,
    /// An integer and the bounds of its Rust type. `usize` is 32-bit on the device.
    Int {
        min: Option<i64>,
        max: Option<u64>,
    },
    Float,
    /// `serde_json::Value`: any JSON.
    Json,
    /// `semver::Version`: a version string.
    Semver,
    /// `Option<T>`: `null` or `T`; serde also takes a missing field as `None`.
    Option(Box<Ty>),
    List(Box<Ty>),
    /// A JSON object. Integer keys are written as decimal strings.
    Map {
        int_keys: bool,
        value: Box<Ty>,
    },
    Named(String),
}

#[derive(Debug)]
pub struct Field {
    pub wire: String,
    pub docs: Option<String>,
    pub ty: Ty,
    /// `#[serde(default)]`, or an `Option`: the field may be missing in input.
    pub may_be_missing: bool,
    /// `skip_serializing_if`: serde may leave the field out of output.
    pub may_be_skipped: bool,
}

impl Field {
    /// Missing in some direction: input (`default`, `Option`) or output (`skip_serializing_if`).
    pub fn optional(&self) -> bool {
        self.may_be_missing || self.may_be_skipped
    }
}

#[derive(Debug)]
pub enum Data {
    Unit,
    Newtype(Ty),
    Struct(Vec<Field>),
}

#[derive(Debug)]
pub struct Variant {
    pub wire: String,
    pub docs: Option<String>,
    pub data: Data,
}

#[derive(Debug)]
pub enum Shape {
    /// `#[serde(into = "String")]`: written as a string.
    String,
    Struct {
        fields: Vec<Field>,
        /// `#[serde(flatten)]` fields, by type name.
        flatten: Vec<String>,
        deny_unknown: bool,
    },
    Enum {
        /// `#[serde(tag = "...")]`; `None` is serde's external tagging.
        tag: Option<String>,
        variants: Vec<Variant>,
        deny_unknown: bool,
    },
}

#[derive(Debug)]
pub struct Def {
    pub name: String,
    pub docs: Option<String>,
    pub shape: Shape,
}

/// The serde types of some source files, by Rust name. A type is read into a [`Def`] only
/// when it is asked for, so types outside a contract may use any serde attribute.
pub struct Model {
    items: BTreeMap<String, Item>,
    /// Type names of each file in declaration order.
    pub order: BTreeMap<String, Vec<String>>,
}

impl Model {
    /// `sources` are `(key, path)`; `key` names the file in [`Model::order`].
    pub fn read(sources: &[(&str, &Path)]) -> Self {
        let mut model = Model {
            items: BTreeMap::new(),
            order: BTreeMap::new(),
        };
        for (key, path) in sources {
            let text =
                fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let file = syn::parse_file(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let mut items = file.items;
            expand_palette(&mut items);
            let mut names = Vec::new();
            for item in items {
                let name = match &item {
                    Item::Struct(s) if is_pub_serde(&s.vis, &s.attrs) => s.ident.to_string(),
                    Item::Enum(e) if is_pub_serde(&e.vis, &e.attrs) => e.ident.to_string(),
                    _ => continue,
                };
                names.push(name.clone());
                if model.items.insert(name.clone(), item).is_some() {
                    panic!("two serde types are named {name}");
                }
            }
            model.order.insert((*key).to_owned(), names);
        }
        model
    }

    pub fn def(&self, name: &str) -> Def {
        match self.items.get(name) {
            Some(Item::Struct(s)) => read_struct(s),
            Some(Item::Enum(e)) => read_enum(e),
            _ => panic!("type {name} is not in the contract sources"),
        }
    }

    /// `roots` and every type they reach, roots first, then in the order they are reached.
    pub fn reachable(&self, roots: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut queue: Vec<String> = roots.to_vec();
        let mut next = 0;
        while let Some(name) = queue.get(next).cloned() {
            next += 1;
            if out.contains(&name) {
                continue;
            }
            let def = self.def(&name);
            out.push(name);
            let mut refs = Vec::new();
            match &def.shape {
                Shape::String => {}
                Shape::Struct {
                    fields, flatten, ..
                } => {
                    fields.iter().for_each(|f| named(&f.ty, &mut refs));
                    refs.extend(flatten.iter().cloned());
                }
                Shape::Enum { variants, .. } => {
                    for variant in variants {
                        match &variant.data {
                            Data::Unit => {}
                            Data::Newtype(ty) => named(ty, &mut refs),
                            Data::Struct(fields) => {
                                fields.iter().for_each(|f| named(&f.ty, &mut refs))
                            }
                        }
                    }
                }
            }
            queue.extend(refs);
        }
        out
    }
}

fn named(ty: &Ty, out: &mut Vec<String>) {
    match ty {
        Ty::Named(name) => out.push(name.clone()),
        Ty::Option(inner) | Ty::List(inner) | Ty::Map { value: inner, .. } => named(inner, out),
        _ => {}
    }
}

fn is_pub_serde(vis: &syn::Visibility, attrs: &[Attribute]) -> bool {
    if !matches!(vis, syn::Visibility::Public(_)) {
        return false;
    }
    let mut serde = false;
    for attr in attrs.iter().filter(|a| a.path().is_ident("derive")) {
        attr.parse_nested_meta(|meta| {
            let last = meta.path.segments.last().map(|s| s.ident.to_string());
            serde |= matches!(last.as_deref(), Some("Serialize" | "Deserialize"));
            Ok(())
        })
        .expect("derive list");
    }
    serde
}

/// The text of `///` comments: lines joined with `\n`, one leading space removed.
fn docs(attrs: &[Attribute]) -> Option<String> {
    let lines: Vec<String> = attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .map(|a| match &a.meta {
            Meta::NameValue(nv) => match &nv.value {
                Expr::Lit(syn::ExprLit {
                    lit: Lit::Str(s), ..
                }) => {
                    let line = s.value();
                    line.strip_prefix(' ')
                        .unwrap_or(&line)
                        .trim_end()
                        .to_owned()
                }
                _ => panic!("doc attribute is not a string"),
            },
            _ => panic!("doc attribute is not `doc = \"...\"`"),
        })
        .collect();
    let text = lines.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// The serde attributes this model knows. Any other key is a panic.
#[derive(Default)]
struct Serde {
    rename_all: Option<String>,
    rename: Option<String>,
    tag: Option<String>,
    deny_unknown: bool,
    default: bool,
    skip_if: bool,
    flatten: bool,
    into_string: bool,
}

fn serde_attrs(attrs: &[Attribute], context: &str) -> Serde {
    let mut out = Serde::default();
    for attr in attrs.iter().filter(|a| a.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
            let key = meta
                .path
                .get_ident()
                .map(Ident::to_string)
                .unwrap_or_default();
            let string = |meta: &syn::meta::ParseNestedMeta| -> syn::Result<String> {
                Ok(meta.value()?.parse::<syn::LitStr>()?.value())
            };
            match key.as_str() {
                "rename_all" => out.rename_all = Some(string(&meta)?),
                "rename" => out.rename = Some(string(&meta)?),
                "tag" => out.tag = Some(string(&meta)?),
                "deny_unknown_fields" => out.deny_unknown = true,
                "flatten" => out.flatten = true,
                "skip_serializing_if" => {
                    string(&meta)?;
                    out.skip_if = true;
                }
                "default" => {
                    if meta.input.peek(Token![=]) {
                        string(&meta)?;
                    }
                    out.default = true;
                }
                "into" | "try_from" | "from" => {
                    let target = string(&meta)?;
                    assert_eq!(
                        target, "String",
                        "{context}: serde({key}) of a non-String type"
                    );
                    out.into_string = true;
                }
                other => {
                    panic!("{context}: serde({other}) is not supported by the contract generator")
                }
            }
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{context}: {e}"));
    }
    out
}

fn read_struct(item: &ItemStruct) -> Def {
    let name = item.ident.to_string();
    assert!(
        item.generics.params.is_empty(),
        "{name}: generic types are not supported"
    );
    let attrs = serde_attrs(&item.attrs, &name);
    let shape = if attrs.into_string {
        Shape::String
    } else {
        let Fields::Named(named) = &item.fields else {
            panic!("{name}: only structs with named fields are supported");
        };
        let mut fields = Vec::new();
        let mut flatten = Vec::new();
        for field in &named.named {
            let ident = field.ident.as_ref().expect("named field").to_string();
            let context = format!("{name}.{ident}");
            let f = serde_attrs(&field.attrs, &context);
            if f.flatten {
                match ty(&field.ty, &context) {
                    Ty::Named(inner) => flatten.push(inner),
                    other => panic!("{context}: flatten of {other:?} is not supported"),
                }
                continue;
            }
            fields.push(read_field(
                &ident,
                &field.ty,
                &field.attrs,
                f,
                attrs.rename_all.as_deref(),
                &context,
            ));
        }
        assert!(
            !attrs.deny_unknown || flatten.is_empty(),
            "{name}: deny_unknown_fields with flatten is not supported"
        );
        Shape::Struct {
            fields,
            flatten,
            deny_unknown: attrs.deny_unknown,
        }
    };
    assert!(
        attrs.tag.is_none() && !attrs.default,
        "{name}: unsupported container attribute"
    );
    Def {
        name,
        docs: docs(&item.attrs),
        shape,
    }
}

fn read_field(
    ident: &str,
    rust: &Type,
    attrs: &[Attribute],
    f: Serde,
    rename_all: Option<&str>,
    context: &str,
) -> Field {
    assert!(
        f.rename_all.is_none() && f.tag.is_none() && !f.into_string,
        "{context}: unsupported field attribute"
    );
    let ty = ty(rust, context);
    let wire = f
        .rename
        .unwrap_or_else(|| rename_field(ident, rename_all, context));
    Field {
        wire,
        docs: docs(attrs),
        may_be_missing: f.default || matches!(ty, Ty::Option(_)),
        may_be_skipped: f.skip_if,
        ty,
    }
}

fn read_enum(item: &ItemEnum) -> Def {
    let name = item.ident.to_string();
    assert!(
        item.generics.params.is_empty(),
        "{name}: generic types are not supported"
    );
    let attrs = serde_attrs(&item.attrs, &name);
    assert!(
        !attrs.into_string && !attrs.default,
        "{name}: unsupported container attribute"
    );
    let variants = item
        .variants
        .iter()
        .map(|variant| {
            let ident = variant.ident.to_string();
            let context = format!("{name}::{ident}");
            let v = serde_attrs(&variant.attrs, &context);
            assert!(
                v.rename_all.is_none() && v.tag.is_none() && !v.flatten && !v.default && !v.skip_if,
                "{context}: unsupported variant attribute"
            );
            let data = match &variant.fields {
                Fields::Unit => Data::Unit,
                Fields::Unnamed(f) if f.unnamed.len() == 1 => {
                    assert!(
                        attrs.tag.is_none(),
                        "{context}: newtype variants of tagged enums are not supported"
                    );
                    Data::Newtype(ty(&f.unnamed[0].ty, &context))
                }
                Fields::Unnamed(_) => panic!("{context}: tuple variants are not supported"),
                // `rename_all` of an enum renames its variants, not their fields.
                Fields::Named(f) => Data::Struct(
                    f.named
                        .iter()
                        .map(|field| {
                            let ident = field.ident.as_ref().expect("named field").to_string();
                            let context = format!("{context}.{ident}");
                            let fa = serde_attrs(&field.attrs, &context);
                            assert!(
                                !fa.flatten,
                                "{context}: flatten in a variant is not supported"
                            );
                            read_field(&ident, &field.ty, &field.attrs, fa, None, &context)
                        })
                        .collect(),
                ),
            };
            Variant {
                wire: v.rename.unwrap_or_else(|| {
                    rename_variant(&ident, attrs.rename_all.as_deref(), &context)
                }),
                docs: docs(&variant.attrs),
                data,
            }
        })
        .collect();
    Def {
        name,
        docs: docs(&item.attrs),
        shape: Shape::Enum {
            tag: attrs.tag,
            variants,
            deny_unknown: attrs.deny_unknown,
        },
    }
}

/// serde's `rename_all` for a `snake_case` field name.
fn rename_field(ident: &str, rule: Option<&str>, context: &str) -> String {
    match rule {
        None | Some("snake_case") => ident.to_owned(),
        Some("camelCase") => {
            let mut out = String::new();
            let mut upper = false;
            for c in ident.chars() {
                if c == '_' {
                    upper = true;
                } else if upper {
                    out.extend(c.to_uppercase());
                    upper = false;
                } else {
                    out.push(c);
                }
            }
            out
        }
        Some(other) => panic!("{context}: rename_all = {other:?} is not supported"),
    }
}

/// serde's `rename_all` for a `PascalCase` variant name.
fn rename_variant(ident: &str, rule: Option<&str>, context: &str) -> String {
    match rule {
        None => ident.to_owned(),
        Some("camelCase") => {
            let mut chars = ident.chars();
            chars
                .next()
                .map(|first| first.to_lowercase().chain(chars).collect())
                .unwrap_or_default()
        }
        Some("snake_case") => {
            let mut out = String::new();
            for (i, c) in ident.char_indices() {
                if c.is_uppercase() && i > 0 {
                    out.push('_');
                }
                out.extend(c.to_lowercase());
            }
            out
        }
        Some(other) => panic!("{context}: rename_all = {other:?} is not supported"),
    }
}

fn ty(rust: &Type, context: &str) -> Ty {
    let Type::Path(path) = rust else {
        panic!(
            "{context}: type {} is not supported",
            rust.to_token_stream()
        );
    };
    let last = path.path.segments.last().expect("type path");
    let args: Vec<Ty> = match &last.arguments {
        PathArguments::None => Vec::new(),
        PathArguments::AngleBracketed(a) => a
            .args
            .iter()
            .map(|arg| match arg {
                GenericArgument::Type(t) => ty(t, context),
                _ => panic!("{context}: generic argument is not a type"),
            })
            .collect(),
        PathArguments::Parenthesized(_) => panic!("{context}: function types are not supported"),
    };
    let int = |min: Option<i64>, max: Option<u64>| Ty::Int { min, max };
    let one = |args: Vec<Ty>| -> Box<Ty> {
        let [inner] =
            <[Ty; 1]>::try_from(args).unwrap_or_else(|_| panic!("{context}: one type argument"));
        Box::new(inner)
    };
    match last.ident.to_string().as_str() {
        "bool" => Ty::Bool,
        "String" => Ty::String,
        "u8" => int(Some(0), Some(u8::MAX.into())),
        "u16" => int(Some(0), Some(u16::MAX.into())),
        // The device's `usize` is 32-bit.
        "u32" | "usize" => int(Some(0), Some(u32::MAX.into())),
        "u64" => int(Some(0), None),
        "i8" => int(Some(i8::MIN.into()), Some(i8::MAX as u64)),
        "i16" => int(Some(i16::MIN.into()), Some(i16::MAX as u64)),
        "i32" => int(Some(i32::MIN.into()), Some(i32::MAX as u64)),
        "i64" => int(None, None),
        "f32" | "f64" => Ty::Float,
        "Value" => Ty::Json,
        "Version" => Ty::Semver,
        "Option" => Ty::Option(one(args)),
        "Vec" => Ty::List(one(args)),
        "Box" => *one(args),
        "BTreeMap" | "HashMap" => {
            let [key, value] = <[Ty; 2]>::try_from(args)
                .unwrap_or_else(|_| panic!("{context}: map with two type arguments"));
            let int_keys = match key {
                Ty::String => false,
                Ty::Int { .. } => true,
                other => panic!("{context}: map key {other:?} is not supported"),
            };
            Ty::Map {
                int_keys,
                value: Box::new(value),
            }
        }
        name => {
            assert!(
                args.is_empty(),
                "{context}: generic type {name} is not supported"
            );
            Ty::Named(name.to_owned())
        }
    }
}

// --- `palette!` ------------------------------------------------------------------------------

/// One `/// docs  name = 0xrrggbb,` entry of a `palette! { ... }` call.
struct Role {
    docs: Vec<Attribute>,
    name: Ident,
    stock: Literal,
}

impl Parse for Role {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let docs = input.call(Attribute::parse_outer)?;
        let name = input.parse()?;
        input.parse::<Token![=]>()?;
        let stock = input.parse()?;
        Ok(Role { docs, name, stock })
    }
}

/// Expands the `palette! { ... }` call of `items` with the body of the file's
/// `macro_rules! palette` and adds the items it defines (`tetrad-theme/src/lib.rs`: `Colors`).
/// A plain `macro_rules!` substitution of `$role`, `$stock` and `$doc`.
fn expand_palette(items: &mut Vec<Item>) {
    let Some(rules) = items.iter().find_map(|item| match item {
        Item::Macro(m)
            if m.mac.path.is_ident("macro_rules")
                && m.ident.as_ref().is_some_and(|i| i == "palette") =>
        {
            Some(m.mac.tokens.clone())
        }
        _ => None,
    }) else {
        return;
    };
    // One arm: `(pattern) => { body };`. The pattern must still bind what `substitute` fills.
    let mut arm = rules.into_iter();
    let pattern = match arm.next() {
        Some(TokenTree::Group(g)) => g.stream().to_string(),
        other => panic!("palette! arm starts with {other:?}"),
    };
    for binding in ["$ doc : meta", "$ role : ident", "$ stock : literal"] {
        assert!(
            pattern.contains(binding),
            "palette! no longer binds `{binding}`"
        );
    }
    let body = arm
        .find_map(|t| match t {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => Some(g.stream()),
            _ => None,
        })
        .expect("palette! body");
    let roles: Vec<Role> = items
        .iter()
        .filter_map(|item| match item {
            Item::Macro(call) if call.mac.path.is_ident("palette") => Some(
                call.mac
                    .parse_body_with(Punctuated::<Role, Token![,]>::parse_terminated)
                    .expect("palette! call"),
            ),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(!roles.is_empty(), "palette! is defined but not called");
    let file: syn::File =
        syn::parse2(substitute(body, &roles, None)).expect("palette! expansion parses");
    items.extend(file.items);
}

/// `macro_rules!` substitution: `$( ... )*` repeats per role (or per doc line inside a role);
/// `$role`, `$stock` and `$doc` are that role's values.
fn substitute(
    body: TokenStream,
    roles: &[Role],
    role: Option<(&Role, Option<&Attribute>)>,
) -> TokenStream {
    let mut out = TokenStream::new();
    let mut tokens = body.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Punct(p) if p.as_char() == '$' => match tokens.next() {
                Some(TokenTree::Ident(var)) => {
                    let (role, doc) = role.unwrap_or_else(|| panic!("${var} outside a repetition"));
                    let value = match var.to_string().as_str() {
                        "role" => role.name.to_token_stream(),
                        "stock" => role.stock.to_token_stream(),
                        // `#[$doc]`: the meta of one doc attribute.
                        "doc" => doc
                            .expect("$doc outside its repetition")
                            .meta
                            .to_token_stream(),
                        other => panic!("palette! binds no ${other}"),
                    };
                    out.extend(value);
                }
                Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis => {
                    // Separator-less `*` repetitions only.
                    match tokens.next() {
                        Some(TokenTree::Punct(star)) if star.as_char() == '*' => {}
                        other => panic!("palette! repetition ends in {other:?}"),
                    }
                    let inner = group.stream();
                    match role {
                        None => roles.iter().for_each(|r| {
                            out.extend(substitute(inner.clone(), roles, Some((r, None))))
                        }),
                        Some((r, _)) => r.docs.iter().for_each(|d| {
                            out.extend(substitute(inner.clone(), roles, Some((r, Some(d)))))
                        }),
                    }
                }
                other => panic!("palette! has `$` before {other:?}"),
            },
            TokenTree::Group(group) => {
                let mut g = Group::new(group.delimiter(), substitute(group.stream(), roles, role));
                g.set_span(group.span());
                out.extend([TokenTree::Group(g)]);
            }
            other => out.extend([other]),
        }
    }
    out
}
