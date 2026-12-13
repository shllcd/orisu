use crate::Tailwind;
use orisu_canonical::{CanonicalizeOptions, OwnedCompiler as GenericOwnedCompiler};
use orisu_compiler::compiler::{CompileError, Compiler, LoadStylesheet};
use orisu_compiler::extension::Extension;

/// A Tailwind compiler together with the arena it lives in, and a canonicalizer created on first use.
pub struct OwnedCompiler(GenericOwnedCompiler);

impl OwnedCompiler {
    /// `polyfills` defaults to all of them.
    pub fn compile(
        css: &str,
        base: &str,
        polyfills: Option<u8>,
        load_stylesheet: Option<Box<LoadStylesheet<'_>>>,
    ) -> Result<Self, CompileError> {
        Self::compile_with_extension(css, base, polyfills, load_stylesheet, &Tailwind)
    }

    /// Like [`OwnedCompiler::compile`], built from the given preset instead of Tailwind's.
    pub fn compile_with_extension(
        css: &str,
        base: &str,
        polyfills: Option<u8>,
        load_stylesheet: Option<Box<LoadStylesheet<'_>>>,
        extension: &'static (dyn for<'a> Extension<'a> + Sync),
    ) -> Result<Self, CompileError> {
        GenericOwnedCompiler::compile_with_extension(css, base, polyfills, load_stylesheet, extension).map(Self)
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
