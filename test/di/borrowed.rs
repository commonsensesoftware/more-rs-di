// this file tests code generation for #[injectable] using borrowed dependencies. a borrowed dependency is only valid
// for the duration of the injected function

use di::{injectable, Injectable, ServiceCollection, ServiceProvider};

#[cfg_attr(feature = "async", maybe_impl::traits(Send, Sync))]
pub trait Counter {
    fn value(&self) -> usize;
    fn increment(&mut self);
}

#[injectable(Counter)]
#[derive(Default)]
pub struct CounterImpl(usize);

impl Counter for CounterImpl {
    fn value(&self) -> usize {
        self.0
    }

    fn increment(&mut self) {
        self.0 += 1;
    }
}

#[injectable]
#[derive(Clone, Default)]
pub struct Seed(usize);

pub struct BorrowedStruct(usize);

#[injectable]
impl BorrowedStruct {
    fn new(seed: &Seed) -> Self {
        Self(seed.0)
    }
}

pub struct BorrowedTrait(usize);

#[injectable]
impl BorrowedTrait {
    fn new(counter: &dyn Counter) -> Self {
        Self(counter.value())
    }
}

pub struct BorrowedMut(usize);

#[injectable]
impl BorrowedMut {
    fn new(seed: &mut Seed, counter: &mut dyn Counter) -> Self {
        seed.0 += 10;
        counter.increment();
        Self(seed.0 + counter.value())
    }
}

pub struct BorrowedOption(Option<usize>, Option<usize>);

#[injectable]
impl BorrowedOption {
    fn new(seed: Option<&Seed>, counter: Option<&mut dyn Counter>) -> Self {
        Self(
            seed.map(|s| s.0),
            counter.map(|c| {
                c.increment();
                c.value()
            }),
        )
    }
}

pub struct BorrowedVec(Vec<usize>);

#[injectable]
impl BorrowedVec {
    fn new(seeds: Vec<&Seed>, counters: Vec<&mut dyn Counter>) -> Self {
        let mut values: Vec<_> = seeds.iter().map(|s| s.0).collect();

        for counter in counters {
            counter.increment();
            values.push(counter.value());
        }

        Self(values)
    }
}

pub struct BorrowedProvider(bool);

#[injectable]
impl BorrowedProvider {
    fn new(sp: &ServiceProvider) -> Self {
        Self(sp.get::<Seed>().is_some())
    }
}

pub struct BorrowedGeneric<T>(T);

#[injectable]
impl<T: Clone + Send + Sync + 'static> BorrowedGeneric<T> {
    fn new(value: &T) -> Self {
        Self(value.clone())
    }
}

pub struct BorrowedTwice;

#[injectable]
impl BorrowedTwice {
    fn new(_first: &Seed, _second: &Seed) -> Self {
        Self
    }
}

pub struct BorrowedTwiceMut;

#[injectable]
impl BorrowedTwiceMut {
    fn new(_first: &mut Seed, _second: Option<&mut Seed>) -> Self {
        Self
    }
}

pub struct BorrowedRefAndMut(usize, usize);

#[injectable]
impl BorrowedRefAndMut {
    fn new(read: &Seed, write: &mut Seed) -> Self {
        write.0 += 1;
        Self(read.0, write.0)
    }
}

#[test]
fn inject_should_borrow_struct() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton())
        .add(BorrowedStruct::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedStruct>();

    // assert
    assert_eq!(svc.0, 0);
}

#[test]
fn inject_should_borrow_trait() {
    // arrange
    let provider = ServiceCollection::new()
        .add(CounterImpl::singleton())
        .add(BorrowedTrait::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedTrait>();

    // assert
    assert_eq!(svc.0, 0);
}

#[test]
fn inject_should_borrow_mut() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton().as_mut())
        .add(CounterImpl::singleton().as_mut())
        .add(BorrowedMut::transient())
        .build_provider()
        .unwrap();

    // act
    let first = provider.get_required::<BorrowedMut>();
    let second = provider.get_required::<BorrowedMut>();

    // assert
    assert_eq!(first.0, 11);
    assert_eq!(second.0, 22);
}

#[test]
fn inject_should_borrow_option_when_registered() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton())
        .add(CounterImpl::singleton().as_mut())
        .add(BorrowedOption::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedOption>();

    // assert
    assert_eq!(svc.0, Some(0));
    assert_eq!(svc.1, Some(1));
}

#[test]
fn inject_should_borrow_option_when_unregistered() {
    // arrange
    let provider = ServiceCollection::new()
        .add(BorrowedOption::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedOption>();

    // assert
    assert_eq!(svc.0, None);
    assert_eq!(svc.1, None);
}

#[test]
fn inject_should_borrow_vec() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton())
        .add(Seed::singleton())
        .add(CounterImpl::singleton().as_mut())
        .add(CounterImpl::transient().as_mut())
        .add(BorrowedVec::transient())
        .build_provider()
        .unwrap();

    // act
    let first = provider.get_required::<BorrowedVec>();
    let second = provider.get_required::<BorrowedVec>();

    // assert
    assert_eq!(first.0, vec![0, 0, 1, 1]);
    assert_eq!(second.0, vec![0, 0, 2, 1]);
}

#[test]
fn inject_should_borrow_service_provider() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton())
        .add(BorrowedProvider::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedProvider>();

    // assert
    assert!(svc.0);
}

#[test]
fn inject_should_borrow_generic() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton())
        .add(BorrowedGeneric::<Seed>::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedGeneric<Seed>>();

    // assert
    assert_eq!(svc.0 .0, 0);
}

#[test]
fn validate_should_report_missing_borrowed_dependency() {
    // arrange
    let mut services = ServiceCollection::new();
    services.add(BorrowedMut::transient());

    // act
    let result = services.build_provider();

    // assert
    assert!(result.is_err());
}

#[test]
fn validate_should_report_same_borrowed_dependency_more_than_once() {
    // arrange
    let mut services = ServiceCollection::new();

    services.add(Seed::singleton()).add(BorrowedTwice::transient());

    // act
    let result = services.build_provider();

    // assert
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("resolves dependent service 'more_di_tests::borrowed::Seed' more than once"));
}

#[test]
fn validate_should_report_same_mutably_borrowed_dependency_more_than_once() {
    // arrange
    let mut services = ServiceCollection::new();

    services
        .add(Seed::singleton().as_mut())
        .add(BorrowedTwiceMut::transient());

    // act
    let result = services.build_provider();

    // assert
    assert!(result.err().unwrap().to_string().contains("more than once"));
}

#[test]
fn inject_should_borrow_and_mutably_borrow_same_type() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton())
        .add(Seed::singleton().as_mut())
        .add(BorrowedRefAndMut::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedRefAndMut>();

    // assert
    assert_eq!((svc.0, svc.1), (0, 1));
}
