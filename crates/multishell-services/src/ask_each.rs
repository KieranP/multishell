//! Questions of the services asked a few at a time.

use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub(super) const BRANCH_LOOKUP_WIDTH: usize = 4;

/// Each item asked about, `width` at a time, answered in no order.
pub(super) async fn ask_each<Item, Answer, Asking>(
    items: impl IntoIterator<Item = Item>,
    width: usize,
    ask: impl Fn(Item) -> Asking,
) -> Vec<Answer>
where
    Asking: Future<Output = Answer> + Send + 'static,
    Answer: Send + 'static,
{
    let slots = Arc::new(Semaphore::new(width));
    let mut asks = JoinSet::new();
    for item in items {
        let (asking, slots) = (ask(item), slots.clone());
        asks.spawn(async move {
            let _slot = slots.acquire_owned().await;
            asking.await
        });
    }
    let mut answers = Vec::new();
    while let Some(joined) = asks.join_next().await {
        answers.extend(joined.ok());
    }
    answers
}
