# Trait-Based Resolution

**Status:** Proposed (4.0+)

This document captures a proposed redesign of service resolution. It is a breaking change and is intended for a future
major version. Fallible and asynchronous resolution are both built on it and are described here as well.

## Problem

The API surface grows multiplicatively with each independent resolution concern:

| Concern     | Variants                                  |
| ----------- | ----------------------------------------- |
| Mutability  | `T`, `Mut<T>`                             |
| Key         | unkeyed, keyed                            |
| Cardinality | exactly one, zero or one, zero or more    |

This yields 12 `ServiceProvider` getters (`get`, `get_mut`, `get_by_key`, `get_by_key_mut`, `get_all`, ...) and 20
functions in the `lazy` module. Fallible resolution (`try_*`) or asynchronous resolution (`*_async`) implemented the same
way would double the surface again for each. This is the primary reason both have been impractical.

The `#[injectable]` macro has the same problem from the other direction. It must syntactically recognize every supported
shape (`Ref<T>`, `Option<RefMut<T>>`, `Vec<KeyedRef<K, T>>`, ...) to generate the matching getter. A proc macro cannot
see through type aliases, which is why the **alias** feature exists and requires configuration in `Cargo.toml`.

## Proposal

Each supported shape implements a single trait:

```rust
#[diagnostic::on_unimplemented(message = "`{Self}` cannot be resolved from a ServiceProvider")]
pub trait Resolve: Sized {
    /// Resolves the value; panics if it cannot be resolved.
    fn resolve(services: &ServiceProvider) -> Self;

    /// Resolves the value or returns the reason it cannot be resolved.
    fn try_resolve(services: &ServiceProvider) -> Result<Self, ResolveError>;

    /// Gets the dependency the value represents, if any, for validation.
    fn dependency() -> Option<ServiceDependency>;
}
```

Implementations:

| Type                     | Cardinality  |
| ------------------------ | ------------ |
| `Ref<T>`                 | exactly one  |
| `Option<Ref<T>>`         | zero or one  |
| `Vec<Ref<T>>`            | zero or more |
| `KeyedRef<K, T>`         | exactly one  |
| `Option<KeyedRef<K, T>>` | zero or one  |
| `Vec<KeyedRef<K, T>>`    | zero or more |
| `Lazy<R: Resolve>`       | deferred `R` |
| `ServiceProvider`        | n/a          |
| `ScopedServiceProvider`  | n/a          |

`RefMut<T>` is `Ref<Mut<T>>` and `KeyedRefMut<K, T>` is `KeyedRef<K, Mut<T>>`, so mutable services are covered by the
same implementations without overlap. This is how `get_mut` already works internally.

### Resolution

```rust
let a = provider.resolve::<Ref<dyn Foo>>();
let b = provider.resolve::<Option<RefMut<dyn Foo>>>();
let c = provider.resolve::<Vec<KeyedRef<key::Thing, dyn Thing>>>();
let d = provider.try_resolve::<Ref<dyn Foo>>()?;
```

The existing getters can remain as thin wrappers over `resolve` for convenience or be deprecated. `get_all` and
`get_all_by_key` return iterators and do not map onto the trait; they remain methods.

### Lazy

`Lazy<R: Resolve>` replaces the 20 functions in the `lazy` module with a single generic type. `Lazy` already stores a
`fn(&ServiceProvider) -> T`, which is exactly `R::resolve`.

### Macro

For owned arguments, the macro emits the same code regardless of the shape:

```rust
<#ty as di::Resolve>::resolve(sp)            // the argument
<#ty as di::Resolve>::dependency()           // the validation metadata
```

Consequences:

- User-defined type aliases work without configuration because the compiler resolves them. The `Cargo.toml` alias
  parsing, the known-type table, and the special handling of `ServiceRef` can be removed. The **alias** feature would
  only remain for the borrowed `Keyed` form, if at all.
- An unsupported argument produces a compiler error with the `on_unimplemented` message.
- Invalid combinations, such as `Option<Vec<T>>`, are rejected because no implementation exists.

Borrowed arguments (`&T`, `&mut T`, `Option<&T>`, `Vec<&T>`, `Keyed<K, &T>`) remain syntactic. They are activated in two
phases (resolve, then borrow through a guard), which does not map cleanly onto a trait. `&` cannot be hidden behind a
type alias in practice, so syntactic recognition is sufficient for these forms.

## Fallible Resolution

```rust
pub struct ResolveError {
    service: Type,
    source: Option<Box<dyn Error + Send + Sync>>,
}
```

- The internal factory returns `Result<ServiceInstance, ResolveError>`.
- Fallible registration: `singleton_factory(|sp| -> Result<Ref<T>, E> { ... })` or a `try_` variant of the builders.
- The macro recognizes a constructor that returns `Result<Self, E>` by the last path segment (`Result`), which also
  covers aliases such as `anyhow::Result<Self>`. The generated activation uses `try_resolve(sp)?` for each dependency,
  so errors chain naturally through `source`.
- `try_resolve` returns the chained error. `resolve` panics with the full chain, which identifies the failing service,
  instead of an opaque panic inside a constructor.
- A failed singleton or scoped activation is not cached. `OnceLock::get_or_try_init` is unstable, so this requires a
  `get`, then `set`.

## Asynchronous Resolution

The trait reduces asynchronous resolution to a single additional method:

```rust
pub trait Resolve: Sized {
    // ...
    fn resolve_async(services: &ServiceProvider) -> impl Future<Output = Result<Self, ResolveError>>;
}
```

- `-> impl Future` in a trait is stable (1.75). `Resolve` is never used as a trait object, so it does not need to be
  object safe.
- Async registration stores `Box<dyn Fn(&ServiceProvider) -> Pin<Box<dyn Future<Output = ...> + '_>>>`.
- The macro recognizes `async fn new(...)`, generates an async factory, and awaits `resolve_async` for each dependency.
- Resolving an async-registered service synchronously returns an error (or panics with `resolve`) unless it has already
  been initialized.
- Singleton and scoped instances must not be initialized twice by concurrent callers. This requires an async-aware
  once cell. A runtime-agnostic implementation is possible (e.g. `async-lock` or `event-listener`), but it is a new
  dependency, so it should be an opt-in feature.

### Simpler alternative

If full asynchronous resolution is not worth the cost, two additive approaches cover most scenarios and do not depend
on this proposal:

1. **Async initialization at build time.** Register `singleton_async_factory(|sp| async move { ... })` and call
   `build_provider_async().await`. Async singletons are initialized once, in dependency order (validation already
   computes the graph), and resolution remains synchronous thereafter. This covers connection pools, remote
   configuration, secrets, and similar, and surfaces failures at startup.
2. **An async factory service.** `AsyncFactory<T>` wraps an async creation function. It is resolved synchronously and
   invoked with `.create().await` when a new instance is needed.

Blocking on a future inside a factory (e.g. `block_on`) should be documented as an anti-pattern. It panics or
deadlocks inside an async runtime.

## Open Questions

- **Duplicate detection.** `#[injectable]` rejects resolving the same service twice by implementing a marker trait per
  resolved service. With the trait, the identity would come from a projection (e.g. `<#ty as Resolve>::Identity`).
  Coherence checking of implementations over projections needs a spike before committing to the design.
- **MSRV.** `#[diagnostic::on_unimplemented]` requires 1.78 and `-> impl Future` in traits requires 1.75.
- **Transient mutability.** A transient creates a new instance on every resolution, so it is valid to resolve it as
  both `Ref<T>` and `RefMut<T>`. The activator already has both factories; a transient could be registered for both
  service types, which removes the need to choose with `as_mut()`.

## Related Changes

These are independent of the proposal, but are natural to make in the same major version:

- **Rename the `async` feature.** It means thread-safe (`Arc`, `RwLock`, `Send + Sync`), not `Future`-based, and it
  would conflict with asynchronous resolution. A `sync` feature with `async = ["sync"]` as an alias is non-breaking.
- **Builder functions.** The `*_with_key` builder functions could become a builder method (`.with_key::<K>()`), as
  `InjectBuilder` already does.
- **Naming.** `Activator::as_mut` and `InjectBuilder::as_mut` do not follow the `AsMut` convention, which returns
  `&mut`. `ServiceDescriptorBuilder::from` reads like `From::from`.
