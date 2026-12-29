//! Bindings own their values. A write to a shared object never writes back
//! into the binding or container from which the reference was obtained.
use super::*;

impl Checker<'_> {
    pub(super) fn check_assignment(&self, target: &Expr) -> Result<()> {
        match &target.node {
            Node::Local(LocalId::Mutable(_)) => Ok(()),
            Node::Field { owner, name, .. }
                if self.module.types[&self.module.symbols[*owner]]
                    .field(&self.module.symbols[*name])
                    .is_some_and(|f| f.mutable) =>
            {
                Ok(())
            }
            Node::Call {
                target: Target::Index(pair),
                receiver: Some(base),
                ..
            } => self.check_mutation(
                &self.pool.borrow().nodes[*base],
                self.module.function(&pair.set),
            ),
            _ => Err(target
                .span
                .error("cannot modify an immutable binding or read-only property")),
        }
    }

    pub(crate) fn check_mutation(&self, receiver: &Expr, method: &Function) -> Result<()> {
        if method.meta.intrinsic.is_some_and(Intrinsic::writes)
            && let Node::Local(id) = receiver.node
            && self.traversing.contains(&id)
        {
            return Err(receiver
                .span
                .error("cannot mutate a collection during traversal; iterate over a snapshot"));
        }
        Ok(())
    }
}
