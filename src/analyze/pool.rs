//! `ConnectionPool[T]`: what a pool's block makes rides on the pool's type, as a query's result does on a Promise
//! (`analyze::promise`), so `pool.with { |conn| … }` is typed by what it holds.

use crate::ident::{ClassId, Symbol};
use crate::ty::Ty;

pub const CLASS: &str = "ConnectionPool";

pub fn of(held: Ty) -> Ty {
    Ty::Class { id: ClassId(Symbol::from(CLASS)), args: vec![held].into() }
}

pub fn held_by(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::Class { id, args } if id.0.as_str() == CLASS => args.first(),
        _ => None,
    }
}
