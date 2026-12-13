use crate::UnoCss;
use orisu_canonical::{CanonicalizeOptions, OwnedCompiler as GenericOwnedCompiler};
use orisu_compiler::compiler::{CompileError, Compiler, LoadStylesheet};

/// An UnoCSS compiler together with the arena it lives in, and a canonicalizer created on first use.
pub struct OwnedCompiler(GenericOwnedCompiler);

impl OwnedCompiler {
    /// `polyfills` defaults to all of them.
    pub fn compile(
        css: &str,
        base: &str,
        polyfills: Option<u8>,
        load_stylesheet: Option<Box<LoadStylesheet<'_>>>,
    ) -> Result<Self, CompileError> {
        GenericOwnedCompiler::compile_with_extension(css, base, polyfills, load_stylesheet, &UnoCss).map(Self)
    }

    pub fn with<R>(&self, f: impl for<'a> FnOnce(&Compiler<'a>) -> R) -> R {
        self.0.with(f)
    }

    pub fn with_mut<R>(&mut self, f: impl for<'a> FnOnce(&mut Compiler<'a>) -> R) -> R {
        self.0.with_mut(f)
    }

    pub fn canonicalize(&mut self, candidates: &[&str], options: &CanonicalizeOptions) -> Vec<String> {
        self.0.canonicalize(candidates, options)
    }

    /// Bytes the arena holds, which only grow as candidates are compiled.
    pub fn allocated_bytes(&self) -> usize {
        self.0.allocated_bytes()
    }
}
