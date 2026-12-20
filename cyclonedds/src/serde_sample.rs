//! Serde-based DDS sample wrapper.
//!
//! When the `serde` feature is enabled, [`SerdeSample<T>`] provides a
//! [`DdsType`] implementation for any `T: Serialize + DeserializeOwned`.
//! The sample is serialized to a compact binary format using ` postcard`
//! and transmitted as a variable-length byte sequence.
//!
//! # Interoperability Note
//!
//! `SerdeSample` uses ` postcard` encoding, **not** OMG CDR/XCDR.
//! This means it can only communicate with other Rust nodes using the
//! same wrapper, or with a bridge that translates the format.
//!
//! # Example
//!
//! ```no_run
//! use cyclonedds::{serde_type_name, SerdeSample};
//! use serde::{Serialize, Deserialize};
//!
//! #[derive(Serialize, Deserialize, Clone, Debug)]
//! struct MyMessage {
//!     id: u32,
//!     text: String,
//! }
//!
//! serde_type_name!(MyMessage, "example::MyMessage");
//!
//! let participant = cyclonedds::DomainParticipant::new(0).unwrap();
//! let topic = participant
//!     .create_topic::<SerdeSample<MyMessage>>("MyTopic")
//!     .unwrap();
//! ```

use crate::{write_arena::WriteArena, DdsResult, DdsType};
use std::ffi::c_void;

/// The DDS type name announced for `SerdeSample<T>`.
///
/// A DDS type name is part of the contract between peers: two participants match
/// a topic on it, so it has to be the same string in every process that talks
/// about the same `T`, including processes built from a different revision of the
/// code by a different compiler.
///
/// That rules out deriving it from Rust internals. `stringify!(T)` in a generic
/// impl expands to the literal `"T"`, which is what shipped: every
/// `SerdeSample<X>` announced the same name, so unrelated payload types matched
/// each other on the wire and each decoded the other's bytes as its own.
/// `std::any::type_name` is no better — it carries crate paths and has no
/// stability guarantee across compilations.
///
/// So the name is supplied, not inferred. Use [`serde_type_name!`](crate::serde_type_name) for the
/// common case:
///
/// ```
/// use cyclonedds::{serde_type_name, SerdeSample};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct Telemetry { id: u32 }
///
/// serde_type_name!(Telemetry, "acme::Telemetry");
/// ```
///
/// Choose the name the way you would choose it in IDL — scoped, and versioned if
/// the shape of `T` may change — because that is exactly what it is.
pub trait SerdeTypeName {
    /// The name peers will match on. Must be unique per payload type.
    const TYPE_NAME: &'static str;
}

/// Give a type the DDS type name its [`SerdeSample`] will announce.
///
/// See [`SerdeTypeName`] for why this cannot be inferred.
#[macro_export]
macro_rules! serde_type_name {
    ($t:ty, $name:expr) => {
        impl $crate::SerdeTypeName for $t {
            const TYPE_NAME: &'static str = $name;
        }
    };
}

/// A DDS sample that wraps any serde-compatible type.
///
/// `SerdeSample<T>` stores the serialized payload internally and
/// implements [`DdsType`] so it can be used with [`Topic`](crate::Topic),
/// [`DataWriter`](crate::DataWriter) and [`DataReader`](crate::DataReader).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerdeSample<T> {
    payload: Vec<u8>,
    _marker: std::marker::PhantomData<T>,
}

/// Largest encoding a [`SerdeSample`] carries. A sample that does not fit is
/// refused by [`SerdeSample::new`].
const PAYLOAD_CAP: usize = 4096;

impl<T> SerdeSample<T> {
    /// Create a `SerdeSample` from a serializable value.
    ///
    /// The encoding has to fit in 4096 bytes; a value that encodes to more
    /// is an error.
    pub fn new(value: &T) -> DdsResult<Self>
    where
        T: serde::Serialize,
    {
        let payload = postcard::to_allocvec(value).map_err(|e| {
            crate::DdsError::BadParameter(format!("serde serialization failed: {}", e))
        })?;
        if payload.len() > PAYLOAD_CAP {
            // The error `postcard::to_vec` returned for the same sample when
            // it serialized into a buffer of this size.
            return Err(crate::DdsError::BadParameter(format!(
                "serde serialization failed: {}",
                postcard::Error::SerializeBufferFull
            )));
        }
        Ok(SerdeSample {
            payload,
            _marker: std::marker::PhantomData,
        })
    }

    /// Deserialize the inner value.
    pub fn deserialize(&self) -> DdsResult<T>
    where
        T: for<'de> serde::Deserialize<'de>,
    {
        postcard::from_bytes(&self.payload).map_err(|e| {
            crate::DdsError::BadParameter(format!("serde deserialization failed: {}", e))
        })
    }

    /// Returns the raw serialized payload.
    pub fn as_bytes(&self) -> &[u8] {
        &self.payload
    }
}

/// Wire representation of a [`SerdeSample`]: what the `ADR | SEQ | 1BY` op in
/// [`SerdeSample::ops`] actually describes.
///
/// This exists because the previous implementation used `Native = Self` and
/// handed the Rust `SerdeSample` straight to CycloneDDS. That is unsound three
/// ways over: the ops declare a DDS byte sequence, so the C side reads the
/// buffer as `dds_sequence_t` (`{u32 _maximum, u32 _length, *mut u8 _buffer,
/// bool _release}`) while the memory actually held a `Vec<u8>`; `Vec`'s field
/// order is `repr(Rust)` and explicitly not guaranteed, so even the sizes
/// matching was luck; and `clone_out` did `ptr::read`, taking Rust ownership of
/// a buffer allocated by `dds_alloc`, which Rust would then free with its own
/// allocator.
///
/// `DdsSequence<u8>` is the layout CycloneDDS expects, and the conversions below
/// mirror exactly what `#[derive(DdsTypeDerive)]` generates for a `Vec<u8>`
/// field.
#[repr(C)]
pub struct SerdeSampleNative {
    payload: crate::DdsSequence<u8>,
}

unsafe impl<T> DdsType for SerdeSample<T>
where
    T: serde::Serialize + for<'de> serde::Deserialize<'de> + SerdeTypeName + Send + 'static,
{
    type Native = SerdeSampleNative;

    fn type_name() -> &'static str {
        // Supplied by the payload type; see `SerdeTypeName` for why it cannot be
        // inferred. The bound means a payload without a name is a compile error
        // rather than one more type that matches everything.
        T::TYPE_NAME
    }

    fn ops() -> Vec<u32> {
        // Variable-length byte sequence: [ADR | SEQ | 1BY, offset, OP_RTS]
        use crate::topic::{OP_ADR, OP_RTS, SUBTYPE_1BY, TYPE_SEQ};
        vec![
            OP_ADR | TYPE_SEQ | SUBTYPE_1BY,
            std::mem::offset_of!(SerdeSampleNative, payload) as u32,
            OP_RTS,
        ]
    }

    unsafe fn clone_out(ptr: *const Self) -> DdsResult<Self> {
        let native_ptr = ptr as *const SerdeSampleNative;
        if native_ptr.is_null() {
            return Err(crate::DdsError::BadParameter(format!(
                "SerdeSample clone_out: null pointer for {}",
                Self::type_name()
            )));
        }
        if (native_ptr as usize) % std::mem::align_of::<SerdeSampleNative>() != 0 {
            return Err(crate::DdsError::BadParameter(format!(
                "SerdeSample clone_out: unaligned pointer for {}",
                Self::type_name()
            )));
        }
        let native = &*native_ptr;
        Ok(SerdeSample {
            payload: native.payload.to_vec(),
            _marker: std::marker::PhantomData,
        })
    }

    fn write_to_native<'a>(&'a self, arena: &'a mut WriteArena) -> DdsResult<*const c_void> {
        let native = SerdeSampleNative {
            payload: crate::DdsSequence::from_slice(&self.payload)?,
        };
        Ok(arena.hold(native).cast())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_is_refused_once_its_encoding_does_not_fit() {
        // A `Vec<u8>` encodes as its length, two bytes at these sizes, and its
        // bytes.
        let fits = vec![0u8; PAYLOAD_CAP - 2];
        let one_over = vec![0u8; PAYLOAD_CAP - 1];

        let sample = SerdeSample::new(&fits).expect("an encoding of exactly the cap fits");
        assert_eq!(sample.as_bytes().len(), PAYLOAD_CAP);

        let err = SerdeSample::new(&one_over).expect_err("one byte over the cap");
        assert!(matches!(err, crate::DdsError::BadParameter(_)), "{err:?}");
        assert!(
            err.to_string().contains("serde serialization failed"),
            "{err}"
        );
    }

    #[test]
    fn a_sample_round_trips() {
        #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
        struct Message {
            id: u32,
            text: String,
        }
        let value = Message {
            id: 7,
            text: "hello".to_string(),
        };

        let sample = SerdeSample::new(&value).expect("a small sample fits");

        assert_eq!(sample.deserialize().expect("it decodes"), value);
    }
}
