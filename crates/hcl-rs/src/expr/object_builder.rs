use super::{Expression, Object, ObjectKey};
use indexmap::IndexMap;

/// Builds an [`Object`] in linear time.
///
/// Inserting items into an [`Object`] one by one takes quadratic time, because every insertion
/// looks for an existing equal key by comparing it with every key. `ObjectBuilder` looks keys up
/// by their hash instead.
///
/// Inserting a key which is equal to an existing one replaces the existing value, but keeps the
/// existing key and its position.
#[derive(Debug, Default)]
pub(crate) struct ObjectBuilder {
    items: IndexMap<ObjectKey, Expression>,
}

impl ObjectBuilder {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        ObjectBuilder {
            items: IndexMap::with_capacity(capacity),
        }
    }

    pub(crate) fn insert(&mut self, key: ObjectKey, value: Expression) {
        self.items.insert(key, value);
    }

    pub(crate) fn build(self) -> Object<ObjectKey, Expression> {
        let items = self.items.into_iter().collect();

        // SAFETY: The items come from an `IndexMap`, which does not contain duplicate keys as long
        // as `Hash` is consistent with `Eq`. This does not fully hold for keys containing large
        // numbers, because the `PartialEq` implementation of `Number` is not transitive (see its
        // `Hash` implementation). `VecMap` does not rely on unique keys for memory safety though,
        // so this can at worst lead to duplicate keys, but not to undefined behavior.
        unsafe { Object::from_vec_unchecked(items) }
    }
}

impl FromIterator<(ObjectKey, Expression)> for ObjectBuilder {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = (ObjectKey, Expression)>,
    {
        ObjectBuilder {
            items: iter.into_iter().collect(),
        }
    }
}
