#[tokio::main]
async fn main() -> Result<(), albite::error::FatalError> {
    albite::run().await
}
