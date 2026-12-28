use crate::{DdsError, DdsResult};
use cyclonedds_rust_sys::{dds_string_dup, dds_string_free};
use std::ffi::{CStr, CString};
use std::fmt;
use std::os::raw::c_char;

#[repr(transparent)]
pub struct DdsString {
    ptr: *mut c_char,
}

impl DdsString {
    pub fn new(value: impl AsRef<str>) -> DdsResult<Self> {
        let value = value.as_ref();
        let bytes = value.as_bytes();
        if bytes.contains(&0) {
            return Err(DdsError::BadParameter(
                "DDS strings cannot contain interior NUL bytes".into(),
            ));
        }

        // `dds_string_dup` needs a NUL-terminated string. For the common case
        // (short string) the NUL comes from a stack buffer, which avoids the
        // `CString` malloc/free pair: measured here, `to_native_value` of a
        // type with four `String` fields cost ~120 ns and four allocations
        // from the global allocator, one per `CString`. Longer strings still
        // use `CString`, where the allocation is already dominated by the
        // copy.
        const STACK: usize = 256;
        let mut stack = [0u8; STACK];
        let owned;
        let c_ptr: *const c_char = if bytes.len() < STACK {
            stack[..bytes.len()].copy_from_slice(bytes);
            stack.as_ptr() as *const c_char
        } else {
            owned = CString::new(value).map_err(|_| {
                DdsError::BadParameter("DDS strings cannot contain interior NUL bytes".into())
            })?;
            owned.as_ptr()
        };

        // SAFETY: `c_ptr` points to NUL-terminated bytes that stay valid until
        // this function returns (`stack` or `owned`, both alive in scope).
        // `dds_string_dup` only reads up to the NUL and returns its own copy,
        // so the source buffer can be dropped right after.
        let ptr = unsafe { dds_string_dup(c_ptr) };
        if ptr.is_null() {
            return Err(DdsError::OutOfMemory);
        }
        Ok(Self { ptr })
    }

    pub const fn null() -> Self {
        Self {
            ptr: std::ptr::null_mut(),
        }
    }

    pub fn is_null(&self) -> bool {
        self.ptr.is_null()
    }

    /// The string as a C pointer, valid for as long as the `DdsString` is.
    ///
    /// Read-only: writing through it is undefined, as it is through the
    /// pointer [`std::ffi::CStr::as_ptr`] returns.
    pub fn as_ptr(&self) -> *const c_char {
        self.ptr.cast_const()
    }

    pub fn to_string_lossy(&self) -> String {
        if self.ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(self.ptr).to_string_lossy().into_owned() }
    }
}

impl Default for DdsString {
    fn default() -> Self {
        Self::new("").expect("failed to allocate empty DDS string")
    }
}

impl Clone for DdsString {
    fn clone(&self) -> Self {
        if self.ptr.is_null() {
            return Self::null();
        }
        let ptr = unsafe { dds_string_dup(self.ptr.cast_const()) };
        assert!(
            !ptr.is_null(),
            "failed to clone DDS string: CycloneDDS returned null"
        );
        Self { ptr }
    }
}

impl Drop for DdsString {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { dds_string_free(self.ptr) };
            self.ptr = std::ptr::null_mut();
        }
    }
}

impl fmt::Debug for DdsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DdsString")
            .field(&self.to_string_lossy())
            .finish()
    }
}

impl fmt::Display for DdsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_lossy())
    }
}

impl PartialEq for DdsString {
    fn eq(&self, other: &Self) -> bool {
        self.to_string_lossy() == other.to_string_lossy()
    }
}

impl Eq for DdsString {}

impl core::str::FromStr for DdsString {
    type Err = DdsError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<&str> for DdsString {
    type Error = DdsError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<String> for DdsString {
    type Error = DdsError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

// SAFETY: the string owns its buffer (`dds_string_dup`, freed in `Drop`),
// so moving it moves the only owner. Sharing it is sound under the
// contract of `as_ptr`: the pointer is read-only.
unsafe impl Send for DdsString {}
unsafe impl Sync for DdsString {}
