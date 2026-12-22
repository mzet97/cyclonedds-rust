use crate::{DdsError, DdsResult, DdsString};
use cyclonedds_rust_sys::{dds_alloc, dds_free};
use std::ffi::c_void;
use std::fmt;
use std::ptr;
use std::slice;

pub trait DdsSequenceElement: Clone + Sized + 'static {
    fn sequence_typecode() -> u32;
}

#[repr(C)]
pub struct DdsSequence<T> {
    pub(crate) _maximum: u32,
    pub(crate) _length: u32,
    pub(crate) _buffer: *mut T,
    pub(crate) _release: bool,
}

impl<T> DdsSequence<T> {
    pub const fn new() -> Self {
        Self {
            _maximum: 0,
            _length: 0,
            _buffer: ptr::null_mut(),
            _release: false,
        }
    }

    pub fn len(&self) -> usize {
        self._length as usize
    }

    pub fn is_empty(&self) -> bool {
        self._length == 0
    }

    pub fn as_slice(&self) -> &[T] {
        if self._buffer.is_null() || self._length == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(self._buffer.cast_const(), self.len()) }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.as_slice().iter()
    }
}

impl<T: Clone> DdsSequence<T> {
    pub fn from_slice(values: &[T]) -> DdsResult<Self> {
        if values.is_empty() {
            return Ok(Self::new());
        }

        let elem_size = std::mem::size_of::<T>();
        let total_size = values
            .len()
            .checked_mul(elem_size)
            .ok_or(DdsError::OutOfMemory)?;
        let buffer = unsafe { dds_alloc(total_size) as *mut T };
        if buffer.is_null() {
            return Err(DdsError::OutOfMemory);
        }

        for (idx, value) in values.iter().enumerate() {
            unsafe { ptr::write(buffer.add(idx), value.clone()) };
        }

        Ok(Self {
            _maximum: values.len() as u32,
            _length: values.len() as u32,
            _buffer: buffer,
            _release: true,
        })
    }

    /// # Safety
    ///
    /// `raw` must point to a valid CycloneDDS in-memory sequence instance whose
    /// buffer and length fields describe readable elements of type `T`.
    /// Fallible counterpart of [`DdsSequence::clone_from_raw`].
    ///
    /// # Safety
    ///
    /// The requirement of [`DdsSequence::clone_from_raw`] applies unchanged.
    pub unsafe fn try_clone_from_raw(raw: *const Self) -> DdsResult<Self> {
        Self::from_slice((*raw).as_slice())
    }

    /// # Safety
    ///
    /// `raw` must point to a valid CycloneDDS in-memory sequence instance whose
    /// buffer and length fields describe readable elements of type `T`.
    ///
    /// # Panics
    ///
    /// Panics when the clone cannot be allocated ([`DdsError::OutOfMemory`]).
    /// [`DdsSequence::try_clone_from_raw`] returns the error instead.
    pub unsafe fn clone_from_raw(raw: *const Self) -> Self {
        Self::try_clone_from_raw(raw).expect("failed to clone DDS sequence")
    }

    pub fn to_vec(&self) -> Vec<T> {
        self.as_slice().to_vec()
    }
}

impl<T> DdsSequence<T> {
    /// Move `values` into a CycloneDDS-allocated buffer.
    ///
    /// Unlike [`DdsSequence::from_slice`] this takes ownership instead of
    /// cloning, so it works for element types that are not `Clone` — which is
    /// what the derive needs for `<Inner as DdsType>::Native`, a generated
    /// `#[repr(C)]` struct that owns `DdsString`/`DdsSequence` fields and
    /// therefore must not be duplicated. `Drop` already runs each element's
    /// destructor before freeing the buffer, so ownership transfers cleanly.
    pub fn from_vec(values: Vec<T>) -> DdsResult<Self> {
        if values.is_empty() {
            return Ok(Self::new());
        }

        let len = values.len();
        let total_size = len
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(DdsError::OutOfMemory)?;
        let buffer = unsafe { dds_alloc(total_size) as *mut T };
        if buffer.is_null() {
            return Err(DdsError::OutOfMemory);
        }

        // Move out of `values` without running any destructor on the source:
        // the elements now belong to `buffer`.
        let mut values = std::mem::ManuallyDrop::new(values);
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), buffer, len);
            // Release the Vec's own allocation, whose elements have moved.
            let _ = Vec::from_raw_parts(values.as_mut_ptr(), 0, values.capacity());
        }

        Ok(Self {
            _maximum: len as u32,
            _length: len as u32,
            _buffer: buffer,
            _release: true,
        })
    }
}

impl<T> Default for DdsSequence<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Clone for DdsSequence<T> {
    fn clone(&self) -> Self {
        Self::from_slice(self.as_slice()).expect("failed to clone DDS sequence")
    }
}

impl<T: PartialEq> PartialEq for DdsSequence<T> {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq> Eq for DdsSequence<T> {}

impl<T: fmt::Debug> fmt::Debug for DdsSequence<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DdsSequence")
            .field(&self.as_slice())
            .finish()
    }
}

impl<T> Drop for DdsSequence<T> {
    fn drop(&mut self) {
        if !self._release || self._buffer.is_null() {
            return;
        }

        unsafe {
            if std::mem::needs_drop::<T>() {
                for idx in 0..self.len() {
                    ptr::drop_in_place(self._buffer.add(idx));
                }
            }
            dds_free(self._buffer as *mut c_void);
        }
        self._buffer = ptr::null_mut();
        self._length = 0;
        self._maximum = 0;
        self._release = false;
    }
}

// SAFETY: the sequence owns its buffer, allocated through `dds_alloc` and
// freed in `Drop`, and lends it out only as a shared slice. Moving the
// sequence moves the only owner, which `T: Send` makes sound; sharing it
// lends `&[T]`, which `T: Sync` makes sound.
unsafe impl<T: Send> Send for DdsSequence<T> {}
unsafe impl<T: Sync> Sync for DdsSequence<T> {}

#[repr(C)]
pub struct DdsBoundedSequence<T, const N: usize> {
    pub(crate) _maximum: u32,
    pub(crate) _length: u32,
    pub(crate) _buffer: *mut T,
    pub(crate) _release: bool,
}

impl<T, const N: usize> DdsBoundedSequence<T, N> {
    pub const fn new() -> Self {
        Self {
            _maximum: N as u32,
            _length: 0,
            _buffer: ptr::null_mut(),
            _release: false,
        }
    }

    pub fn len(&self) -> usize {
        self._length as usize
    }

    pub fn is_empty(&self) -> bool {
        self._length == 0
    }

    pub fn as_slice(&self) -> &[T] {
        if self._buffer.is_null() || self._length == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(self._buffer.cast_const(), self.len()) }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.as_slice().iter()
    }
}

impl<T, const N: usize> DdsBoundedSequence<T, N> {
    /// Move `values` into a CycloneDDS-allocated buffer of `N` elements.
    ///
    /// The moving counterpart of [`DdsBoundedSequence::from_slice`]; see
    /// [`DdsSequence::from_vec`] for why the derive needs one.
    pub fn from_vec(values: Vec<T>) -> DdsResult<Self> {
        if values.len() > N {
            return Err(DdsError::BadParameter(format!(
                "bounded DDS sequence capacity exceeded: len={} bound={}",
                values.len(),
                N
            )));
        }

        if values.is_empty() {
            return Ok(Self::new());
        }

        let len = values.len();
        let total_size = N
            .checked_mul(std::mem::size_of::<T>())
            .ok_or(DdsError::OutOfMemory)?;
        let buffer = unsafe { dds_alloc(total_size) as *mut T };
        if buffer.is_null() {
            return Err(DdsError::OutOfMemory);
        }

        unsafe {
            std::ptr::write_bytes(buffer.cast::<u8>(), 0, total_size);
        }

        let mut values = std::mem::ManuallyDrop::new(values);
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), buffer, len);
            let _ = Vec::from_raw_parts(values.as_mut_ptr(), 0, values.capacity());
        }

        Ok(Self {
            _maximum: N as u32,
            _length: len as u32,
            _buffer: buffer,
            _release: true,
        })
    }
}

impl<T: Clone, const N: usize> DdsBoundedSequence<T, N> {
    pub fn from_slice(values: &[T]) -> DdsResult<Self> {
        if values.len() > N {
            return Err(DdsError::BadParameter(format!(
                "bounded DDS sequence capacity exceeded: len={} bound={}",
                values.len(),
                N
            )));
        }

        if values.is_empty() {
            return Ok(Self::new());
        }

        let elem_size = std::mem::size_of::<T>();
        let total_size = N.checked_mul(elem_size).ok_or(DdsError::OutOfMemory)?;
        let buffer = unsafe { dds_alloc(total_size) as *mut T };
        if buffer.is_null() {
            return Err(DdsError::OutOfMemory);
        }

        unsafe {
            std::ptr::write_bytes(buffer.cast::<u8>(), 0, total_size);
        }

        for (idx, value) in values.iter().enumerate() {
            unsafe { ptr::write(buffer.add(idx), value.clone()) };
        }

        Ok(Self {
            _maximum: N as u32,
            _length: values.len() as u32,
            _buffer: buffer,
            _release: true,
        })
    }

    /// # Safety
    ///
    /// `raw` must point to a valid CycloneDDS in-memory bounded sequence
    /// instance whose buffer and length fields describe readable elements of
    /// type `T`.
    /// Fallible counterpart of [`DdsBoundedSequence::clone_from_raw`].
    ///
    /// The length is checked against the bound before the buffer is read.
    /// CycloneDDS keeps the instances it hands out within the bound on its
    /// own: `dds_write` refuses a longer sequence (`dds_stream_getsize_seq`)
    /// and a payload that arrives with one is dropped before it becomes a
    /// sample (`normalize_seq`). A length over `N` here means an instance
    /// built by hand, and gives [`DdsError::BadParameter`]; an allocation
    /// failure gives [`DdsError::OutOfMemory`].
    ///
    /// # Safety
    ///
    /// `raw` must point to a valid CycloneDDS in-memory bounded sequence
    /// instance whose buffer holds readable elements of type `T`: as many as
    /// its length says while that is within the bound, `N` otherwise.
    pub unsafe fn try_clone_from_raw(raw: *const Self) -> DdsResult<Self> {
        let raw = &*raw;
        if raw.len() > N {
            return Err(DdsError::BadParameter(format!(
                "bounded DDS sequence capacity exceeded: len={} bound={}",
                raw.len(),
                N
            )));
        }
        Self::from_slice(raw.as_slice())
    }

    /// # Safety
    ///
    /// The requirement of [`DdsBoundedSequence::try_clone_from_raw`] applies
    /// unchanged.
    ///
    /// # Panics
    ///
    /// Panics when the instance claims more elements than the bound
    /// ([`DdsError::BadParameter`]) or when the clone cannot be allocated
    /// ([`DdsError::OutOfMemory`]). [`DdsBoundedSequence::try_clone_from_raw`]
    /// returns the errors instead.
    pub unsafe fn clone_from_raw(raw: *const Self) -> Self {
        Self::try_clone_from_raw(raw).expect("failed to clone bounded DDS sequence")
    }

    pub fn to_vec(&self) -> Vec<T> {
        self.as_slice().to_vec()
    }
}

impl<T, const N: usize> Default for DdsBoundedSequence<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone, const N: usize> Clone for DdsBoundedSequence<T, N> {
    // Cannot fail for an owned value: every constructor keeps the length
    // within the bound.
    fn clone(&self) -> Self {
        Self::from_slice(self.as_slice()).expect("failed to clone bounded DDS sequence")
    }
}

impl<T: PartialEq, const N: usize> PartialEq for DdsBoundedSequence<T, N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq, const N: usize> Eq for DdsBoundedSequence<T, N> {}

impl<T: fmt::Debug, const N: usize> fmt::Debug for DdsBoundedSequence<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DdsBoundedSequence")
            .field(&self.as_slice())
            .finish()
    }
}

impl<T, const N: usize> Drop for DdsBoundedSequence<T, N> {
    fn drop(&mut self) {
        if !self._release || self._buffer.is_null() {
            return;
        }

        unsafe {
            if std::mem::needs_drop::<T>() {
                for idx in 0..self.len() {
                    ptr::drop_in_place(self._buffer.add(idx));
                }
            }
            dds_free(self._buffer as *mut c_void);
        }
        self._buffer = ptr::null_mut();
        self._length = 0;
        self._maximum = 0;
        self._release = false;
    }
}

// SAFETY: the sequence owns its buffer, allocated through `dds_alloc` and
// freed in `Drop`, and lends it out only as a shared slice. Moving the
// sequence moves the only owner, which `T: Send` makes sound; sharing it
// lends `&[T]`, which `T: Sync` makes sound.
unsafe impl<T: Send, const N: usize> Send for DdsBoundedSequence<T, N> {}
unsafe impl<T: Sync, const N: usize> Sync for DdsBoundedSequence<T, N> {}

macro_rules! impl_primitive_sequence_element {
    ($ty:ty, $typecode:expr) => {
        impl DdsSequenceElement for $ty {
            fn sequence_typecode() -> u32 {
                $typecode
            }
        }
    };
}

impl_primitive_sequence_element!(
    i8,
    crate::TYPE_SEQ | crate::SUBTYPE_1BY | crate::OP_FLAG_SGN
);
impl_primitive_sequence_element!(u8, crate::TYPE_SEQ | crate::SUBTYPE_1BY);
impl_primitive_sequence_element!(
    i16,
    crate::TYPE_SEQ | crate::SUBTYPE_2BY | crate::OP_FLAG_SGN
);
impl_primitive_sequence_element!(u16, crate::TYPE_SEQ | crate::SUBTYPE_2BY);
impl_primitive_sequence_element!(
    i32,
    crate::TYPE_SEQ | crate::SUBTYPE_4BY | crate::OP_FLAG_SGN
);
impl_primitive_sequence_element!(u32, crate::TYPE_SEQ | crate::SUBTYPE_4BY);
impl_primitive_sequence_element!(
    i64,
    crate::TYPE_SEQ | crate::SUBTYPE_8BY | crate::OP_FLAG_SGN
);
impl_primitive_sequence_element!(u64, crate::TYPE_SEQ | crate::SUBTYPE_8BY);
impl_primitive_sequence_element!(
    f32,
    crate::TYPE_SEQ | crate::SUBTYPE_4BY | crate::OP_FLAG_FP
);
impl_primitive_sequence_element!(
    f64,
    crate::TYPE_SEQ | crate::SUBTYPE_8BY | crate::OP_FLAG_FP
);
impl_primitive_sequence_element!(bool, crate::TYPE_SEQ | crate::SUBTYPE_BLN);
impl_primitive_sequence_element!(DdsString, crate::TYPE_SEQ | crate::SUBTYPE_STR);

#[cfg(test)]
mod tests {
    use super::{DdsBoundedSequence, DdsSequence};
    use crate::DdsError;
    use cyclonedds_rust_sys::{dds_alloc, dds_free};
    use std::ffi::c_void;

    const BOUND: usize = 4;

    /// A CycloneDDS-allocated buffer the caller frees by hand.
    fn raw_buffer(values: &[i32]) -> *mut i32 {
        // SAFETY: `dds_alloc` returns a block of the size asked for, or null.
        let buffer = unsafe { dds_alloc(std::mem::size_of_val(values)) } as *mut i32;
        assert!(!buffer.is_null());
        for (idx, value) in values.iter().enumerate() {
            // SAFETY: the buffer holds `values.len()` elements.
            unsafe { buffer.add(idx).write(*value) };
        }
        buffer
    }

    fn raw_sequence(values: &[i32]) -> DdsSequence<i32> {
        DdsSequence {
            _maximum: values.len() as u32,
            _length: values.len() as u32,
            _buffer: raw_buffer(values),
            _release: false,
        }
    }

    fn raw_bounded(values: &[i32], length: usize) -> DdsBoundedSequence<i32, BOUND> {
        DdsBoundedSequence {
            _maximum: BOUND as u32,
            _length: length as u32,
            _buffer: raw_buffer(values),
            _release: false,
        }
    }

    fn free(raw: &DdsSequence<i32>) {
        // SAFETY: the buffer came from `dds_alloc` and is freed once.
        unsafe { dds_free(raw._buffer as *mut c_void) };
    }

    fn free_bounded(raw: &DdsBoundedSequence<i32, BOUND>) {
        // SAFETY: the buffer came from `dds_alloc` and is freed once.
        unsafe { dds_free(raw._buffer as *mut c_void) };
    }

    #[test]
    fn unbounded_sequence_clones() {
        let raw = raw_sequence(&[7, 8, 9]);
        // SAFETY: `raw` is a valid sequence instance.
        let cloned = unsafe { DdsSequence::<i32>::try_clone_from_raw(&raw) }.unwrap();
        free(&raw);
        assert_eq!(cloned.to_vec(), vec![7, 8, 9]);
    }

    #[test]
    fn unbounded_sequence_clones_an_empty_instance() {
        let raw = DdsSequence::<i32>::new();
        // SAFETY: `raw` is a valid, empty sequence instance.
        let cloned = unsafe { DdsSequence::<i32>::try_clone_from_raw(&raw) }.unwrap();
        assert!(cloned.is_empty());
    }

    #[test]
    fn bounded_sequence_clones_up_to_the_bound() {
        let raw = raw_bounded(&[1, 2, 3, 4], BOUND);
        // SAFETY: `raw` is a valid bounded sequence instance.
        let cloned = unsafe { DdsBoundedSequence::<i32, BOUND>::try_clone_from_raw(&raw) }.unwrap();
        free_bounded(&raw);
        assert_eq!(cloned.to_vec(), vec![1, 2, 3, 4]);
    }

    #[test]
    fn bounded_sequence_rejects_a_length_over_the_bound() {
        // An instance built by hand: it claims six elements, the buffer really
        // holds them, but the bound is four. CycloneDDS itself never hands out
        // such an instance: `dds_write` refuses the sample and a payload that
        // arrives with one is dropped before it becomes a sample.
        let raw = raw_bounded(&[1, 2, 3, 4, 5, 6], 6);
        // SAFETY: `raw` is a valid bounded sequence instance.
        let err =
            unsafe { DdsBoundedSequence::<i32, BOUND>::try_clone_from_raw(&raw) }.unwrap_err();
        free_bounded(&raw);
        assert!(matches!(err, DdsError::BadParameter(_)), "{err:?}");
    }

    #[test]
    #[should_panic(expected = "failed to clone bounded DDS sequence")]
    fn infallible_clone_panics_over_the_bound() {
        let raw = raw_bounded(&[1, 2, 3, 4, 5], 5);
        // SAFETY: `raw` is a valid bounded sequence instance. Its buffer leaks:
        // the panic skips the free, which is fine in a test.
        let _ = unsafe { DdsBoundedSequence::<i32, BOUND>::clone_from_raw(&raw) };
    }
}
