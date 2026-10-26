#![allow(dead_code)]

use di::{inject, injectable, lazy::Lazy, Ref};
use std::marker::PhantomData;

// demonstrates using a user-defined alias for Ref<T>
pub type ServiceRef<T> = Ref<T>;

pub struct Bar;

// make Bar injectable as Bar
// note: type can be omitted
#[injectable]
impl Bar {
    // 'new' function used by convention
    pub fn new() -> Self {
        Self {}
    }

    pub fn echo(&self) -> &str {
        "Success!"
    }
}

pub struct Foo {
    bar: ServiceRef<Bar>,
}

// make Foo injectable as Foo
// note: type explicitly specified
#[injectable(Foo)]
impl Foo {
    // identifies injection call site different from 'new'
    #[inject]
    pub fn create(bar: ServiceRef<Bar>) -> Self {
        Self { bar }
    }

    pub fn echo(&self) -> &str {
        self.bar.echo()
    }
}

pub struct GenericBar<T: Default + Send + Sync> {
    _phantom: PhantomData<T>,
}

#[injectable]
impl<T: Default + Send + Sync + 'static> GenericBar<T> {
    pub fn new() -> Self {
        Self { _phantom: PhantomData }
    }

    pub fn echo(&self) -> T {
        T::default()
    }
}

pub struct GenericFoo<T>
where
    T: Default + Send + Sync + 'static,
{
    bar: Ref<GenericBar<T>>,
}

#[injectable]
impl<T> GenericFoo<T>
where
    T: Default + Send + Sync + 'static,
{
    pub fn new(bar: Ref<GenericBar<T>>) -> Self {
        Self { bar }
    }

    pub fn echo(&self) -> T {
        self.bar.echo()
    }
}

pub struct LazyFoo {
    bar: Lazy<Ref<Bar>>,
}

#[injectable]
impl LazyFoo {
    pub fn new(bar: Lazy<Ref<Bar>>) -> Self {
        Self { bar }
    }

    pub fn echo(&self) -> &str {
        self.bar.value().echo()
    }
}

#[injectable]
pub struct UnitStruct;

impl UnitStruct {
    pub fn echo(&self) -> &str {
        "Hello world!"
    }
}

#[injectable]
pub struct NormalStruct {
    pub unit: Ref<UnitStruct>,
    pub lazy: Lazy<Ref<Bar>>,
    pub count: usize,
}

#[injectable]
pub struct Record(pub Ref<UnitStruct>, pub Lazy<Ref<Bar>>, pub usize);

// invalid: the same type cannot be resolved more than once at the same call site
#[injectable]
pub struct DuplicateStruct {
    pub unit: Ref<UnitStruct>,
    pub lazy: Lazy<Ref<UnitStruct>>,
}

pub struct UnqualifiedConditional(Ref<Bar>);

#[cfg_attr(test, injectable)]
impl UnqualifiedConditional {
    #[cfg_attr(test, inject)]
    fn _inject(bar: Ref<Bar>) -> Self {
        Self(bar)
    }
}

pub struct QualifiedConditional(Ref<Bar>);

#[cfg_attr(test, di::injectable)]
impl QualifiedConditional {
    #[cfg_attr(test, di::inject)]
    fn _inject(bar: Ref<Bar>) -> Self {
        Self(bar)
    }
}
