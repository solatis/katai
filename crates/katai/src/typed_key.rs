//! The typed key of a value that is read from a text: a value of the run
//! state, or a setting of the stages. A key is declared once with its name
//! and the type of its value. A map such as the run state keeps values of
//! different types, each under the name of its key, and a read through the
//! key gives a value back in its type.

use std::any::Any;
use std::fmt;
use std::marker::PhantomData;

use crate::slug::Slug;
use crate::word_enum::WordEnum;

/// A type whose values are read from a text and written as one, such as a
/// value that a session reports as the text of an option.
pub trait TextSerializable: Any + Clone + fmt::Debug + Send + Sync {
    /// Turns `text` into the value, or returns `None` where `text` is no value
    /// of the type. The caller builds the error with the name of the key.
    fn parse(text: &str) -> Option<Self>;
    /// Returns the text that `parse` turns back into the same value.
    fn to_text(&self) -> String;
    /// Returns the words that a text is picked from, and none for a type
    /// without listed words.
    fn allowed_words() -> Vec<&'static str> {
        Vec::new()
    }
}

/// Any enum of listed words is such a type, as the test stage's choice, whose
/// words are `first`, `second` and `third`.
impl<T: WordEnum> TextSerializable for T {
    fn parse(text: &str) -> Option<Self> {
        T::from_word(text)
    }

    fn to_text(&self) -> String {
        self.word().to_owned()
    }

    fn allowed_words() -> Vec<&'static str> {
        T::words()
    }
}

impl TextSerializable for String {
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_owned())
    }

    fn to_text(&self) -> String {
        self.clone()
    }
}

impl TextSerializable for Slug {
    fn parse(text: &str) -> Option<Self> {
        // The error of a text that is no slug is dropped, because the
        // caller builds its own error, which names the key.
        Slug::try_from(text.to_owned()).ok()
    }

    fn to_text(&self) -> String {
        self.as_str().to_owned()
    }
}

/// Says whether `text` is one word: it is not empty and holds no whitespace.
pub fn is_single_word(text: &str) -> bool {
    !text.is_empty() && !text.contains(char::is_whitespace)
}

/// What every value under a key can do, whatever its type is. A map of
/// `Box<dyn DynValue>` can hold values of different types, and
/// `TypedKey::downcast` gives a value its type back.
pub trait DynValue: Any + fmt::Debug + Send + Sync {
    fn to_text(&self) -> String;
    /// Returns a copy of the value. The clone of a whole run state copies its
    /// values through this, because `Clone` works only on a known type.
    fn clone_box(&self) -> Box<dyn DynValue>;
}

impl<T: TextSerializable> DynValue for T {
    fn to_text(&self) -> String {
        TextSerializable::to_text(self)
    }

    fn clone_box(&self) -> Box<dyn DynValue> {
        Box::new(self.clone())
    }
}

/// The part of a `TypedKey<T, A>` without the type of its value: its name, its
/// attributes, and the parse and the words of the value's type. A list of keys
/// holds this part, so that it can hold keys of different types.
pub struct UntypedKey<A> {
    pub name: &'static str,
    /// What the use of the key adds to it: the scope of a value of the run
    /// state, or the definition of a setting.
    pub attributes: A,
    pub(crate) parse: fn(&str) -> Option<Box<dyn DynValue>>,
    pub(crate) allowed_words: fn() -> Vec<&'static str>,
}

/// Parses `text` as a value of `T`, behind the type that an `UntypedKey`
/// holds.
fn parse_boxed<T: TextSerializable>(text: &str) -> Option<Box<dyn DynValue>> {
    T::parse(text).map(|v| Box::new(v) as Box<dyn DynValue>)
}

/// The key of one value of type `T`, which is declared once, as a `const`
/// item. Two keys of one list have different names, because a value is kept
/// under its key's name.
pub struct TypedKey<T, A> {
    untyped_key: UntypedKey<A>,
    // `fn() -> T` ties the key to `T` without holding a `T`, so a key is
    // `Send` and `Sync` whatever `T` is.
    marker: PhantomData<fn() -> T>,
}

impl<T: TextSerializable, A> TypedKey<T, A> {
    /// Returns the key of a value named `name`, with what its use adds to it.
    pub(crate) const fn new(name: &'static str, attributes: A) -> Self {
        Self {
            untyped_key: UntypedKey {
                name,
                attributes,
                parse: parse_boxed::<T>,
                allowed_words: T::allowed_words,
            },
            marker: PhantomData,
        }
    }

    /// Returns the untyped part of the key, which a list of keys holds.
    pub const fn untyped_key(&self) -> &UntypedKey<A> {
        &self.untyped_key
    }

    /// Returns `v`, the value kept under this key's name, in the key's type.
    ///
    /// # Panics
    ///
    /// Panics where `v` has another type, which only two keys of one name and
    /// different types cause.
    pub(crate) fn downcast<'a>(&self, v: &'a dyn DynValue) -> &'a T {
        let any: &dyn Any = v;
        // Each key has a name of its own, so the value under a name has the
        // type of the one key that names it.
        any.downcast_ref::<T>().unwrap_or_else(|| {
            panic!(
                "the value of `{}` is {v:?}, which is no value of the key's type",
                self.untyped_key.name
            )
        })
    }
}

/// Why a name in a list of named values is refused. `value` is the text that
/// came with the name.
#[derive(Debug, PartialEq, Eq)]
pub enum KeyLookupError {
    /// No key has the name.
    UnknownKey { name: String, value: String },
    /// An earlier value of the list has this name too.
    DuplicateKey { name: String, value: String },
}

/// Looks up the key of each name in `named_values`, which are pairs of a name
/// and the text of a value. `find_key` returns the key of a name, or `None` for
/// a name that no key has. Gives each key with its text, in the order of the
/// pairs. An item is an error where no key has the name, or where an earlier
/// pair has the same name.
/// It parses no value. The caller stops at the first error that it meets, so a
/// wrong value before a wrong name is reported first.
pub fn find_keys_by_name<K>(
    find_key: impl Fn(&str) -> Option<K>,
    named_values: &[(String, String)],
) -> impl Iterator<Item = Result<(K, &str), KeyLookupError>> {
    named_values
        .iter()
        .enumerate()
        .map(move |(i, (name, value))| {
            let Some(key) = find_key(name) else {
                return Err(KeyLookupError::UnknownKey {
                    name: name.clone(),
                    value: value.clone(),
                });
            };
            // A second value would replace the first without a word.
            if named_values[..i].iter().any(|(earlier, _)| earlier == name) {
                return Err(KeyLookupError::DuplicateKey {
                    name: name.clone(),
                    value: value.clone(),
                });
            }
            Ok((key, value.as_str()))
        })
}
