//! Turns the game's state into bytes and back, for sending it to the other player.

use bevy::math::{Quat, Vec3};

pub trait Wire: Sized {
    fn put(&self, out: &mut Vec<u8>);
    /// Read one from the front of "from". None if that is not what is there
    fn get(from: &mut &[u8]) -> Option<Self>;
}

fn take<'a>(from: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (front, rest) = from.split_at_checked(count)?;
    *from = rest;
    Some(front)
}

macro_rules! wire_numbers {
    ($($number:ty),*) => {$(
        impl Wire for $number {
            fn put(&self, out: &mut Vec<u8>) {
                out.extend(self.to_le_bytes());
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                let bytes = take(from, std::mem::size_of::<$number>())?;
                Some(Self::from_le_bytes(bytes.try_into().ok()?))
            }
        }
    )*};
}
wire_numbers!(u8, i32, u32, f32);

/// All of a struct's fields: one that is left out does not compile
macro_rules! wire {
    ($name:ident { $($field:ident),* $(,)? }) => {
        impl $crate::wire::Wire for $name {
            fn put(&self, out: &mut Vec<u8>) {
                $($crate::wire::Wire::put(&self.$field, out);)*
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                Some($name { $($field: $crate::wire::Wire::get(from)?),* })
            }
        }
    };
}

/// An enum without any data
macro_rules! wire_enum {
    ($name:ident { $($case:ident),* $(,)? }) => {
        impl $crate::wire::Wire for $name {
            fn put(&self, out: &mut Vec<u8>) {
                // (one that is left out does not compile: the other side would hang up)
                match self {
                    $($name::$case => {})*
                }
                out.push(*self as u8);
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                let number: u8 = $crate::wire::Wire::get(from)?;
                [$($name::$case),*].into_iter().find(|case| *case as u8 == number)
            }
        }
    };
}
pub(crate) use {wire, wire_enum};

impl Wire for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(u8::get(from)? != 0)
    }
}

impl Wire for usize {
    fn put(&self, out: &mut Vec<u8>) {
        (*self as u32).put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(u32::get(from)? as usize)
    }
}

impl Wire for Vec3 {
    fn put(&self, out: &mut Vec<u8>) {
        self.to_array().put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(Vec3::from_array(Wire::get(from)?)).filter(|v| v.is_finite())
    }
}

impl Wire for Quat {
    fn put(&self, out: &mut Vec<u8>) {
        self.to_array().put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(Quat::from_array(Wire::get(from)?)).filter(|q| q.is_finite())
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        if let Some(inner) = self {
            inner.put(out);
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(if bool::get(from)? { Some(T::get(from)?) } else { None })
    }
}

impl<T: Wire, const N: usize> Wire for [T; N] {
    fn put(&self, out: &mut Vec<u8>) {
        self.iter().for_each(|item| item.put(out));
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        let items: Option<Vec<T>> = (0..N).map(|_| T::get(from)).collect();
        items?.try_into().ok()
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.len().put(out);
        self.iter().for_each(|item| item.put(out));
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        // (every item takes at least a byte)
        let count = usize::get(from).filter(|&count| count <= from.len())?;
        (0..count).map(|_| T::get(from)).collect()
    }
}

impl Wire for String {
    fn put(&self, out: &mut Vec<u8>) {
        self.len().put(out);
        out.extend(self.as_bytes());
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        let count = usize::get(from)?;
        String::from_utf8(take(from, count)?.to_vec()).ok()
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some((A::get(from)?, B::get(from)?))
    }
}

impl<A: Wire, B: Wire, C: Wire> Wire for (A, B, C) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
        self.2.put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some((A::get(from)?, B::get(from)?, C::get(from)?))
    }
}
