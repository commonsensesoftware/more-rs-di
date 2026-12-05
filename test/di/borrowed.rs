// this file tests code generation for #[injectable] using borrowed dependencies. a borrowed dependency is only valid
// for the duration of the injected function

use di::{injectable, Injectable, Keyed, ServiceCollection, ServiceProvider};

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

pub struct IncrementsSeed(usize);

#[injectable]
impl IncrementsSeed {
    fn new(seed: &mut Seed) -> Self {
        seed.0 += 1;
        Self(seed.0)
    }
}

// IncrementsSeed also mutably borrows Seed. it must be fully resolved before Seed is borrowed here
pub struct BorrowedTransitively(usize, usize);

#[injectable]
impl BorrowedTransitively {
    fn new(seed: &mut Seed, other: &IncrementsSeed) -> Self {
        seed.0 += 1;
        Self(other.0, seed.0)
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
fn inject_should_resolve_dependencies_before_mutable_borrow() {
    // arrange
    let provider = ServiceCollection::new()
        .add(Seed::singleton().as_mut())
        .add(IncrementsSeed::transient())
        .add(BorrowedTransitively::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedTransitively>();

    // assert
    assert_eq!((svc.0, svc.1), (1, 2));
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

pub mod key {
    pub struct Thing1;
    pub struct Thing2;
}

pub struct BorrowedKeyed(usize, usize);

#[injectable]
impl BorrowedKeyed {
    fn new(thing1: Keyed<key::Thing1, &dyn Counter>, mut thing2: Keyed<key::Thing2, &mut dyn Counter>) -> Self {
        thing2.increment();
        Self(thing1.value(), thing2.value())
    }
}

pub struct BorrowedKeyedOptionAndVec(Option<usize>, Vec<usize>);

#[injectable]
impl BorrowedKeyedOptionAndVec {
    fn new(
        thing1: Option<Keyed<key::Thing1, &mut dyn Counter>>,
        things: Vec<Keyed<key::Thing2, &dyn Counter>>,
    ) -> Self {
        Self(
            thing1.map(|mut c| {
                c.increment();
                c.value()
            }),
            things.iter().map(|c| c.value()).collect(),
        )
    }
}

#[test]
fn inject_should_borrow_keyed_services() {
    // arrange
    let provider = ServiceCollection::new()
        .add(CounterImpl::singleton().with_key::<key::Thing1>())
        .add(CounterImpl::singleton().with_key::<key::Thing2>().as_mut())
        .add(BorrowedKeyed::transient())
        .build_provider()
        .unwrap();

    // act
    let first = provider.get_required::<BorrowedKeyed>();
    let second = provider.get_required::<BorrowedKeyed>();

    // assert
    assert_eq!((first.0, first.1), (0, 1));
    assert_eq!((second.0, second.1), (0, 2));
}

#[test]
fn inject_should_borrow_optional_and_many_keyed_services() {
    // arrange
    let provider = ServiceCollection::new()
        .add(CounterImpl::singleton().with_key::<key::Thing1>().as_mut())
        .add(CounterImpl::singleton().with_key::<key::Thing2>())
        .add(CounterImpl::transient().with_key::<key::Thing2>())
        .add(BorrowedKeyedOptionAndVec::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedKeyedOptionAndVec>();

    // assert
    assert_eq!(svc.0, Some(1));
    assert_eq!(svc.1, vec![0, 0]);
}

#[test]
fn inject_should_borrow_unregistered_optional_keyed_service() {
    // arrange
    let provider = ServiceCollection::new()
        .add(BorrowedKeyedOptionAndVec::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedKeyedOptionAndVec>();

    // assert
    assert_eq!(svc.0, None);
    assert!(svc.1.is_empty());
}

#[test]
fn validate_should_report_missing_keyed_borrowed_dependency() {
    // arrange
    let mut services = ServiceCollection::new();

    services
        .add(CounterImpl::singleton().with_key::<key::Thing2>().as_mut())
        .add(BorrowedKeyed::transient());

    // act
    let result = services.build_provider();

    // assert
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("with the key 'more_di_tests::borrowed::key::Thing1'"));
}

pub trait Speaker {
    fn speak(&self) -> &str;
}

#[injectable(Speaker + Send + Sync)]
#[derive(Default)]
pub struct SpeakerImpl;

impl Speaker for SpeakerImpl {
    fn speak(&self) -> &str {
        "hello"
    }
}

pub struct BorrowedBoundedTrait(String);

#[injectable]
impl BorrowedBoundedTrait {
    // a trait object with additional bounds must be parenthesized when borrowed
    fn new(speaker: &(dyn Speaker + Send + Sync)) -> Self {
        Self(speaker.speak().into())
    }
}

#[test]
fn inject_should_borrow_trait_with_additional_bounds() {
    // arrange
    let provider = ServiceCollection::new()
        .add(SpeakerImpl::singleton())
        .add(BorrowedBoundedTrait::transient())
        .build_provider()
        .unwrap();

    // act
    let svc = provider.get_required::<BorrowedBoundedTrait>();

    // assert
    assert_eq!(svc.0, "hello");
}
