{{#include links.md}}

# Supported Types

While you are able to use any `trait` or `struct` you want for service registration, there are a few limitations as to how they can be resolved in order to satisfy the necessary service [lifetime](lifetimes.md) requirements.

There are a few basic forms in which you can request a service:

 1. `Rc` - a required service
 2. `Rc<RefCell>` - a required, mutable service
 3. `Option<Rc>` - an optional service (e.g. unregistered)
 4. `Option<Rc<RefCell>>` - an optional, mutable service (e.g. unregistered)
 5. `Iterator<Item = Rc>` - a sequence of services
 6. `Iterator<Item = Rc<RefCell>>` - a sequence of mutable services
 7. `Lazy` - a [lazy](lazy.md)-initialized service
 8. `KeyedRef<K,T>` - a required, keyed service
 9. `Option<KeyedRef<K,T>>` - an optional, keyed service
10. `Iterator<Item = KeyedRef<K,T>>` - a sequence of keyed services
11. `ServiceProvider` - the service provider itself
12. `ScopedServiceProvider` - a new, scoped service provider from the resolving instance

When the **async** feature is enabled, you **must** use `Arc` instead of `Rc`. To facilitate switching between synchronous and asynchronous contexts as well as making the syntax slightly more succinct, the following type aliases are provided:

- `Ref` = `Rc` or `Arc`
- `RefMut` = `Rc<RefCell>` or `Arc<RwLock>`
- `KeyedRefMut<K,T>` = `KeyedRef<K,RefCell>` or `KeyedRef<K,RwLock>`

## Macro Support

`#[injectable]` understands all of the forms listed above and supports mixed forms as well; for example, `Ref<RefCell>` is equivalent to `RefMut`. Since the results of an iterator must be owned, `#[injectable]` also supports using `Vec` at any injected call site that would otherwise use `Iterator`. The combinations `Option<Vec>` and `Vec<Option>`, however, are invalid.

Injecting `Iterator` is only supported when using an injection constructor. This is useful when you may not want to own the injected sequence of services or you want to use a collection other than `Vec`, such as `HashMap`.

For more information see [macros](macros.md).

## Borrowed Services

>Borrowed services are only supported when using an injection constructor

`#[injectable]` also allows an injection constructor to borrow a service rather than take ownership of a
reference-counted pointer. This is more idiomatic when the dependency is only needed while the struct is being
constructed.

| Argument                   | Resolves                             |
| -------------------------- | ------------------------------------ |
| `&T`                       | `Ref<T>`                             |
| `&mut T`                   | `RefMut<T>`                          |
| `Option<&T>`               | `Option<Ref<T>>`                     |
| `Option<&mut T>`           | `Option<RefMut<T>>`                  |
| `Vec<&T>`                  | `Iterator<Item = Ref<T>>`            |
| `Vec<&mut T>`              | `Iterator<Item = RefMut<T>>`         |
| `Keyed<K, &T>`             | `KeyedRef<K, T>`                     |
| `Keyed<K, &mut T>`         | `KeyedRefMut<K, T>`                  |
| `Option<Keyed<K, &T>>`     | `Option<KeyedRef<K, T>>`             |
| `Option<Keyed<K, &mut T>>` | `Option<KeyedRefMut<K, T>>`          |
| `Vec<Keyed<K, &T>>`        | `Iterator<Item = KeyedRef<K, T>>`    |
| `Vec<Keyed<K, &mut T>>`    | `Iterator<Item = KeyedRefMut<K, T>>` |
| `&ServiceProvider`         | the resolving `ServiceProvider`      |

```rust
use di::*;

pub trait Counter {
    fn increment(&mut self);
}

pub struct Config {
    pub retries: usize,
}

pub struct Client {
    retries: usize,
}

#[injectable]
impl Client {
    fn new(config: &Config, counter: &mut dyn Counter) -> Self {
        counter.increment();
        Self { retries: config.retries }
    }
}
```

The resolved services are temporaries that are dropped as soon as the injection constructor returns; therefore, a borrow
**cannot** outlive the function. The compiler will reject a constructor that attempts to store a borrowed service, and
`#[injectable]` will reject a borrowed reference used as a struct field.

A [keyed service](registration.md#keyed-services) is borrowed with [`Keyed`], which is the borrowed counterpart of
[`KeyedRef`]. The key remains part of the function signature, so the compiler still enforces the key and service type
as a pair. `Keyed<K, &T>` dereferences to `T` and `Keyed<K, &mut T>` also mutably dereferences to `T`.

```rust
use di::*;

pub mod key {
    pub struct Thing1;
    pub struct Thing2;
}

pub struct CatInTheHat;

#[injectable]
impl CatInTheHat {
    fn new(thing1: Keyed<key::Thing1, &dyn Thing>, mut thing2: Keyed<key::Thing2, &mut dyn Thing>) -> Self {
        thing1.speak();
        thing2.make_mess();
        Self
    }
}
```

Every service is resolved _before_ any service is borrowed. A service that is resolved for one argument can therefore
mutably borrow the same service that another argument borrows (e.g. `fn new(bar: &mut Bar, foo: &Foo)` where `Foo`
also borrows `&mut Bar`). Each mutable borrow is acquired just before the function is invoked and released when it
returns. Resolving the same service more than once in a single injection constructor is a
[compile error](validation.md#duplicate-dependencies). Mutably borrowing a singleton or scoped service while it is
borrowed elsewhere, such as by calling `Lazy::value` inside the injection constructor, will panic in the same way that
`RefCell::borrow_mut` would (with `RwLock`, when the **async** feature is enabled, it may panic or deadlock).

## Custom Type Aliases

>These features are only available if the **alias** feature is activated

User-defined type aliases are usually not a problem for a library. When you use the `#[injectable]` attribute macro,
however, it becomes important because the macro needs to understand the call site that it inspects so that it can
generate the appropriate code. To overcome this limitation, you can define a custom mapping in the
`[package.metadata.more-di.aliases]` table of your `Cargo.toml` with the following keys:

| Key             | Default Alias |
|---------------- | --------------|
| `ref`           | `Ref`         |
| `ref-mut`       | `RefMut`      |
| `keyed-ref`     | `KeyedRef`    |
| `keyed-ref-mut` | `KeyedRefMut` |
| `keyed`         | `Keyed`       |

For example, if you prefer the prefix `Svc`, you can remap them all as follows:

```toml
[package.metadata.more-di.aliases]
ref = "Svc"
ref-mut = "SvcMut"
keyed-ref = "KeyedSvc"
keyed-ref-mut = "KeyedSvcMut"
keyed = "KeyedSvcBorrow"
```

You are still required define the aliases in your library or application:

```rust
type Svc<T> = Ref<T>;
type SvcMut<T> = RefMut<T>;
type KeyedSvc<K,T> = KeyedRef<K,T>;
type KeyedSvcMut<K,T> = KeyedRefMut<K,T>;
type KeyedSvcBorrow<K,R> = Keyed<K,R>;
```

The only constraints are that the aliases you define must have the same number of generic type arguments. You are not required to use the built-in aliases.
If you prefer to directly alias the underlying type, that is also allowed:

```rust
type Svc<T> = std::rc::Rc<T>;
```

You are not required to alias every type. If all of your services are read-only and don't use keys, then the configuration can be simplified:

```toml
[dependencies]
more-di = { version = "3.3", features = ["alias"] }

[package.metadata.more-di]
aliases = { ref = "Sr" }
```

Cargo reserves `[package.metadata]` for tools, so the configuration does not produce any warnings. For backward
compatibility, the `aliases` table can also be applied to the `more-di` or `more-di-macros` dependency configuration
(e.g. `[dependencies.more-di.aliases]`), which is only considered when `[package.metadata.more-di.aliases]` is not
defined. If you specify both dependencies, `more-di` takes precedence. Cargo does not recognize the `aliases` key in a
dependency, however, so it reports `unused manifest key` as a warning.

### Backward Compatibility

In previous library versions, the primary type alias was `ServiceRef`. This added a lot of unnecessary verbosity that
becomes prolific in your code. `Ref` is considerably more succinct and even the qualified form `di::Ref` is shorter,
yet unambiguous. To facilitate a smooth upgrade to newer versions, the `ServiceRef` type alias is always recognized,
whether or not the **alias** feature is enabled or other aliases are configured. You do not need to configure the
mapping with `ref = "ServiceRef"`. The only requirement is that you must define the alias in your library or application.

```rust
type ServiceRef<T> = Ref<T>;
```