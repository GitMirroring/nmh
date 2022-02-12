//! Support for recovering from errors.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! We use methods consuming the `self` parameter for safety, but we want to
//! recover from some errors.  Such methods can return
//! `Result<(Data, T), RecoverableError<T>>`.

pub struct RecoverableError<T: std::fmt::Debug, E: 'static + std::error::Error> {
    recoverable: Option<T>,
    source: Box<E>,
}

impl<T: std::fmt::Debug, E: 'static + std::error::Error> RecoverableError<T, E> {
    /// Return an `Error` wrapping `source` and holding `recoverable`, which may be [RecoverableError::recover]ed.
    pub fn recoverable(source: E, recoverable: T) -> Self {
        Self {
            recoverable: Some(recoverable),
            source: Box::new(source),
        }
    }

    /// Return an `Error` wrapping `source` from which nothing may be [RecoverableError::recover]ed.
    pub fn unrecoverable(source: E) -> Self {
        Self {
            recoverable: None,
            source: Box::new(source),
        }
    }

    /// Return a tuple of the `(recovered, source)` parameters of [RecoverableError::recoverable] or
    /// the `source` parameter of [RecoverableError::unrecoverable].  Callers who must return their
    /// own [RecoverableError] may benefit from [RecoverMapper].
    pub fn recover(self) -> Result<(T, E), E> {
        match self.recoverable {
            None => Err(*self.source),
            Some(recovered) => Ok((recovered, *self.source)),
        }
    }
}

impl<T: std::fmt::Debug, E: 'static + std::error::Error> std::fmt::Debug
    for RecoverableError<T, E>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}recoverable:  {:?}",
            if self.recoverable.is_none() { "un" } else { "" },
            self.source
        )
    }
}

impl<T: std::fmt::Debug, E: 'static + std::error::Error> std::fmt::Display
    for RecoverableError<T, E>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.source.fmt(f)
    }
}

impl<T: std::fmt::Debug, E: 'static + std::error::Error> std::error::Error
    for RecoverableError<T, E>
{
    fn source(&self) -> Option<&(dyn 'static + std::error::Error)> {
        Some(self.source.as_ref())
    }
}

/// Helps consumers of [RecoverableError] of one recovered type map to their own recovered type.
///
/// Only good for one use.
/// Either [RecoverMapper::map] or [RecoverMapper::ok] may be called, and only once.
///
/// ```
/// rm = RecoverMapper::new(&|foo, foo_holder| foo_holder.rebuild(foo), foo_holder);
/// // on error, map RecoverableError<Foo, E> to RecoverableError<FooHolder, E>
/// foo.fallible().map_err(|e| rm.map(e))?;
/// // success case
/// foo_holder = rm.ok();
/// ```
pub struct RecoverMapper<'a, From, To, Context>
where
    From: std::fmt::Debug,
    To: std::fmt::Debug,
{
    context: Option<Context>,
    mapper: &'a dyn Fn(From, Context) -> To,
    _p1: std::marker::PhantomData<From>,
    _p2: std::marker::PhantomData<To>,
}

impl<'a, From, To, Context> RecoverMapper<'a, From, To, Context>
where
    From: std::fmt::Debug,
    To: std::fmt::Debug,
{
    /// Create a `RecoverMapper` whose [RecoverMapper::map] method calls `mapper(e, context)` where
    /// `e` is the parameter to [RecoverMapper::map] and `context` is the parameter here.
    pub fn new(mapper: &'a dyn Fn(From, Context) -> To, context: Context) -> Self {
        Self {
            context: Some(context),
            mapper,
            _p1: std::marker::PhantomData,
            _p2: std::marker::PhantomData,
        }
    }

    /// Map one RecoverableError to another using `mapper` supplied to [RecoverMapper::new].
    /// Panic if called twice, or after a call to [RecoverMapper::ok].
    pub fn map<E: 'static + std::error::Error>(
        &mut self,
        from: RecoverableError<From, E>,
    ) -> RecoverableError<To, E> {
        match from.recoverable {
            None => RecoverableError::unrecoverable(*from.source),
            Some(recovered) => RecoverableError::recoverable(
                *from.source,
                (self.mapper)(recovered, self.context.take().expect("RecoverMapper reuse")),
            ),
        }
    }

    /// Take back the `context` passed to [RecoverMapper::new].
    /// Panic if called twice, or after a call to [RecoverMapper::map].
    pub fn ok(self) -> Context {
        self.context.expect("RecoverMapper::ok called after error")
    }
}
