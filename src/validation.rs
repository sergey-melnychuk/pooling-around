/// Trait for validating resources before they are returned from the pool
///
/// Implement this trait for your resource type to enable automatic validation.
/// Resources that fail validation will be discarded and new ones will be created.
///
/// # Example
///
/// ```rust,no_run
/// use pooling_around::ResourceValidator;
///
/// struct MyResource {
///     // ... fields
/// }
///
/// #[async_trait::async_trait]
/// impl ResourceValidator for MyResource {
///     async fn is_valid(&mut self) -> bool {
///         // Check if resource is still valid
///         true
///     }
/// }
/// ```
#[async_trait::async_trait]
pub trait ResourceValidator: Send + Sync {
    /// Check if the resource is still valid and can be reused
    ///
    /// This method is called before returning a resource from the pool.
    /// If it returns `false`, the resource will be discarded and a new one will be created.
    async fn is_valid(&mut self) -> bool;
}

// Re-export async_trait for convenience
pub use async_trait::async_trait;
