//! The statements that ran on a class, in one list.
//!
//! A source offset doesn't say what ran before what: a Concern's `included do`
//! runs at the `include`, and a class macro's body at its call.
//! `LibraryClass::ran` says it. The walk of the body adds each statement as it
//! takes it, a block what it runs at the `include`, and an expanded macro what
//! it ran in place of its call. A model's is read off its body ([`of_model`]).
//!
//! The list holds the statements itself, and no other list does: the class's
//! methods ([`ClassBody::methods`]), its constants ([`ClassBody::constants`]),
//! its own `@x` and `@@x` writes ([`ClassBody::variables`]), its calls
//! ([`ClassBody::calls`]) and its includes ([`ClassBody::includes`]). A pass
//! that drops one of those has nothing to keep in step, as it is not asked for.

use serde::{Deserialize, Serialize};

use crate::det::HashMap;
use crate::dialect::{Include, MethodDef, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode, LValue, Literal, MacroStep};
use crate::ident::Symbol;
use crate::span::{FileId, Span};

/// The statements that ran on a class, in run order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClassBody(Vec<BodyStatement>);

/// One statement that ran on the class, or one item of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyStatement {
    pub item: BodyItem,
    /// Where in the class's own file it ran: its own start, or the end of the
    /// `include` or call that ran it.
    pub at: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BodyItem {
    /// A constant's name and its value, held here and nowhere else.
    Constant((Symbol, Expr)),
    /// The same of a top-level constant, which the class only hosts: the file
    /// wrote it outside any class, or in the block of a file-level
    /// `Data.define`, whose lexical scope is the top level. The class's own of
    /// the same name is another constant, which code in the class finds first.
    TopLevelConstant((Symbol, Expr)),
    /// A write to the class object's `@x` or to `@@x`. Held here and nowhere
    /// else.
    Variable(Expr),
    /// A call the class body makes that no other list takes: a gem's DSL
    /// (`rule(:name) { … }`), `extend`, `delegate`, a visibility marker.
    /// Kept as IR, so the Ruby targets replay it and a strict target reports
    /// the class unsupported; ingest ledgers each as `lower_residue`. Held
    /// here and nowhere else.
    Call(Expr),
    /// One module an `include` took, held here and nowhere else.
    Include(Include),
    /// A method, held here and nowhere else. The step is that of the macro
    /// call that defined it, whose index counts the statements ahead of it:
    /// such a method stands where the list has it, whatever its span says.
    Method(Box<MethodDef>, Option<MacroStep>),
    /// Where a method or a statement being walked is, until the list takes it
    /// in. A method may be written in a Concern or a macro.
    Listed {
        span: Span,
        /// The macro call that ran it (`ExprCold::macro_step`): two calls run
        /// one written statement twice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<MacroStep>,
    },
    /// Where a call or an `include` ran that no list holds now: a pass took it.
    /// What the pass makes of it, such as a write, is placed here, and it still
    /// says which file wrote the class.
    Dropped {
        span: Span,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<MacroStep>,
    },
}

impl BodyStatement {
    /// An item the class writes itself.
    pub fn own(span: Span) -> Self {
        BodyStatement { item: BodyItem::Listed { span, step: None }, at: span.start }
    }

    /// Where it is written.
    pub fn span(&self) -> Span {
        match &self.item {
            BodyItem::Constant((_, expr)) | BodyItem::TopLevelConstant((_, expr)) | BodyItem::Variable(expr) | BodyItem::Call(expr) => expr.span,
            BodyItem::Include(include) => include.span,
            BodyItem::Method(method, _) => method.name_span,
            BodyItem::Listed { span, .. } | BodyItem::Dropped { span, .. } => *span,
        }
    }

    pub fn step(&self) -> Option<MacroStep> {
        match &self.item {
            BodyItem::Constant((_, expr)) | BodyItem::TopLevelConstant((_, expr)) | BodyItem::Variable(expr) | BodyItem::Call(expr) => expr.cold().macro_step,
            BodyItem::Include(_) => None,
            BodyItem::Method(_, step) | BodyItem::Listed { step, .. } | BodyItem::Dropped { step, .. } => *step,
        }
    }

    fn write(&self) -> Option<&Expr> {
        match &self.item {
            BodyItem::Variable(write) => Some(write),
            _ => None,
        }
    }

    pub fn call(&self) -> Option<&Expr> {
        match &self.item {
            BodyItem::Call(call) => Some(call),
            _ => None,
        }
    }

    fn constant(&self) -> Option<&(Symbol, Expr)> {
        match &self.item {
            BodyItem::Constant(constant) | BodyItem::TopLevelConstant(constant) => Some(constant),
            _ => None,
        }
    }

    pub(crate) fn method(&self) -> Option<&MethodDef> {
        match &self.item {
            BodyItem::Method(method, _) => Some(method),
            _ => None,
        }
    }

    fn method_mut(&mut self) -> Option<&mut MethodDef> {
        match &mut self.item {
            BodyItem::Method(method, _) => Some(method),
            _ => None,
        }
    }

    /// A method a pass made has no place a span could name.
    fn is_generated_method(&self) -> bool {
        self.method().is_some_and(|method| is_generated(method.name_span))
    }

    /// Takes a method out and leaves its place; false when no span names it, and the entry is to go.
    fn vacate(&mut self) -> Option<MethodDef> {
        let (span, step) = (self.method()?.name_span, self.step());
        match std::mem::replace(&mut self.item, BodyItem::Listed { span, step }) {
            BodyItem::Method(method, _) => Some(*method),
            _ => unreachable!("checked above"),
        }
    }

    /// The place a method left that no span names.
    fn is_vacated(&self) -> bool {
        matches!(self.item, BodyItem::Listed { span, .. } if is_generated(span))
    }

    pub fn include(&self) -> Option<&Include> {
        match &self.item {
            BodyItem::Include(include) => Some(include),
            _ => None,
        }
    }

    /// Only a position: the list holds no statement for it.
    fn is_position(&self) -> bool {
        matches!(self.item, BodyItem::Listed { .. } | BodyItem::Dropped { .. })
    }
}

impl ClassBody {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn statements(&self) -> &[BodyStatement] {
        &self.0
    }

    pub fn into_statements(self) -> Vec<BodyStatement> {
        self.0
    }

    /// After all that ran so far.
    pub fn push(&mut self, statement: BodyStatement) {
        self.0.push(statement);
    }

    pub fn extend(&mut self, statements: impl IntoIterator<Item = BodyStatement>) {
        self.0.extend(statements);
    }

    /// Puts each of `late` where its `at` says: after what ran there or before.
    pub fn insert(&mut self, late: impl IntoIterator<Item = BodyStatement>) {
        for statement in late {
            let index = self.0.iter().rposition(|s| s.at <= statement.at).map_or(0, |i| i + 1);
            self.0.insert(index, statement);
        }
    }

    /// Puts what calls ran in place of them: `ran` has it by the call's index
    /// in [`ClassBody::calls`]. Of a call that ran nothing, the place stays.
    pub fn replace_calls(&mut self, mut ran: HashMap<usize, Vec<BodyStatement>>) {
        let mut index = 0;
        for mut statement in std::mem::take(&mut self.0) {
            let Some(call) = statement.call().map(|call| call.span) else {
                self.0.push(statement);
                continue;
            };
            let run = ran.remove(&index);
            index += 1;
            match run {
                None => self.0.push(statement),
                Some(run) if run.is_empty() => {
                    statement.item = BodyItem::Dropped { span: call, step: statement.step() };
                    self.0.push(statement);
                }
                Some(run) => {
                    // A call a Concern's block made runs where the block does.
                    let there = statement.at;
                    self.0.extend(run.into_iter().map(|s| if there == call.start { s } else { BodyStatement { at: there, ..s } }));
                }
            }
        }
    }

    /// The class's own constants and methods and what a pass dropped, in run
    /// order: not what an `include` or a macro ran, nor the writes and calls.
    pub fn own_spans(&self) -> impl Iterator<Item = Span> {
        self.0
            .iter()
            .filter(|s| s.is_position() || s.constant().is_some() || s.method().is_some())
            .filter(|s| s.step().is_none() && s.at == s.span().start)
            .map(BodyStatement::span)
    }

    /// The class's methods, in run order.
    pub fn methods(&self) -> impl DoubleEndedIterator<Item = &MethodDef> + Clone {
        self.0.iter().filter_map(BodyStatement::method)
    }

    pub fn methods_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut MethodDef> {
        self.0.iter_mut().filter_map(BodyStatement::method_mut)
    }

    /// The body of each method, then the value of each constant.
    pub fn bodies_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        let (mut methods, mut constants) = (Vec::new(), Vec::new());
        for statement in &mut self.0 {
            match &mut statement.item {
                BodyItem::Method(method, _) => methods.push(&mut method.body),
                BodyItem::Constant((_, value)) | BodyItem::TopLevelConstant((_, value)) => constants.push(value),
                _ => {}
            }
        }
        methods.into_iter().chain(constants)
    }

    /// Takes in a method, in the place the list has for it. A written one with no place goes where its offset
    /// says, but never ahead of an earlier definition of its name, which it replaces. A generated one is after all
    /// that ran, and so is a copy of a method the class has (`extend self`): [`RunOrder::place`] finds the first
    /// by their span.
    ///
    /// Placing by offset keeps what `RunOrder::place` answered when methods had a list of their own. It goes with
    /// the other span matching (step 8 of #3156); a pass that knows where its method runs should list it there.
    pub fn add_method(&mut self, method: MethodDef) {
        let span = method.name_span;
        let written = !is_generated(span);
        // A copy takes no listed place, or it could get ahead of the copies of earlier `def`s.
        let copy = self.methods().any(|m| m.name_span == span && m.name == method.name);
        if written && !copy {
            let listed = |s: &BodyStatement| matches!(s.item, BodyItem::Listed { .. }) && s.span() == span;
            if let Some(mut i) = self.0.iter().position(listed) {
                // A generated one of its name that was added first (a Struct's reader) is what it replaces, so that goes
                // ahead of it.
                let replaced = |s: &BodyStatement| {
                    s.is_generated_method() && s.method().is_some_and(|m| m.name == method.name && m.receiver == method.receiver)
                };
                while let Some(after) = self.0[i..].iter().position(replaced) {
                    let earlier = self.0.remove(i + after);
                    self.0.insert(i, BodyStatement { at: self.0[i].at, ..earlier });
                    i += 1;
                }
                self.0[i].item = BodyItem::Method(Box::new(method), self.0[i].step());
                return;
            }
        }
        let (index, at) = if written && !self.methods().any(|m| m.name_span == span) {
            let by_offset = self.0.iter().rposition(|s| s.at < span.start).map_or(0, |i| i + 1);
            let replaced = self.0.iter().rposition(|s| {
                s.method().is_some_and(|m| m.name == method.name && m.receiver == method.receiver)
            });
            (by_offset.max(replaced.map_or(0, |i| i + 1)), span.start)
        } else {
            (self.0.len(), self.0.last().map_or(0, |s| s.at))
        };
        self.0.insert(index, BodyStatement { item: BodyItem::Method(Box::new(method), None), at });
    }

    pub fn add_methods(&mut self, methods: impl IntoIterator<Item = MethodDef>) {
        methods.into_iter().for_each(|method| self.add_method(method));
    }

    /// `methods`, ahead of the first statement `there` picks, which needs them
    /// as it runs; taken in as others are when it picks none.
    pub fn insert_methods(&mut self, methods: impl IntoIterator<Item = MethodDef>, there: impl Fn(&BodyStatement) -> bool) {
        let Some(index) = self.0.iter().position(there) else {
            return self.add_methods(methods);
        };
        let at = self.0[index].at;
        let methods = methods.into_iter().map(|method| BodyStatement { item: BodyItem::Method(Box::new(method), None), at });
        self.0.splice(index..index, methods);
    }

    /// Methods the class's own of the same name override, so none goes behind one of those. A generated one goes
    /// ahead of every method. A written one is placed as [`ClassBody::add_method`] places it, unless the class has
    /// its name: then it is ahead of that one.
    pub fn add_overridable_methods(&mut self, methods: impl IntoIterator<Item = MethodDef>) {
        let mut ahead = 0;
        for method in methods {
            let span = method.name_span;
            if !is_generated(span) {
                let same = |s: &BodyStatement| s.method().is_some_and(|m| m.name == method.name && m.receiver == method.receiver);
                match self.0.iter().position(same) {
                    Some(i) => self.0.insert(i, BodyStatement { item: BodyItem::Method(Box::new(method), None), at: self.0[i].at }),
                    None => self.add_method(method),
                }
                continue;
            }
            let first = self.0.iter().position(|s| s.method().is_some());
            let index = first.map_or(self.0.len(), |i| i + ahead);
            let at = index.checked_sub(1).map_or(0, |i| self.0[i].at);
            self.0.insert(index, BodyStatement { item: BodyItem::Method(Box::new(method), None), at });
            ahead += 1;
        }
    }

    /// Removes the methods `taken` picks, and gives them. Where each was written stays listed.
    pub fn extract_methods(&mut self, mut taken: impl FnMut(&mut MethodDef) -> bool) -> Vec<MethodDef> {
        let mut out = Vec::new();
        self.0.retain_mut(|statement| {
            if !statement.method_mut().is_some_and(&mut taken) {
                return true;
            }
            out.extend(statement.vacate());
            !statement.is_vacated()
        });
        out
    }

    /// The methods as a list to change: each goes back to a place a method had, in the list's new order.
    pub fn edit_methods<R>(&mut self, edit: impl FnOnce(&mut Vec<MethodDef>) -> R) -> R {
        let slots: Vec<usize> = (0..self.0.len()).filter(|&i| self.0[i].method().is_some()).collect();
        let mut methods: Vec<MethodDef> = slots.iter().filter_map(|&i| self.0[i].vacate()).collect();
        let result = edit(&mut methods);
        let mut methods = methods.into_iter();
        for &i in &slots {
            let Some(method) = methods.next() else { break };
            self.0[i].item = BodyItem::Method(Box::new(method), self.0[i].step());
        }
        self.0.retain(|s| !s.is_vacated());
        methods.for_each(|method| self.add_method(method));
        result
    }

    /// The class's constants, in run order.
    pub fn constants(&self) -> impl DoubleEndedIterator<Item = &(Symbol, Expr)> + Clone {
        self.0.iter().filter_map(BodyStatement::constant)
    }

    /// Those that are the class's own, and the top-level ones it only hosts.
    pub fn own_constants(&self) -> impl DoubleEndedIterator<Item = &(Symbol, Expr)> + Clone {
        self.0.iter().filter(|s| matches!(s.item, BodyItem::Constant(_))).filter_map(BodyStatement::constant)
    }

    pub fn hosted_constants(&self) -> impl DoubleEndedIterator<Item = &(Symbol, Expr)> + Clone {
        self.0.iter().filter(|s| matches!(s.item, BodyItem::TopLevelConstant(_))).filter_map(BodyStatement::constant)
    }

    pub fn constants_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut (Symbol, Expr)> {
        self.0.iter_mut().filter_map(|s| match &mut s.item {
            BodyItem::Constant(constant) | BodyItem::TopLevelConstant(constant) => Some(constant),
            _ => None,
        })
    }

    /// One more constant: in the place the list has for it, else ahead of the
    /// statement it is written in, which Ruby finishes last, else after all
    /// that ran. Of two written at one place, the later one added is behind.
    /// One no source wrote is ahead of the body, whose statements may read it,
    /// behind those already there.
    pub fn add_constant(&mut self, name: Symbol, value: Expr) {
        self.place_constant(BodyItem::Constant((name, value)));
    }

    fn place_constant(&mut self, item: BodyItem) {
        let (BodyItem::Constant((_, value)) | BodyItem::TopLevelConstant((_, value))) = &item else { return };
        let (span, step) = (value.span, value.cold().macro_step);
        if is_generated(span) {
            // Past the place of one a pass dropped, too.
            let made = |s: &&BodyStatement| (s.constant().is_some() || matches!(s.item, BodyItem::Dropped { .. })) && is_generated(s.span());
            let ahead = self.0.iter().take_while(made).count();
            return self.0.insert(ahead, BodyStatement { item, at: 0 });
        }
        if let Some(listed) = self.0.iter_mut().find(|s| matches!(s.item, BodyItem::Listed { .. }) && s.span() == span && s.step() == step) {
            listed.item = item;
            return;
        }
        if let Some(same) = self.0.iter().rposition(|s| s.span() == span && s.step() == step) {
            let at = self.0[same].at;
            return self.0.insert(same + 1, BodyStatement { item, at });
        }
        match self.find(span, step) {
            Some(around) => {
                let at = self.0[around].at;
                self.0.insert(around, BodyStatement { item, at });
            }
            // The walk of the file, not of the body, found it: above the class or below.
            None if matches!(item, BodyItem::TopLevelConstant(_)) => self.insert([BodyStatement { item, at: span.start }]),
            None => self.0.push(BodyStatement { item, at: step.map_or(span.start, |step| step.at.start) }),
        }
    }

    pub fn add_constants(&mut self, constants: impl IntoIterator<Item = (Symbol, Expr)>) {
        constants.into_iter().for_each(|(name, value)| self.add_constant(name, value));
    }

    /// The same for top-level constants the class is to host.
    pub fn host_constants(&mut self, constants: impl IntoIterator<Item = (Symbol, Expr)>) {
        constants.into_iter().for_each(|constant| self.place_constant(BodyItem::TopLevelConstant(constant)));
    }

    /// Every constant so far is a top-level one the class only hosts.
    pub fn host_all_constants(&mut self) {
        for statement in &mut self.0 {
            if let BodyItem::Constant(constant) = &statement.item {
                statement.item = BodyItem::TopLevelConstant(constant.clone());
            }
        }
    }

    /// A constant after all that ran, wherever it is written.
    pub fn push_constant(&mut self, name: Symbol, value: Expr) {
        let at = self.0.last().map_or(0, |s| s.at);
        self.0.push(BodyStatement { item: BodyItem::Constant((name, value)), at });
    }

    /// `constants`, ahead of all that ran.
    pub fn prepend_constants(&mut self, constants: impl IntoIterator<Item = (Symbol, Expr)>) {
        self.0.splice(0..0, constants.into_iter().map(|constant| BodyStatement { item: BodyItem::Constant(constant), at: 0 }));
    }

    /// Drops the constants `keep` refuses. Where each ran stays listed.
    pub fn retain_constants(&mut self, mut keep: impl FnMut(&(Symbol, Expr)) -> bool) {
        for statement in &mut self.0 {
            if statement.constant().is_some_and(|constant| !keep(constant)) {
                statement.item = BodyItem::Dropped { span: statement.span(), step: statement.step() };
            }
        }
    }

    /// The writes to the class's variables, in run order.
    pub fn variables(&self) -> impl DoubleEndedIterator<Item = &Expr> + Clone {
        self.0.iter().filter_map(BodyStatement::write)
    }

    pub fn variables_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        self.0.iter_mut().filter_map(|s| match &mut s.item {
            BodyItem::Variable(write) => Some(write),
            _ => None,
        })
    }

    /// The calls no other list takes, in run order.
    pub fn calls(&self) -> impl DoubleEndedIterator<Item = &Expr> + Clone {
        self.0.iter().filter_map(BodyStatement::call)
    }

    pub fn calls_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Expr> {
        self.0.iter_mut().filter_map(|s| match &mut s.item {
            BodyItem::Call(call) => Some(call),
            _ => None,
        })
    }

    /// The value of each constant, the writes and the calls, in run order,
    /// each with whether it is a write to a class variable.
    pub fn expressions(&self) -> impl Iterator<Item = (&Expr, bool)> {
        self.0.iter().filter_map(|s| match &s.item {
            BodyItem::Variable(write) => Some((write, true)),
            BodyItem::Call(expr) | BodyItem::Constant((_, expr)) | BodyItem::TopLevelConstant((_, expr)) => Some((expr, false)),
            _ => None,
        })
    }

    /// The writes and calls, in run order: what the list itself holds.
    pub fn held(&self) -> impl Iterator<Item = &Expr> {
        self.0.iter().filter_map(|s| match &s.item {
            BodyItem::Variable(expr) | BodyItem::Call(expr) => Some(expr),
            _ => None,
        })
    }

    pub fn held_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        self.0.iter_mut().filter_map(|s| match &mut s.item {
            BodyItem::Variable(expr) | BodyItem::Call(expr) => Some(expr),
            _ => None,
        })
    }

    /// Drops the calls `keep` refuses. Where each ran stays listed: what a
    /// pass makes of one, such as a write, is placed by it.
    pub fn retain_calls(&mut self, mut keep: impl FnMut(&Expr) -> bool) {
        self.retain_calls_mut(|call| keep(call));
    }

    /// The same, for what also changes a call it keeps.
    pub fn retain_calls_mut(&mut self, mut keep: impl FnMut(&mut Expr) -> bool) {
        for statement in &mut self.0 {
            if let BodyItem::Call(call) = &mut statement.item
                && !keep(call)
            {
                statement.item = BodyItem::Dropped { span: statement.span(), step: statement.step() };
            }
        }
    }

    /// Drops the calls at `indices` of [`ClassBody::calls`].
    pub fn remove_calls(&mut self, indices: &[usize]) {
        let mut index = 0;
        self.retain_calls(|_| {
            index += 1;
            !indices.contains(&(index - 1))
        });
    }

    /// Takes in a call the walk of a body has listed, in the place the list
    /// has for it.
    fn take_call(&mut self, call: Expr) {
        let (span, step) = (call.span, call.cold().macro_step);
        match self.0.iter_mut().find(|s| s.is_position() && s.span() == span && s.step() == step) {
            Some(listed) => listed.item = BodyItem::Call(call),
            None => self.add_call(call),
        }
    }

    /// A call a pass makes: after the statement it is written in or came
    /// from, else after all that ran.
    pub fn add_call(&mut self, call: Expr) {
        let (span, step) = (call.span, call.cold().macro_step);
        if span.is_synthetic() {
            let at = self.0.last().map_or(0, |s| s.at);
            return self.0.push(BodyStatement { item: BodyItem::Call(call), at });
        }
        let near = self.0.iter().enumerate().filter(|(_, s)| s.step() == step && s.span().contains(span));
        match near.min_by_key(|(i, s)| (s.span().end - s.span().start, std::cmp::Reverse(*i))).map(|(i, _)| i) {
            Some(i) => {
                let at = self.0[i].at;
                self.0.insert(i + 1, BodyStatement { item: BodyItem::Call(call), at });
            }
            None => {
                let at = step.map_or(span.start, |step| step.at.start);
                self.0.push(BodyStatement { item: BodyItem::Call(call), at });
            }
        }
    }

    /// Takes in the calls the walk of a body has listed, each in the place
    /// the list has for it.
    pub fn take_calls(&mut self, calls: impl IntoIterator<Item = Expr>) {
        calls.into_iter().for_each(|call| self.take_call(call));
    }

    /// Takes in the lists of a walk, in this order: all a `class_eval` loop's
    /// string runs has the loop's span, and its constants stand ahead of its
    /// includes there, and those ahead of its calls, whichever it wrote first.
    pub fn take_walked(
        &mut self,
        constants: impl IntoIterator<Item = (Symbol, Expr)>,
        includes: impl IntoIterator<Item = Include>,
        calls: impl IntoIterator<Item = Expr>,
    ) {
        self.add_constants(constants);
        self.take_includes(includes);
        self.take_calls(calls);
    }

    /// `calls`, ahead of the call at `index` of [`ClassBody::calls`] and
    /// where it runs, or after all that ran when there is none.
    pub fn insert_calls(&mut self, index: usize, calls: impl IntoIterator<Item = Expr>) {
        let found = self.0.iter().enumerate().filter(|(_, s)| s.call().is_some()).nth(index).map(|(i, _)| i);
        let position = found.unwrap_or(self.0.len());
        let at = self.0.get(position).or(self.0.last()).map_or(0, |s| s.at);
        self.0.splice(position..position, calls.into_iter().map(|call| BodyStatement { item: BodyItem::Call(call), at }));
    }

    /// A list of calls alone, for a class a pass makes.
    pub fn of_calls(calls: impl IntoIterator<Item = Expr>) -> Self {
        ClassBody(calls.into_iter().map(|call| BodyStatement { at: call.span.start, item: BodyItem::Call(call) }).collect())
    }

    /// The modules the class includes, in run order. What it inherits reads off
    /// it: a later one is nearer, and one already there stays where it is.
    pub fn includes(&self) -> impl DoubleEndedIterator<Item = &Include> + Clone {
        self.0.iter().filter_map(BodyStatement::include)
    }

    pub fn includes_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Include> {
        self.0.iter_mut().filter_map(|s| match &mut s.item {
            BodyItem::Include(include) => Some(include),
            _ => None,
        })
    }

    /// Where in the list the include at `index` of [`ClassBody::includes`] is.
    fn include_position(&self, index: usize) -> Option<usize> {
        self.0.iter().enumerate().filter(|(_, s)| s.include().is_some()).nth(index).map(|(i, _)| i)
    }

    /// Takes in the includes the walk of a body has listed, each in the place
    /// the list has for it. One it has none for is after the includes ahead of
    /// it, by its own offset where a source wrote it.
    pub fn take_includes(&mut self, includes: impl IntoIterator<Item = Include>) {
        let mut from = 0;
        for include in includes {
            let span = include.span;
            let listed = |s: &BodyStatement| matches!(s.item, BodyItem::Listed { step: None, .. }) && s.span() == span;
            let found = self.0[from..].iter().position(listed).filter(|_| !span.is_synthetic());
            let position = match found {
                Some(i) => {
                    self.0[from + i].item = BodyItem::Include(include);
                    from + i
                }
                None if span.is_synthetic() => {
                    let at = from.checked_sub(1).map_or(0, |i| self.0[i].at);
                    self.0.insert(from, BodyStatement { item: BodyItem::Include(include), at });
                    from
                }
                None => self.place_include(from, include),
            };
            from = position + 1;
        }
    }

    /// `include` by its own offset, but no earlier than `from`.
    fn place_include(&mut self, from: usize, include: Include) -> usize {
        let at = include.span.start;
        let position = self.0.iter().rposition(|s| s.at <= at).map_or(0, |i| i + 1).max(from);
        self.0.insert(position, BodyStatement { item: BodyItem::Include(include), at });
        position
    }

    /// One more include, after those there are: where it is written, or after
    /// all that ran when no source wrote it.
    pub fn add_include(&mut self, include: Include) {
        let last = self.0.iter().rposition(|s| s.include().is_some());
        if !include.span.is_synthetic() {
            self.place_include(last.map_or(0, |i| i + 1), include);
            return;
        }
        let position = last.map_or(self.0.len(), |i| i + 1);
        let at = position.checked_sub(1).map_or(0, |i| self.0[i].at);
        self.0.insert(position, BodyStatement { item: BodyItem::Include(include), at });
    }

    /// `include` at `index` of [`ClassBody::includes`]: right behind the one
    /// ahead of it, which ran it, or ahead of them all.
    pub fn insert_include(&mut self, index: usize, include: Include) {
        let (position, at) = match index.checked_sub(1).and_then(|ahead| self.include_position(ahead)) {
            Some(i) if self.0[i].at == self.0[i].span().start => (i + 1, self.0[i].span().end),
            Some(i) => (i + 1, self.0[i].at),
            None => {
                let first = self.include_position(0).unwrap_or(0);
                (first, first.checked_sub(1).map_or(0, |i| self.0[i].at))
            }
        };
        self.0.insert(position, BodyStatement { item: BodyItem::Include(include), at });
    }

    /// Puts what `by` has for each include, by its index, in its place.
    pub fn replace_includes(&mut self, by: Vec<Vec<Include>>) {
        let mut by = by.into_iter();
        for BodyStatement { item, at } in std::mem::take(&mut self.0) {
            match item {
                BodyItem::Include(_) => {
                    let these = by.next().into_iter().flatten();
                    self.0.extend(these.map(|include| BodyStatement { item: BodyItem::Include(include), at }));
                }
                item => self.0.push(BodyStatement { item, at }),
            }
        }
    }

    /// Drops the includes `keep` refuses. Where each was written stays listed.
    pub fn retain_includes(&mut self, mut keep: impl FnMut(&Include) -> bool) {
        self.0.retain_mut(|statement| {
            let BodyItem::Include(include) = &statement.item else { return true };
            if keep(include) {
                return true;
            }
            let span = include.span;
            statement.item = BodyItem::Dropped { span, step: None };
            !span.is_synthetic()
        });
    }

    /// A list of constants alone, for a class a pass makes.
    pub fn of_constants(constants: impl IntoIterator<Item = (Symbol, Expr)>) -> Self {
        let mut body = ClassBody::default();
        constants.into_iter().for_each(|(name, value)| body.push_constant(name, value));
        body
    }

    /// A list of includes alone, for a class a pass makes.
    pub fn of_includes(includes: impl IntoIterator<Item = Include>) -> Self {
        let mut body = ClassBody::default();
        body.take_includes(includes);
        body
    }

    pub fn has_variables(&self) -> bool {
        self.variables().next().is_some()
    }

    pub fn retain_variables(&mut self, mut keep: impl FnMut(&Expr) -> bool) {
        self.0.retain(|s| s.write().is_none_or(&mut keep));
    }

    /// Takes in a write, in the place the list has for it: that of the
    /// statement it is or came from, else after all that ran. A generated one
    /// is ahead of the body.
    pub fn take(&mut self, write: Expr) {
        let step = write.cold().macro_step;
        if write.span.is_synthetic() {
            return self.insert([BodyStatement { item: BodyItem::Variable(write), at: 0 }]);
        }
        // The last of the closest, so that writes one span made keep their order.
        let near = self.0.iter().enumerate().filter(|(_, s)| s.step() == step && s.span().contains(write.span));
        match near.min_by_key(|(i, s)| (s.span().end - s.span().start, std::cmp::Reverse(*i))).map(|(i, _)| i) {
            Some(i) if self.0[i].span() == write.span && self.0[i].is_position() => {
                self.0[i].item = BodyItem::Variable(write);
            }
            Some(i) => {
                let at = self.0[i].at;
                self.0.insert(i + 1, BodyStatement { item: BodyItem::Variable(write), at });
            }
            None => {
                let at = step.map_or(write.span.start, |step| step.at.start);
                self.0.push(BodyStatement { item: BodyItem::Variable(write), at });
            }
        }
    }

    /// Writes that run ahead of the body.
    pub fn start_with(&mut self, writes: impl IntoIterator<Item = Expr>) {
        self.0.splice(0..0, writes.into_iter().map(|write| BodyStatement { item: BodyItem::Variable(write), at: 0 }));
    }

    /// The statement that is, or most closely holds, `span`.
    fn find(&self, span: Span, step: Option<MacroStep>) -> Option<usize> {
        let near = self.0.iter().enumerate().filter(|(_, s)| s.step() == step && !s.is_generated_method() && s.span().contains(span));
        near.min_by_key(|(_, s)| s.span().end - s.span().start).map(|(i, _)| i)
    }
}

/// Whether a pass made it: no source file has the span.
fn is_generated(span: Span) -> bool {
    span.is_synthetic() || span.file == FileId(0)
}

/// The expression the list knows a statement by: a constant is its value.
fn statement_of(expr: &Expr) -> &Expr {
    match &*expr.node {
        ExprNode::Assign { target: LValue::Const { .. }, value } => value,
        _ => expr,
    }
}

/// The constant a statement of a body writes.
pub fn constant_of(expr: &Expr) -> Option<(Symbol, Expr)> {
    match &*expr.node {
        ExprNode::Assign { target: LValue::Const { path }, value } => match path.as_slice() {
            [name] => Some((name.clone(), value.clone())),
            _ => None,
        },
        _ => None,
    }
}

/// What ran on a model: its body, which is in run order already. What a
/// Concern's block or a macro gave it stands after the `include` or call.
pub fn of_model(model: &Model) -> ClassBody {
    use crate::ingest::library_class::{mattr_nil_seed, mattr_seed};
    let mut at = 0;
    let mut ran = ClassBody::default();
    for item in &model.body {
        let listed = |span: Span, step: Option<MacroStep>| BodyItem::Listed { span, step };
        let item = match item {
            ModelBodyItem::Method { method, .. } => listed(method.name_span, None),
            ModelBodyItem::Unknown { expr, .. } if crate::lower::model_to_library::writes_class_ivar(expr) => {
                BodyItem::Variable(expr.clone())
            }
            ModelBodyItem::Unknown { expr, .. } if let Some(constant) = constant_of(expr) => BodyItem::Constant(constant),
            ModelBodyItem::Unknown { expr, .. } => {
                let statement = statement_of(expr);
                listed(statement.span, statement.cold().macro_step)
            }
            _ => listed(item.span(), None),
        };
        let statement = BodyStatement { item, at };
        let own = statement.step().map_or(statement.span(), |step| step.at);
        if own.is_synthetic() && statement.write().is_none() && statement.constant().is_none() {
            continue;
        }
        // One written above where the body has come to is what an `include` or a call ran there.
        if own.file == model.span.file {
            at = at.max(own.start);
        }
        ran.push(BodyStatement { at, ..statement });
    }
    // `mattr_*` defaults are kept beside the body.
    ran.insert(model.class_attr_defaults.iter().map(|(name, value)| {
        let own = value.cold().macro_step.map_or(value.span, |step| step.at);
        let seed = match &*value.node {
            ExprNode::Lit { value: Literal::Nil } => mattr_nil_seed(name),
            _ => mattr_seed(name, value.clone()),
        };
        let at = if own.file == model.span.file { own.start } else { 0 };
        BodyStatement { item: BodyItem::Variable(seed), at }
    }));
    ran
}

/// A class's list, as what orders the class reads it.
#[derive(Clone, Copy, Debug)]
pub struct RunOrder<'a> {
    /// The file of a model's own statements. What another file wrote, and no
    /// block ran, is ahead of them.
    pub file: Option<FileId>,
    pub body: &'a ClassBody,
}

/// Where an item of a class body runs. Compares within one class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BodyPlace {
    index: usize,
    /// Whether the list has it; if not, it is ahead of the statement at `index`.
    listed: bool,
    /// Its own start, among those of one `index`.
    start: u32,
}

impl<'a> RunOrder<'a> {
    /// The writes to the class's variables, each where it runs.
    pub fn variables(&self) -> impl Iterator<Item = (BodyPlace, &'a Expr)> + use<'a> {
        self.body.0.iter().enumerate().filter_map(|(index, s)| {
            let write = s.write()?;
            Some((BodyPlace { index, listed: true, start: write.span.start }, write))
        })
    }

    /// The calls the class body makes, each where it runs.
    pub fn calls(&self) -> impl Iterator<Item = (BodyPlace, &'a Expr)> + use<'a> {
        self.body.0.iter().enumerate().filter_map(|(index, s)| {
            let call = s.call()?;
            Some((BodyPlace { index, listed: true, start: call.span.start }, call))
        })
    }

    /// The class's constants, each where it runs.
    pub fn constants(&self) -> impl Iterator<Item = (BodyPlace, &'a (Symbol, Expr))> + use<'a> {
        self.body.0.iter().enumerate().filter_map(|(index, s)| {
            let constant = s.constant()?;
            Some((BodyPlace { index, listed: true, start: constant.1.span.start }, constant))
        })
    }

    /// Where a macro's call defined `method`, an entry of this list; none for
    /// one no macro did. By the entry: a macro's methods can share a span, and
    /// another file may have written it.
    pub fn place_in_macro(&self, method: &MethodDef) -> Option<BodyPlace> {
        let entry = |s: &BodyStatement| match &s.item {
            BodyItem::Method(m, Some(_)) => std::ptr::eq(&**m, method),
            _ => false,
        };
        let index = self.body.0.iter().position(entry)?;
        Some(BodyPlace { index, listed: true, start: method.name_span.start })
    }

    /// Where the class defines `method`, an entry of this list. By the entry
    /// too when a write has its span: one declaration made both, the writes first.
    pub fn place_of_method(&self, method: &MethodDef) -> BodyPlace {
        self.place_in_macro(method).unwrap_or_else(|| {
            let place = self.place(method.name_span);
            let statements = &self.body.0;
            if !place.listed || statements[place.index].write().is_none_or(|write| write.span != method.name_span) {
                return place;
            }
            let entry = statements.iter().position(|s| s.method().is_some_and(|m| std::ptr::eq(m, method)));
            entry.map_or(place, |index| BodyPlace { index, ..place })
        })
    }

    /// Where the item `span` names runs.
    pub fn place(&self, span: Span) -> BodyPlace {
        self.find(span, None).unwrap_or_else(|| {
            let foreign = self.file.is_some_and(|file| span.file != file);
            self.place_at(if foreign { 0 } else { span.start })
        })
    }

    /// Where the `include` at `offset` runs; with none there, after the
    /// statements ahead of it. Not any statement there: the methods a hook
    /// makes have the span of the `include` that runs it.
    pub fn place_at(&self, offset: u32) -> BodyPlace {
        let statements = &self.body.0;
        let own = statements.iter().position(|s| s.at == offset && s.include().is_some_and(|include| include.span.start == offset));
        let index = own.unwrap_or_else(|| statements.iter().rposition(|s| s.at < offset).map_or(0, |i| i + 1));
        BodyPlace { index, listed: own.is_some(), start: offset }
    }

    fn find(&self, span: Span, step: Option<MacroStep>) -> Option<BodyPlace> {
        self.body.find(span, step).map(|index| BodyPlace { index, listed: true, start: span.start })
    }
}

#[cfg(test)]
mod tests {
    use crate::dialect::LibraryClass;

    fn class(source: &str) -> LibraryClass {
        crate::ingest::ingest_library_classes(source.as_bytes(), "a.rb").unwrap().remove(0)
    }

    fn names(lc: &LibraryClass) -> Vec<&str> {
        lc.methods().map(|m| m.name.as_str()).collect()
    }

    const THREE: &str = "class A\n  def a = 1\n  def b = 2\n  def c = 3\nend\n";

    #[test]
    fn a_method_taken_out_goes_back_to_its_place() {
        let mut lc = class(THREE);
        let b = lc.extract_methods(|m| m.name.as_str() == "b").remove(0);
        assert_eq!(names(&lc), ["a", "c"]);
        lc.add_method(b);
        assert_eq!(names(&lc), ["a", "b", "c"]);
    }

    #[test]
    fn a_def_follows_the_generated_method_it_replaces() {
        let mut lc = class(THREE);
        let b = lc.extract_methods(|m| m.name.as_str() == "b").remove(0);
        lc.add_method(crate::dialect::MethodDef { name_span: crate::span::Span::synthetic(), ..b.clone() });
        lc.add_method(b.clone());
        assert_eq!(names(&lc), ["a", "b", "b", "c"]);
        assert_eq!(lc.method_at(2).name_span, b.name_span);
    }

    #[test]
    fn a_method_with_no_place_goes_by_its_offset() {
        let mut lc = class(THREE);
        let b = lc.extract_methods(|m| m.name.as_str() == "b").remove(0);
        // Another class of the same file has no place listed for it.
        let mut other = class("class A\n  def a = 1\n\n\n\n\n  def c = 3\nend\n");
        other.add_method(b);
        assert_eq!(names(&other), ["a", "b", "c"]);
    }

    #[test]
    fn a_second_method_of_one_def_is_appended() {
        let mut lc = class(THREE);
        let copy = lc.method_at(0).clone();
        lc.add_method(copy);
        assert_eq!(names(&lc), ["a", "b", "c", "a"]);
    }

    #[test]
    fn a_copy_takes_no_listed_place() {
        let mut lc = class(THREE);
        let original = lc.method_at(0).clone();
        lc.ran.insert([super::BodyStatement::own(original.name_span)]);
        lc.add_method(original);
        assert_eq!(names(&lc), ["a", "b", "c", "a"]);
    }

    #[test]
    fn a_method_can_go_ahead_of_an_empty_body() {
        let mut lc = class("class A\nend\n");
        let a = class(THREE).method_at(0).clone();
        lc.ran.insert_methods([a], |_| true);
        assert_eq!(names(&lc), ["a"]);
    }

    #[test]
    fn methods_go_ahead_of_the_statement_that_needs_them() {
        let mut lc = class("class A\n  def a = 1\n  include M\n  def b = 2\nend\n");
        let made = |name: &str| crate::dialect::MethodDef { name: name.into(), ..lc.method_at(1).clone() };
        let (x, y) = (made("x"), made("y"));
        lc.ran.insert_methods([x, y], |s| s.include().is_some());
        assert_eq!(names(&lc), ["a", "x", "y", "b"]);
        let include = lc.ran.statements().iter().position(|s| s.include().is_some());
        assert_eq!(include, Some(3));
    }

    #[test]
    fn a_generated_method_prepended_is_ahead_of_all_and_one_appended_behind() {
        let mut lc = class(THREE);
        let made = |name: &str, from: &LibraryClass| {
            let mut method = from.method_at(0).clone();
            method.name = name.into();
            method.name_span = crate::span::Span::synthetic();
            method
        };
        let (first, second, last) = (made("x", &lc), made("y", &lc), made("z", &lc));
        lc.add_overridable_methods([first, second]);
        lc.add_method(last);
        assert_eq!(names(&lc), ["x", "y", "a", "b", "c", "z"]);
    }

    #[test]
    fn a_written_method_prepended_stays_ahead_of_the_one_that_replaces_it() {
        let mut lc = class(THREE);
        let mut accessor = lc.method_at(0).clone();
        accessor.name_span.start = 1000;
        lc.add_overridable_methods([accessor]);
        assert_eq!(names(&lc), ["a", "a", "b", "c"]);
        assert_eq!(lc.method_at(0).name_span.start, 1000);
    }

    #[test]
    fn edited_methods_take_the_places_in_their_new_order() {
        let mut lc = class(THREE);
        lc.edit_methods(|methods| methods.reverse());
        assert_eq!(names(&lc), ["c", "b", "a"]);
        lc.edit_methods(|methods| methods.truncate(1));
        assert_eq!(names(&lc), ["c"]);
    }
}
