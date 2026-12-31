//! The pagy gem's `pagy([:offset | :countless,] collection, **options)`,
//! typed at the call.
//!
//! `@pagy, @records = pagy(collection, ...)` answers `[Pagy, <collection>]`
//! (or `[Pagy::Countless, Array[Model]]` for `:countless`): the second
//! element depends on the collection argument's own type, which a static
//! registry entry cannot express. So the call is typed here, from the
//! arguments, for the shapes `runtime/ruby/action_controller/pagy.rb` models:
//!
//! * default (`:offset`) or explicit `:offset`: an ActiveRecord `Relation`,
//!   an `Array` (natively supported by Pagy 43's `OffsetPaginator`), or a
//!   gradual (`Untyped`) collection;
//! * explicit `:countless`: an ActiveRecord `Relation` or gradual collection
//!   (not a known `Array`, which raises `NoMethodError` in the gem), returning
//!   `[Pagy::Countless, Array[Model]]` (or `Untyped` when gradual);
//! * optional trailing keyword options (`kwargs: true`):
//!   - `limit:`: an Integer, Float, String, nil, bool, or `ParamValue`
//!     expression (literal `<= 0` stays refused at analysis; dynamic invalid
//!     values raise `Pagy::OptionError` at runtime);
//!   - `page:`: an Integer, Float, String, nil, bool, or `ParamValue`
//!     expression;
//!   - `count_over:` (`:offset` only): a Bool, nil, or gradual expression;
//!   - `items:`: ignored as in pagy 43, emitting a warning that names the
//!     active default page size (`Pagy::OPTIONS[:limit]` or 20).
//!
//! Anything else — another paginator (`:searchkick`, `:keyset`, `:calendar`,
//! ...), another option (`count:`, `max_limit:`, `client_limit:`, `jsonapi:`,
//! ...), keyword splats (`**options`), positional hash literals (`{ limit: 3 }`),
//! or an incompatible controller `pagy` wrapper — is refused with a diagnostic
//! naming it, while still typing the call so the refusal is the one error.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pagy43Paginator {
    Offset,
    Countless,
}

impl<'a> BodyTyper<'a> {
    /// What `pagy` (v9 and v43 `:countless`) expects as a scope: a Relation,
    /// the unique Relation across closed union variants, or `Untyped` when the
    /// analysis could not type the scope at all (gradual). `None` for an Array
    /// or any other known non-scope type.
    fn pagy_scope_ty(&self, ty: Option<&Ty>) -> Option<Ty> {
        match ty {
            None | Some(Ty::Untyped) | Some(Ty::Var { .. }) => Some(Ty::Untyped),
            Some(Ty::Relation { of }) => Some(Ty::Relation { of: of.clone() }),
            Some(Ty::Array { .. }) => None,
            Some(Ty::Union { variants }) => {
                let mut closed: Option<Ty> = None;
                for variant in variants {
                    match self.pagy_scope_ty(Some(variant))? {
                        Ty::Untyped => {}
                        known => match &closed {
                            Some(prev) if *prev != known => return None,
                            _ => closed = Some(known),
                        },
                    }
                }
                Some(closed.unwrap_or(Ty::Untyped))
            }
            _ => None,
        }
    }

    /// What Pagy 43 `:offset` (implicit or explicit) accepts as a collection:
    /// a Relation, an Array, a compatible union of them (e.g. `Array[T] |
    /// Array[Untyped]` from an early `return []`), or `Untyped` (gradual).
    fn pagy_offset_collection_ty(&self, ty: Option<&Ty>) -> Option<Ty> {
        match ty {
            None | Some(Ty::Untyped) | Some(Ty::Var { .. }) => Some(Ty::Untyped),
            Some(Ty::Relation { of }) => Some(Ty::Relation { of: of.clone() }),
            Some(Ty::Array { elem }) => Some(Ty::Array { elem: elem.clone() }),
            Some(Ty::Union { variants }) => {
                let mut rel: Option<Ty> = None;
                let mut arr_elems: Vec<Ty> = Vec::new();
                let mut has_arr = false;
                for variant in variants {
                    match self.pagy_offset_collection_ty(Some(variant))? {
                        Ty::Untyped => {}
                        Ty::Relation { of } => {
                            let r = Ty::Relation { of };
                            match &rel {
                                Some(prev) if *prev != r => return None,
                                _ => rel = Some(r),
                            }
                        }
                        Ty::Array { elem } => {
                            has_arr = true;
                            if !matches!(&*elem, Ty::Untyped | Ty::Var { .. })
                                && !arr_elems.contains(&*elem)
                            {
                                arr_elems.push((*elem).clone());
                            }
                        }
                        other => return Some(other),
                    }
                }
                let arr = has_arr.then(|| {
                    let elem = match arr_elems.len() {
                        0 => Ty::Untyped,
                        1 => arr_elems.pop().unwrap(),
                        _ => Ty::Union { variants: arr_elems.into() },
                    };
                    Ty::Array { elem: std::sync::Arc::new(elem) }
                });
                match (rel, arr) {
                    (Some(r), Some(a)) => Some(Ty::Union { variants: vec![r, a].into() }),
                    (Some(r), None) => Some(r),
                    (None, Some(a)) => Some(a),
                    (None, None) => Some(Ty::Untyped),
                }
            }
            _ => None,
        }
    }

    fn is_param_value_class(id: &ClassId) -> bool {
        matches!(
            id.0.as_str(),
            "ActionController::Parameters" | "ActionDispatch::Http::UploadedFile"
        ) || Ty::Class { id: id.clone(), args: vec![].into() } == send::param_value_ty()
    }

    fn pagy43_int_option_ty(ty: Option<&Ty>) -> bool {
        Self::pagy43_int_option_ty_inner(ty, false)
    }

    /// Admit numeric/string/nil/bool values and `params[...]` union reads,
    /// while refusing bare statically known `Array` literals/expressions.
    fn pagy43_int_option_ty_inner(ty: Option<&Ty>, in_param_union: bool) -> bool {
        match ty {
            None
            | Some(Ty::Untyped)
            | Some(Ty::Var { .. })
            | Some(Ty::Int)
            | Some(Ty::Float)
            | Some(Ty::Str)
            | Some(Ty::Nil)
            | Some(Ty::Bool) => true,
            Some(Ty::Array { .. }) => in_param_union,
            Some(Ty::Union { variants }) => {
                let has_param_marker = in_param_union
                    || variants.iter().any(|v| {
                        matches!(v, Ty::Class { id, .. } if Self::is_param_value_class(id))
                    });
                variants
                    .iter()
                    .all(|v| Self::pagy43_int_option_ty_inner(Some(v), has_param_marker))
            }
            Some(Ty::Class { id, .. }) => Self::is_param_value_class(id),
            Some(_) => false,
        }
    }

    fn pagy43_bool_option_ty(ty: Option<&Ty>) -> bool {
        match ty {
            None | Some(Ty::Untyped) | Some(Ty::Var { .. }) | Some(Ty::Bool) | Some(Ty::Nil) => true,
            Some(Ty::Union { variants }) => variants.iter().all(|v| Self::pagy43_bool_option_ty(Some(v))),
            Some(_) => false,
        }
    }

    /// `@pagy.series_nav(id: "x")` and the like: the object's helpers take
    /// no arguments here, and an argument the runtime would ignore is an
    /// approximation, so it is refused by name instead. Walks superclasses
    /// so `Pagy::Countless` inherits the exact same refusal parity as `Pagy`.
    pub(super) fn pagy_object_refusal(
        &self,
        recv_ty: Option<&Ty>,
        method: &Symbol,
        args: &[Expr],
    ) -> Option<crate::diagnostic::DiagnosticKind> {
        let Some(Ty::Class { id, .. }) = recv_ty else { return None };
        // Cleared by the `[]` read on it when its key is one pagy9.rb's `vars` holds (`pagy9_vars_read`).
        if id.0.as_str() == "Pagy" && method.as_str() == "vars" && self.classes().contains_key(&ClassId(Symbol::from("Pagy::Backend"))) {
            return Some(crate::diagnostic::DiagnosticKind::Unsupported {
                target: None,
                construct: Symbol::from("pagy"),
                detail: "`Pagy#vars` is modeled only as `vars[k]` for `count`, `limit`, `page`, `items`, `outset` or `size`".into(),
            });
        }
        if !matches!(id.0.as_str(), "Pagy" | "Pagy::Countless") || args.is_empty() {
            return None;
        }
        let mut known = false;
        let mut cur = Some(id);
        for _ in 0..8 {
            let Some(cid) = cur else { break };
            let Some(cls) = self.classes().get(cid) else { break };
            if cls.instance_methods.contains_key(method) {
                known = true;
                break;
            }
            cur = cls.parent.as_ref();
        }
        // An unknown method is already "no known method on Pagy / Pagy::Countless".
        known.then(|| crate::diagnostic::DiagnosticKind::Unsupported {
            target: None,
            construct: Symbol::from("pagy"),
            detail: format!(
                "`{}#{}` takes no arguments here (`id:`, `aria_label:`, `item_name:`, a style, ... are not modeled)",
                id.0.as_str(),
                method.as_str()
            ),
        })
    }

    /// `Some(type)` when this implicit-self `pagy` call is the gem's.
    /// `None` leaves ordinary dispatch to it (not a controller, or the app
    /// does not lock the gem).
    pub(super) fn pagy_call_ty(
        &self,
        method: &Symbol,
        args: &[Expr],
        ctx: &Ctx,
        refusal: &mut Option<crate::diagnostic::DiagnosticKind>,
    ) -> Option<Ty> {
        let pagy_id = ClassId(Symbol::from("Pagy"));
        self.classes().get(&pagy_id)?;
        if self.classes().contains_key(&ClassId(Symbol::from("Pagy::Backend"))) {
            return self.pagy9_call_ty(method, args, ctx, refusal);
        }
        if method.as_str() != "pagy" {
            return None;
        }
        let Some(Ty::Class { id: self_id, .. }) = &ctx.self_ty else { return None };
        // Only inside a controller: some class up the chain carries the
        // registry's `pagy` (registry/controllers). Combine EVERY app-defined
        // `pagy` wrapper across `self_id`, all of its ancestors up to
        // `ActionController::Base`, and all of its descendants (most
        // restrictive wins: `Unsupported` > `ImplicitOnly` > `Forwarding`).
        let mut current = Some(self_id);
        let mut in_controller = false;
        let mut wrapper: Option<crate::analyze::PagyWrapperKind> = None;
        let combine = |acc: &mut Option<crate::analyze::PagyWrapperKind>,
                       next: crate::analyze::PagyWrapperKind| {
            *acc = Some(match *acc {
                Some(prev) => prev.combine(next),
                None => next,
            });
        };
        for _ in 0..32 {
            let Some(cid) = current else { break };
            if let Some(&kind) = self.pagy_wrappers.and_then(|m| m.get(cid)) {
                combine(&mut wrapper, kind);
            }
            let Some(cls) = self.classes().get(cid) else { break };
            if cls.class_methods.contains_key(&Symbol::from("pagy")) {
                in_controller = true;
            }
            current = cls.parent.as_ref();
        }
        if !in_controller {
            return None;
        }
        if let Some(wrappers) = self.pagy_wrappers {
            for (cid, &kind) in wrappers {
                if cid == self_id {
                    continue;
                }
                let mut anc = self.classes().get(cid).and_then(|c| c.parent.as_ref());
                for _ in 0..32 {
                    let Some(parent_id) = anc else { break };
                    if parent_id == self_id {
                        combine(&mut wrapper, kind);
                        break;
                    }
                    anc = self.classes().get(parent_id).and_then(|c| c.parent.as_ref());
                }
            }
        }

        let refuse = |detail: String, refusal: &mut Option<crate::diagnostic::DiagnosticKind>| {
            if refusal.is_none() {
                *refusal = Some(crate::diagnostic::DiagnosticKind::Unsupported {
                    target: None,
                    construct: Symbol::from("pagy"),
                    detail,
                });
            }
        };
        let countless_id = ClassId(Symbol::from("Pagy::Countless"));
        let result_for = |kind: Pagy43Paginator, records: Ty| {
            let cls = match kind {
                Pagy43Paginator::Offset => pagy_id.clone(),
                Pagy43Paginator::Countless => countless_id.clone(),
            };
            Ty::Tuple {
                elems: vec![Ty::Class { id: cls, args: vec![].into() }, records].into(),
            }
        };

        if args.is_empty() {
            refuse("`pagy` needs a collection".into(), refusal);
            return Some(result_for(Pagy43Paginator::Offset, Ty::Untyped));
        }

        let (explicit, paginator, rest) = match &*args[0].node {
            ExprNode::Lit { value: crate::expr::Literal::Sym { value } } => {
                let kind = match value.as_str() {
                    "offset" => Pagy43Paginator::Offset,
                    "countless" => Pagy43Paginator::Countless,
                    other => {
                        refuse(
                            format!(
                                "paginator `:{other}` is not modeled; supported paginators are `:offset` (or omitted) and `:countless`"
                            ),
                            refusal,
                        );
                        return Some(result_for(Pagy43Paginator::Offset, Ty::Untyped));
                    }
                };
                (true, kind, &args[1..])
            }
            ExprNode::Splat { .. } | ExprNode::ForwardArgs => {
                refuse("splat or forwarded positional arguments are not modeled in `pagy`".into(), refusal);
                return Some(result_for(Pagy43Paginator::Offset, Ty::Untyped));
            }
            ExprNode::KeywordSplat { .. }
            | ExprNode::ForwardKeywords
            | ExprNode::ForwardKeywordsWithPairs { .. } => {
                refuse("keyword splat (`**options`) is not modeled in `pagy`".into(), refusal);
                return Some(result_for(Pagy43Paginator::Offset, Ty::Untyped));
            }
            _ if matches!(args[0].ty.as_ref(), Some(Ty::Sym)) => {
                refuse(
                    "a dynamic paginator Symbol is not modeled; pass a literal `:offset`, `:countless`, or omit it".into(),
                    refusal,
                );
                return Some(result_for(Pagy43Paginator::Offset, Ty::Untyped));
            }
            _ => (false, Pagy43Paginator::Offset, args),
        };

        match wrapper {
            Some(crate::analyze::PagyWrapperKind::Unsupported) => {
                refuse(
                    "this controller's `pagy` wrapper signature is not modeled; supported wrapper signatures are `(collection, **vars)` (implicit calls only), `(*args, **vars)`, `(*, **)`, or `(...)`".into(),
                    refusal,
                );
            }
            Some(crate::analyze::PagyWrapperKind::ImplicitOnly) if explicit => {
                refuse(
                    "this controller's `pagy` wrapper takes `(collection, **vars)` and cannot forward an explicit paginator argument; use `(*args, **vars)`, `(*, **)`, or `(...)`".into(),
                    refusal,
                );
            }
            _ => {}
        }

        let Some(collection_expr) = rest.first() else {
            refuse("`pagy` needs a collection".into(), refusal);
            return Some(result_for(paginator, Ty::Untyped));
        };
        if matches!(
            &*collection_expr.node,
            ExprNode::Splat { .. }
                | ExprNode::ForwardArgs
                | ExprNode::KeywordSplat { .. }
                | ExprNode::ForwardKeywords
                | ExprNode::ForwardKeywordsWithPairs { .. }
        ) {
            refuse("splat or forwarded arguments are not modeled in `pagy`".into(), refusal);
            return Some(result_for(paginator, Ty::Untyped));
        }

        let scope_ty = collection_expr.ty.as_ref();
        let records = match paginator {
            Pagy43Paginator::Offset => {
                let rec = self.pagy_offset_collection_ty(scope_ty);
                if rec.is_none() {
                    refuse(
                        format!(
                            "the collection must be an ActiveRecord scope or an Array (got {})",
                            scope_ty.map_or("an untyped value".to_string(), |t| format!("{t:?}")),
                        ),
                        refusal,
                    );
                }
                rec.unwrap_or(Ty::Untyped)
            }
            Pagy43Paginator::Countless => match self.pagy_scope_ty(scope_ty) {
                Some(Ty::Relation { of }) => Ty::Array {
                    elem: std::sync::Arc::new(Ty::Class { id: of, args: vec![].into() }),
                },
                Some(Ty::Untyped) => Ty::Untyped,
                _ => {
                    refuse(
                        format!(
                            "the collection for `:countless` must be an ActiveRecord scope (got {}); paginating an Array with `:countless` is not modeled",
                            scope_ty.map_or("an untyped value".to_string(), |t| format!("{t:?}")),
                        ),
                        refusal,
                    );
                    Ty::Untyped
                }
            },
        };

        let mut ignored_items = false;
        match &rest[1..] {
            [] => {}
            [opts] => match &*opts.node {
                ExprNode::Hash { entries, kwargs: true } => {
                    for (k, v) in entries {
                        let key = match &*k.node {
                            ExprNode::Lit { value: crate::expr::Literal::Sym { value } } => value.as_str().to_string(),
                            _ => {
                                refuse("an option key that is not a Symbol literal is not modeled".into(), refusal);
                                break;
                            }
                        };
                        match key.as_str() {
                            "items" => {
                                ignored_items = true;
                            }
                            "limit" => {
                                if matches!(&*v.node, ExprNode::Lit { value: crate::expr::Literal::Int { value } } if *value <= 0) {
                                    refuse(
                                        "`limit:` must be a literal Integer of at least 1 (the gem raises Pagy::OptionError otherwise)".into(),
                                        refusal,
                                    );
                                    break;
                                }
                                if !Self::pagy43_int_option_ty(v.ty.as_ref()) {
                                    refuse(
                                        format!("`limit:` must be an Integer, Float, String, nil, or boolean (got {:?})", v.ty),
                                        refusal,
                                    );
                                    break;
                                }
                            }
                            "page" => {
                                if !Self::pagy43_int_option_ty(v.ty.as_ref()) {
                                    refuse(
                                        format!("`page:` must be an Integer, Float, String, nil, or boolean (got {:?})", v.ty),
                                        refusal,
                                    );
                                    break;
                                }
                            }
                            "count_over" => {
                                if paginator == Pagy43Paginator::Countless {
                                    refuse("option `count_over:` is not modeled on `:countless`".into(), refusal);
                                    break;
                                }
                                if !Self::pagy43_bool_option_ty(v.ty.as_ref()) {
                                    refuse(
                                        format!("`count_over:` must be a boolean or nil (got {:?})", v.ty),
                                        refusal,
                                    );
                                    break;
                                }
                            }
                            _ => {
                                refuse(
                                    format!("option `{key}:` is not modeled (only `limit:`, `page:`, and `count_over:` are)"),
                                    refusal,
                                );
                                break;
                            }
                        }
                    }
                }
                ExprNode::Hash { kwargs: false, .. } => {
                    refuse("options must be passed as keyword arguments, not a positional Hash literal".into(), refusal);
                }
                ExprNode::KeywordSplat { .. }
                | ExprNode::ForwardKeywords
                | ExprNode::ForwardKeywordsWithPairs { .. } => {
                    refuse("keyword splat (`**options`) is not modeled in `pagy`".into(), refusal);
                }
                ExprNode::Splat { .. } | ExprNode::ForwardArgs => {
                    refuse("splat or forwarded arguments are not modeled in `pagy`".into(), refusal);
                }
                _ => refuse("the options must be keyword arguments (`limit:`, `page:`, `count_over:`)".into(), refusal),
            },
            _ => refuse("expected a collection and at most one options hash".into(), refusal),
        }
        if ignored_items && refusal.is_none() {
            *refusal = Some(crate::diagnostic::DiagnosticKind::LowerResidue {
                pass: Symbol::from("pagy"),
                construct: Symbol::from("pagy(..., items:)"),
                reason: Symbol::from(format!(
                    "pagy 43 does not read `items:` (it is `limit:` now), so the page size stays {}",
                    self.pagy_default_limit
                )),
            });
        }
        Some(result_for(paginator, records))
    }

    fn includes_pagy_backend(&self, ctx: &Ctx) -> bool {
        let Some(Ty::Class { id: self_id, .. }) = &ctx.self_ty else { return false };
        let mut current = Some(self_id);
        for _ in 0..32 {
            let Some(cid) = current else { break };
            let Some(cls) = self.classes().get(cid) else { break };
            if cls.includes.iter().any(|m| m.0.as_str().trim_start_matches("::") == "Pagy::Backend") {
                return true;
            }
            current = cls.parent.as_ref();
        }
        false
    }

    /// Whether a controller up `ctx`'s chain carries the registry's `method`.
    fn in_pagy_controller(&self, method: &Symbol, ctx: &Ctx) -> bool {
        let Some(Ty::Class { id: self_id, .. }) = &ctx.self_ty else { return false };
        let mut current = Some(self_id);
        for _ in 0..32 {
            let Some(cid) = current else { break };
            let Some(cls) = self.classes().get(cid) else { break };
            // The registry's entry, not an app class that defines a `self.pagy_array` of its own on the way.
            if (cid.0.as_str() == "ApplicationController" || cid.0.as_str().starts_with("ActionController::")) && cls.class_methods.contains_key(method) {
                return true;
            }
            current = cls.parent.as_ref();
        }
        false
    }

    /// pagy before 43 (runtime/ruby/action_controller/pagy9.rb):
    /// `pagy(scope, **vars)` and the array extra's `pagy_array(array,
    /// **vars)`, with `limit:` and `page:` any value the gem reads with
    /// `to_i` (a String from the request, an Integer, nil), and `items:`
    /// a literal Integer it only keeps in `vars`.
    fn pagy9_call_ty(
        &self,
        method: &Symbol,
        args: &[Expr],
        ctx: &Ctx,
        refusal: &mut Option<crate::diagnostic::DiagnosticKind>,
    ) -> Option<Ty> {
        let array = match method.as_str() {
            "pagy" => false,
            "pagy_array" => true,
            _ => return None,
        };
        let refuse = |detail: String, refusal: &mut Option<crate::diagnostic::DiagnosticKind>| {
            if refusal.is_none() {
                *refusal = Some(crate::diagnostic::DiagnosticKind::Unsupported {
                    target: None,
                    construct: Symbol::from("pagy"),
                    detail,
                });
            }
        };
        if !self.in_pagy_controller(method, ctx) {
            // pagy9.rb's `Pagy::Backend` is an empty marker: outside a controller the include brings no `pagy`.
            if self.includes_pagy_backend(ctx) {
                refuse(format!("`{method}` from `include Pagy::Backend` is modeled on controllers only (it reads the request's params)"), refusal);
                return Some(Ty::Untyped);
            }
            return None;
        }
        let pagy_ty = Ty::Class { id: ClassId(Symbol::from("Pagy")), args: vec![].into() };
        let result = |records: Ty| Ty::Tuple { elems: vec![pagy_ty.clone(), records].into() };
        let Some(collection) = args.first() else {
            refuse(format!("`{method}` needs a collection"), refusal);
            return Some(result(Ty::Untyped));
        };
        let records = if array {
            match collection.ty.as_ref() {
                Some(Ty::Array { elem }) => Some(Ty::Array { elem: elem.clone() }),
                None | Some(Ty::Untyped) | Some(Ty::Var { .. }) => Some(Ty::Untyped),
                _ => None,
            }
        } else {
            self.pagy_scope_ty(collection.ty.as_ref())
        };
        if records.is_none() {
            let wanted = if array { "an Array the analysis can type" } else { "an ActiveRecord scope the analysis can type" };
            refuse(format!("the collection must be {wanted} (got {:?})", collection.ty), refusal);
        }
        match &args[1..] {
            [] => {}
            [opts] => match &*opts.node {
                ExprNode::Hash { entries, .. } => {
                    for (k, v) in entries {
                        let key = match &*k.node {
                            ExprNode::Lit { value: crate::expr::Literal::Sym { value } } => value.as_str().to_string(),
                            _ => {
                                refuse("an option key that is not a Symbol literal is not modeled".into(), refusal);
                                continue;
                            }
                        };
                        match key.as_str() {
                            "limit" | "page" => {
                                if !Self::pagy9_var_ty(v.ty.as_ref()) {
                                    refuse(
                                        format!("`{key}:` must be an Integer, a String or nil, read with `to_i` (got {:?})", v.ty),
                                        refusal,
                                    );
                                }
                            }
                            "items" => {
                                if !matches!(&*v.node, ExprNode::Lit { value: crate::expr::Literal::Int { .. } }) {
                                    refuse("`items:` is modeled only as a literal Integer (it is kept in `vars`, not read)".into(), refusal);
                                }
                            }
                            _ => refuse(format!("option `{key}:` is not modeled (only `limit:`, `page:` and `items:` are)"), refusal),
                        }
                    }
                }
                _ => refuse("the options must be a literal hash".into(), refusal),
            },
            _ => refuse("expected a collection and at most one options hash".into(), refusal),
        }
        Some(result(records.unwrap_or(Ty::Untyped)))
    }

    /// A value the runtime reads as the gem does: `nil`/`""` the default, an Integer or a String by `to_i`, and a
    /// request param of another shape (an Array, a nested hash, a file) raising Pagy::VariableError.
    fn pagy9_var_ty(ty: Option<&Ty>) -> bool {
        match ty {
            None | Some(Ty::Untyped) | Some(Ty::Var { .. }) | Some(Ty::Int) | Some(Ty::Str) | Some(Ty::Nil) | Some(Ty::Array { .. }) => true,
            Some(Ty::Union { variants }) => variants.iter().all(|v| Self::pagy9_var_ty(Some(v))),
            Some(Ty::Class { id, .. }) => matches!(id.0.as_str(), "ActionController::Parameters" | "ActionDispatch::Http::UploadedFile") || Some(&Ty::Class { id: id.clone(), args: vec![].into() }) == Some(&send::param_value_ty()),
            Some(_) => false,
        }
    }

    /// `pagy.vars[k]` for a key pagy9.rb's `vars` holds, the only use of `vars` admitted.
    pub(super) fn pagy9_vars_read(recv: &Expr, method: &Symbol, args: &[Expr]) -> bool {
        let ExprNode::Send { recv: Some(pagy), method: vars, args: none, .. } = &*recv.node else { return false };
        method.as_str() == "[]"
            && vars.as_str() == "vars"
            && none.is_empty()
            && matches!(&pagy.ty, Some(Ty::Class { id, .. }) if id.0.as_str() == "Pagy")
            && matches!(args, [k] if matches!(&*k.node, ExprNode::Lit { value: crate::expr::Literal::Sym { value } }
                if matches!(value.as_str(), "count" | "limit" | "page" | "items" | "outset" | "size")))
    }
}
