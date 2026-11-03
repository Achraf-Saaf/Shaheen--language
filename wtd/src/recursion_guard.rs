/// Reusable recursion-depth guard that prevents stack overflow.
/// Decrements automatically on drop (RAII), safe even on early returns.
/// Uses Rc<Cell<usize>> so that DepthScope does NOT borrow the parent,
/// avoiding borrow-checker conflicts with &mut self method calls.
use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct RecursionError {
    pub stage: &'static str,
    pub limit: usize,
}

impl fmt::Display for RecursionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Maximum recursion depth exceeded while {} (limit: {})",
            self.stage, self.limit
        )
    }
}

pub struct RecursionGuard {
    depth: Rc<Cell<usize>>,
    max_depth: usize,
}

impl RecursionGuard {
    pub fn new(max_depth: usize) -> Self {
        Self {
            depth: Rc::new(Cell::new(0)),
            max_depth,
        }
    }

    /// Enter a recursive call. Returns a scope guard on success.
    pub fn enter(&self, stage: &'static str) -> Result<DepthScope, RecursionError> {
        let next = self.depth.get() + 1;
        if next > self.max_depth {
            return Err(RecursionError {
                stage,
                limit: self.max_depth,
            });
        }
        self.depth.set(next);
        Ok(DepthScope {
            depth: Rc::clone(&self.depth),
        })
    }

    pub fn depth(&self) -> usize {
        self.depth.get()
    }

    pub fn max_depth(&self) -> usize {
        self.max_depth
    }
}

/// RAII guard that decrements depth on drop.
/// Owns its own Rc handle so it does NOT borrow the RecursionGuard.
pub struct DepthScope {
    depth: Rc<Cell<usize>>,
}

impl Drop for DepthScope {
    fn drop(&mut self) {
        self.depth.set(self.depth.get().saturating_sub(1));
    }
}
