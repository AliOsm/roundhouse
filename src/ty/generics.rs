//! Class parameters on RBS instance signatures. The binder travels with
//! the type, including through nested containers and the method registry.

use super::{ClassParams, Ty};
use crate::dialect::LibraryClass;
use crate::ident::ClassId;
use std::sync::Arc;

impl LibraryClass {
    pub fn class_params(&self) -> Option<&Arc<ClassParams>> {
        self.methods
            .iter()
            .find_map(|m| m.signature.as_ref()?.class_binder(&self.name))
    }
}

impl Ty {
    pub(crate) fn class_binder(&self, owner: &ClassId) -> Option<&Arc<ClassParams>> {
        let find = |ty| Ty::class_binder(ty, owner);
        match self {
            Ty::TypeParam { binder, .. } if &binder.owner == owner => Some(binder),
            Ty::Array { elem } => elem.class_binder(owner),
            Ty::Hash { key, value } => key
                .class_binder(owner)
                .or_else(|| value.class_binder(owner)),
            Ty::Class { args, .. } | Ty::Tuple { elems: args } | Ty::Union { variants: args } => {
                args.iter().find_map(find)
            }
            Ty::Record { row } => row.fields.values().find_map(find),
            Ty::Fn(sig) => sig
                .params
                .iter()
                .find_map(|p| p.ty.class_binder(owner))
                .or_else(|| sig.ret.class_binder(owner))
                .or_else(|| sig.block.as_ref()?.class_binder(owner)),
            _ => None,
        }
    }

    /// Infer positional constructor arguments by matching the parameter
    /// pattern against each argument. Never bind a nested class's variables.
    pub(crate) fn constructed_type(&self, owner: &ClassId, args: &[crate::Expr]) -> Option<Ty> {
        let Ty::Fn(sig) = self else { return None };
        let binder = self.class_binder(owner)?;
        let mut slots = vec![None; binder.names.len()];
        for (param, arg) in sig.params.iter().zip(args) {
            if let Some(actual) = &arg.ty {
                param.ty.bind_argument(owner, actual, &mut slots);
            }
        }
        Some(Ty::Class {
            id: owner.clone(),
            args: slots
                .into_iter()
                .map(|t| t.unwrap_or(Ty::Untyped))
                .collect(),
        })
    }

    fn bind_argument(&self, owner: &ClassId, actual: &Ty, slots: &mut [Option<Ty>]) {
        match (self, actual) {
            (Ty::TypeParam { binder, index }, _) if &binder.owner == owner => {
                let slot = &mut slots[*index];
                *slot = Some(match slot.take() {
                    Some(previous) if &previous != actual => Ty::Untyped,
                    _ => actual.clone(),
                });
            }
            (Ty::Array { elem }, Ty::Array { elem: arg }) => elem.bind_argument(owner, arg, slots),
            (Ty::Hash { key, value }, Ty::Hash { key: k, value: v }) => {
                key.bind_argument(owner, k, slots);
                value.bind_argument(owner, v, slots);
            }
            (
                Ty::Class { id, args },
                Ty::Class {
                    id: other,
                    args: values,
                },
            ) if id == other => {
                for (param, arg) in args.iter().zip(values.iter()) {
                    param.bind_argument(owner, arg, slots);
                }
            }
            _ => {}
        }
    }
}
