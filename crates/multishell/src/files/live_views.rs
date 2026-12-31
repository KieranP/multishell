//! The live views of one kind of tab, for the quit to read where each is
//! scrolled.

use gpui::{App, Global, WeakEntity};

pub(super) struct LiveViews<V>(Vec<WeakEntity<V>>);

impl<V> Default for LiveViews<V> {
    fn default() -> LiveViews<V> {
        LiveViews(Vec::new())
    }
}

impl<V: 'static> Global for LiveViews<V> {}

impl<V: 'static> LiveViews<V> {
    /// Joins `view` to the others, letting go of any gone.
    pub(super) fn note(view: WeakEntity<V>, cx: &mut App) {
        let views = &mut cx.default_global::<LiveViews<V>>().0;
        views.retain(|it| it.upgrade().is_some());
        views.push(view);
    }

    pub(super) fn read_each<T, C: FromIterator<T>>(
        cx: &App,
        read: impl Fn(&V, &App) -> Option<T>,
    ) -> C {
        cx.try_global::<LiveViews<V>>()
            .into_iter()
            .flat_map(|views| &views.0)
            .filter_map(WeakEntity::upgrade)
            .filter_map(|view| read(view.read(cx), cx))
            .collect()
    }
}
