mod descriptor;
mod lifetime;

pub use descriptor::ServiceDescriptor;
pub(crate) use descriptor::ServiceInstance;
pub use lifetime::ServiceLifetime;

cfg_if::cfg_if! {
    if #[cfg(feature = "builder")] {
        mod builder;

        pub use builder::ServiceDescriptorBuilder;
    }
}
