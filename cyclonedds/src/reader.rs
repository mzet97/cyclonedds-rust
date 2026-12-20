use crate::{
    entity::{DdsEntity, OwnedEntity, OwnedHandle},
    error::check_entity,
    serialization::{CdrDeserializer, CdrEncoding, CdrSample},
    xtypes::MatchedEndpoint,
    DdsError, DdsResult, DdsType, Listener, Loan, Qos, Sample,
};
use cyclonedds_rust_sys::*;
use std::marker::PhantomData;
use std::ptr;
use std::sync::Arc;

/// A loan taken by `dds_read`/`dds_take` (and their `*_next` forms), returned
/// to CycloneDDS when dropped.
///
/// Between the read and the return every sample goes through `T::clone_out` --
/// user code for any manual `impl DdsType` -- and a panic there used to skip
/// the return: the batch then stayed in the reader's loan pool (`rd->m_loans`)
/// until the reader was deleted. [`Loan`] already does this for the loan API.
/// The copying paths must not allocate per read, so this type holds a handle,
/// a pointer and a count, and nothing else.
///
/// Returning the loan parks it in the reader's heap-loan cache
/// (`rd->m_heap_loan_cache`), where CycloneDDS keeps returned loans for reuse
/// until the next read completes. That is bounded by one batch and is the same
/// retention a read that returns the loan explicitly leaves behind.
pub(crate) struct LoanGuard {
    reader: dds_entity_t,
    buf: *mut *mut std::ffi::c_void,
    len: i32,
}

impl LoanGuard {
    /// # Safety
    ///
    /// `buf[0..len]` must be exactly what a successful read on `reader` loaned
    /// -- loaned pointers, no gaps before the first null -- and not returned
    /// yet, and `buf` must outlive the guard.
    pub(crate) unsafe fn new(
        reader: dds_entity_t,
        buf: *mut *mut std::ffi::c_void,
        len: usize,
    ) -> Self {
        Self {
            reader,
            buf,
            len: len.min(i32::MAX as usize) as i32,
        }
    }
}

impl Drop for LoanGuard {
    fn drop(&mut self) {
        // The reader is alive: a guard only exists inside a method that holds
        // `&self`. A failure here has nowhere to go -- the explicit return used
        // to discard it too.
        if self.len > 0 {
            unsafe { dds_return_loan(self.reader, self.buf, self.len) };
        }
    }
}
/// A typed DDS DataReader that receives samples of type `T`.
pub struct DataReader<T: DdsType> {
    inner: Arc<OwnedEntity>,
    _marker: PhantomData<T>,
}

impl<T: DdsType> DataReader<T> {
    /// Create a datareader for `topic` on `subscriber`.
    ///
    /// Both parents are taken by reference. The handle-based form accepted any
    /// `dds_entity_t`, so a `Topic<A>` handle could be passed to a
    /// `DataReader<B>` -- CycloneDDS would then hand back samples laid out as
    /// `A` while `clone_out` reinterpreted them as `B`. Nothing in the type
    /// system stopped it. `&Topic<T>` does. See [`DataReader::from_entities`]
    /// for the raw escape hatch.
    pub fn new(subscriber: &crate::Subscriber, topic: &crate::Topic<T>) -> DdsResult<Self> {
        Self::with_qos_and_listener(subscriber, topic, None, None)
    }

    pub fn with_qos(
        subscriber: &crate::Subscriber,
        topic: &crate::Topic<T>,
        qos: Option<&Qos>,
    ) -> DdsResult<Self> {
        Self::with_qos_and_listener(subscriber, topic, qos, None)
    }

    pub fn with_listener(
        subscriber: &crate::Subscriber,
        topic: &crate::Topic<T>,
        listener: &Listener,
    ) -> DdsResult<Self> {
        Self::with_qos_and_listener(subscriber, topic, None, Some(listener))
    }

    pub fn with_qos_and_listener(
        subscriber: &crate::Subscriber,
        topic: &crate::Topic<T>,
        qos: Option<&Qos>,
        listener: Option<&Listener>,
    ) -> DdsResult<Self> {
        Self::create(
            subscriber.entity(),
            topic.entity(),
            qos,
            listener,
            vec![subscriber.owned().clone(), topic.owned().clone()],
        )
    }

    /// Create from raw handles.
    ///
    /// # Safety
    ///
    /// Escape hatch for handles obtained outside this crate (FFI interop). The
    /// caller guarantees `topic` really is a topic of type `T` and that both
    /// handles outlive the returned datareader; neither is checked, and unlike
    /// [`DataReader::new`] nothing is held alive on your behalf.
    ///
    /// ```compile_fail
    /// use cyclonedds::{DataReader, DdsTypeDerive};
    ///
    /// #[derive(DdsTypeDerive)]
    /// struct Message { value: i32 }
    ///
    /// let _reader = DataReader::<Message>::from_entities(1, 2);
    /// ```
    pub unsafe fn from_entities(subscriber: dds_entity_t, topic: dds_entity_t) -> DdsResult<Self> {
        unsafe { Self::from_entities_with(subscriber, topic, None, None) }
    }

    /// Create from raw handles with QoS and an optional listener.
    ///
    /// # Safety
    ///
    /// The requirements of [`DataReader::from_entities`] apply unchanged.
    pub unsafe fn from_entities_with(
        subscriber: dds_entity_t,
        topic: dds_entity_t,
        qos: Option<&Qos>,
        listener: Option<&Listener>,
    ) -> DdsResult<Self> {
        Self::create(subscriber, topic, qos, listener, Vec::new())
    }

    pub(crate) fn create_builtin(
        participant: &crate::DomainParticipant,
        builtin_topic: dds_entity_t,
        qos: Option<&Qos>,
    ) -> DdsResult<Self> {
        Self::create(
            participant.entity(),
            builtin_topic,
            qos,
            None,
            vec![participant.owned().clone()],
        )
    }

    fn create(
        subscriber: dds_entity_t,
        topic: dds_entity_t,
        qos: Option<&Qos>,
        listener: Option<&Listener>,
        parents: Vec<Arc<OwnedEntity>>,
    ) -> DdsResult<Self> {
        unsafe {
            let q = qos.map_or(std::ptr::null(), |q| q.as_ptr());
            let l = listener.map_or(std::ptr::null_mut(), |l| l.as_ptr());
            let handle = dds_create_reader(subscriber, topic, q, l);
            check_entity(handle)?;
            Ok(DataReader {
                inner: OwnedEntity::new(handle, "DataReader", listener.cloned(), parents),
                _marker: PhantomData,
            })
        }
    }

    // ── Existing Vec<T>-returning methods (kept for backward compat) ──

    /// Reads the samples in the reader's history, oldest first, at most 256
    /// per call, and marks them read.
    ///
    /// A sample that was read before comes back again: CycloneDDS reads every
    /// sample state when a read comes without a mask, and this one passes
    /// none. [`DataReader::read_next`] and [`DataReader::read_mask`] with
    /// `cyclonedds_rust_sys::DDS_NOT_READ_SAMPLE_STATE` are the ones that skip
    /// them.
    ///
    /// A sample that cannot be converted is skipped, not an error.
    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self)))]
    pub fn read(&self) -> DdsResult<Vec<T>> {
        self.read_impl(false)
    }

    /// Removes the samples in the reader's history, oldest first, at most 256
    /// per call, whatever their state. A sample that cannot be converted is
    /// skipped, not an error.
    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self)))]
    pub fn take(&self) -> DdsResult<Vec<T>> {
        self.read_impl(true)
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self)))]
    fn read_impl(&self, take: bool) -> DdsResult<Vec<T>> {
        const MAX_SAMPLES: usize = 256;
        unsafe {
            // Stack-allocated batch buffers avoid ~18 KiB of heap allocation
            // and zero-initialization on every `read()`/`take()` call.
            let mut samples: [*mut std::ffi::c_void; MAX_SAMPLES] = [ptr::null_mut(); MAX_SAMPLES];
            let mut infos: [std::mem::MaybeUninit<dds_sample_info>; MAX_SAMPLES] =
                [const { std::mem::MaybeUninit::uninit() }; MAX_SAMPLES];

            let n = if take {
                dds_take(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    MAX_SAMPLES,
                    MAX_SAMPLES as u32,
                )
            } else {
                dds_read(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    MAX_SAMPLES,
                    MAX_SAMPLES as u32,
                )
            };

            if n < 0 {
                return Err(DdsError::from(n));
            }
            let n = (n as usize).min(MAX_SAMPLES);
            // Declared after the buffers, so it is dropped before them.
            // SAFETY: `samples[0..n]` are the pointers `dds_read`/`dds_take`
            // just loaned, not yet returned.
            let _loan = LoanGuard::new(self.entity(), samples.as_mut_ptr(), n);

            let mut result = Vec::with_capacity(n);
            for i in 0..n {
                // SAFETY: CycloneDDS initializes `infos[0..n]` on a successful read/take.
                let info = infos[i].assume_init_ref();
                if info.valid_data && !samples[i].is_null() {
                    // An undecodable sample -- a union whose discriminator is not
                    // a declared case, say -- is skipped rather than failing the
                    // whole batch: one bad peer must not stop delivery of
                    // everything else.
                    match T::clone_out(samples[i] as *const T) {
                        Ok(data) => result.push(data),
                        Err(_e) => {
                            #[cfg(feature = "tracing")]
                            tracing::warn!(error = %_e, "skipping undecodable sample");
                        }
                    }
                }
            }

            Ok(result)
        }
    }

    // ── Zero-copy Loan<T>-returning methods ──

    /// Zero-copy read: the samples in the reader's history, oldest first, at
    /// most 256 per call, marked read. Returns a `Loan<T>` that auto-returns
    /// the loan on drop. What was read before comes back again, as in
    /// [`DataReader::read`].
    pub fn read_loan(&self) -> DdsResult<Loan<'_, T>> {
        self.loan_impl(false, 0, 0, false, false)
    }

    /// Zero-copy take: removes the samples in the reader's history, oldest
    /// first, at most 256 per call, whatever their state. Returns a `Loan<T>`
    /// that auto-returns the loan on drop.
    pub fn take_loan(&self) -> DdsResult<Loan<'_, T>> {
        self.loan_impl(true, 0, 0, false, false)
    }

    /// Read for one instance: its samples in the history, oldest first, at
    /// most 256 per call, marked read. A call that wants the current state of
    /// the instance can be repeated -- what was read before comes back again,
    /// as in [`DataReader::read`].
    pub fn read_instance(&self, handle: dds_instance_handle_t) -> DdsResult<Loan<'_, T>> {
        self.loan_impl(false, handle, 0, true, false)
    }

    /// Take for one instance: removes its samples in the history, whatever
    /// their state.
    pub fn take_instance(&self, handle: dds_instance_handle_t) -> DdsResult<Loan<'_, T>> {
        self.loan_impl(true, handle, 0, true, false)
    }

    /// Read samples matching the given state mask (zero-copy).
    pub fn read_mask(&self, mask: u32) -> DdsResult<Loan<'_, T>> {
        self.loan_impl(false, 0, mask, false, true)
    }

    /// Take samples matching the given state mask (zero-copy).
    pub fn take_mask(&self, mask: u32) -> DdsResult<Loan<'_, T>> {
        self.loan_impl(true, 0, mask, false, true)
    }

    /// Peek (non-consuming read) — does not change sample state.
    pub fn peek(&self) -> DdsResult<Loan<'_, T>> {
        self.peek_impl(0, 0, false, false)
    }

    /// Peek for a specific instance handle.
    pub fn peek_instance(&self, handle: dds_instance_handle_t) -> DdsResult<Loan<'_, T>> {
        self.peek_impl(handle, 0, true, false)
    }

    /// Peek with state mask filter.
    pub fn peek_mask(&self, mask: u32) -> DdsResult<Loan<'_, T>> {
        self.peek_impl(0, mask, false, true)
    }

    fn loan_impl(
        &self,
        take: bool,
        handle: dds_instance_handle_t,
        mask: u32,
        use_instance: bool,
        use_mask: bool,
    ) -> DdsResult<Loan<'_, T>> {
        unsafe {
            let max_samples: usize = 256;
            let mut samples: Vec<*mut std::ffi::c_void> = vec![ptr::null_mut(); max_samples];
            let mut infos: Vec<dds_sample_info_t> = vec![std::mem::zeroed(); max_samples];

            let n = if use_instance && take {
                dds_take_instance(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    handle,
                )
            } else if use_instance {
                dds_read_instance(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    handle,
                )
            } else if use_mask && take {
                dds_take_mask(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    mask,
                )
            } else if use_mask {
                dds_read_mask(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    mask,
                )
            } else if take {
                dds_take(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                )
            } else {
                dds_read(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                )
            };

            if n < 0 {
                return Err(DdsError::from(n));
            }
            let n = (n as usize).min(max_samples);

            Ok(Loan::new(samples, infos, n, self))
        }
    }

    fn peek_impl(
        &self,
        handle: dds_instance_handle_t,
        mask: u32,
        use_instance: bool,
        use_mask: bool,
    ) -> DdsResult<Loan<'_, T>> {
        unsafe {
            let max_samples: usize = 256;
            let mut samples: Vec<*mut std::ffi::c_void> = vec![ptr::null_mut(); max_samples];
            let mut infos: Vec<dds_sample_info_t> = vec![std::mem::zeroed(); max_samples];

            let n = if use_instance && use_mask {
                dds_peek_instance_mask(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    handle,
                    mask,
                )
            } else if use_instance {
                dds_peek_instance(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    handle,
                )
            } else if use_mask {
                dds_peek_mask(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                    mask,
                )
            } else {
                dds_peek(
                    self.entity(),
                    samples.as_mut_ptr(),
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    max_samples,
                    max_samples as u32,
                )
            };

            if n < 0 {
                return Err(DdsError::from(n));
            }
            let n = (n as usize).min(max_samples);

            Ok(Loan::new(samples, infos, n, self))
        }
    }

    /// Read the next unread sample (equivalent to `dds_read_next`).
    pub fn read_next(&self) -> DdsResult<Option<Sample<T>>> {
        unsafe {
            let mut sample: *mut std::ffi::c_void = ptr::null_mut();
            let mut info: dds_sample_info_t = std::mem::zeroed();
            let n = dds_read_next(
                self.entity(),
                &mut sample,
                &mut info as *mut dds_sample_info_t,
            );
            if n < 0 {
                return Err(DdsError::from(n));
            }
            if n == 0 {
                return Ok(None);
            }
            // SAFETY: `dds_read_next` loaned exactly one sample into `sample`.
            let _loan = LoanGuard::new(self.entity(), &mut sample, 1);
            if !info.valid_data || sample.is_null() {
                return Ok(None);
            }
            let data = T::clone_out(sample as *const T)?;
            Ok(Some(Sample { data, info }))
        }
    }

    /// Take the next unread sample (equivalent to `dds_take_next`).
    pub fn take_next(&self) -> DdsResult<Option<Sample<T>>> {
        unsafe {
            let mut sample: *mut std::ffi::c_void = ptr::null_mut();
            let mut info: dds_sample_info_t = std::mem::zeroed();
            let n = dds_take_next(
                self.entity(),
                &mut sample,
                &mut info as *mut dds_sample_info_t,
            );
            if n < 0 {
                return Err(DdsError::from(n));
            }
            if n == 0 {
                return Ok(None);
            }
            // SAFETY: `dds_take_next` loaned exactly one sample into `sample`.
            let _loan = LoanGuard::new(self.entity(), &mut sample, 1);
            if !info.valid_data || sample.is_null() {
                return Ok(None);
            }
            let data = T::clone_out(sample as *const T)?;
            Ok(Some(Sample { data, info }))
        }
    }

    // ── Instance management ──

    /// Resolve the instance handle for the given sample's key.
    ///
    /// Routes through [`crate::DdsType::write_to_native`] like every writer-side
    /// method: CycloneDDS reads the key at the *native* offsets, so passing
    /// `&T` directly made it interpret the middle of a Rust `String` as a
    /// `char*` (`strlen` over an arbitrary address). Mirrors
    /// [`DataWriter::lookup_instance`](crate::DataWriter::lookup_instance),
    /// including returning `0` when the sample cannot be converted.
    pub fn lookup_instance(&self, data: &T) -> dds_instance_handle_t {
        let mut arena = crate::write_arena::WriteArena::new();
        match data.write_to_native(&mut arena) {
            Ok(ptr) => unsafe { dds_lookup_instance(self.entity(), ptr) },
            Err(_) => 0,
        }
    }

    /// Recover the key fields of an instance as an owned `T`.
    ///
    /// CycloneDDS writes the key using the topic descriptor's layout — that is
    /// `T::Native`, whose size is what `descriptor_size()` reports. The buffer
    /// is therefore a `MaybeUninit<T::Native>` (any bit pattern is legal there)
    /// and is converted with [`crate::DdsType::clone_out`]. The previous
    /// `let mut data: T = mem::zeroed()` was invalid three ways over: an
    /// all-zero `String`/`Vec` violates the `NonNull` niche inside it (rustc
    /// rejects it outright in debug builds), the buffer was sized
    /// `size_of::<T>()` rather than the native size, and the returned value
    /// would have been freed by Rust over `ddsrt_malloc`-owned memory.
    pub fn instance_get_key(&self, ih: dds_instance_handle_t) -> DdsResult<T> {
        unsafe {
            let mut native = std::mem::MaybeUninit::<T::Native>::zeroed();
            let ret = dds_instance_get_key(
                self.entity(),
                ih,
                native.as_mut_ptr() as *mut std::ffi::c_void,
            );
            crate::error::check(ret)?;
            let out = T::clone_out(native.as_ptr() as *const T);
            // Drop the temporary native key sample so any CycloneDDS-allocated
            // key fields (e.g. `DdsString`/`DdsSequence`) are freed cleanly;
            // untouched non-key fields remain zeroed (valid no-op on Drop).
            std::ptr::drop_in_place(native.as_mut_ptr());
            out
        }
    }

    pub fn wait_for_historical_data(&self, timeout: dds_duration_t) -> DdsResult<()> {
        unsafe { crate::error::check(dds_reader_wait_for_historical_data(self.entity(), timeout)) }
    }

    // ── Raw CDR read/take (Part 1.2) ──

    /// Read samples as raw CDR bytes.
    ///
    /// Returns [`CdrSample`]s containing the serialized data and sample info.
    /// The samples remain in the reader history cache (state is updated).
    pub fn read_cdr(&self) -> DdsResult<Vec<CdrSample>> {
        self.cdr_impl(false, 0, 0, false, false)
    }

    /// Take samples as raw CDR bytes.
    ///
    /// Like [`read_cdr`](Self::read_cdr) but removes the samples from the
    /// reader history cache.
    pub fn take_cdr(&self) -> DdsResult<Vec<CdrSample>> {
        self.cdr_impl(true, 0, 0, false, false)
    }

    /// Read raw CDR samples for a specific instance.
    pub fn read_cdr_instance(&self, handle: dds_instance_handle_t) -> DdsResult<Vec<CdrSample>> {
        self.cdr_impl(false, handle, 0, true, false)
    }

    /// Take raw CDR samples for a specific instance.
    pub fn take_cdr_instance(&self, handle: dds_instance_handle_t) -> DdsResult<Vec<CdrSample>> {
        self.cdr_impl(true, handle, 0, true, false)
    }

    /// Read raw CDR samples matching the given state mask.
    pub fn read_cdr_mask(&self, mask: u32) -> DdsResult<Vec<CdrSample>> {
        self.cdr_impl(false, 0, mask, false, true)
    }

    /// Take raw CDR samples matching the given state mask.
    pub fn take_cdr_mask(&self, mask: u32) -> DdsResult<Vec<CdrSample>> {
        self.cdr_impl(true, 0, mask, false, true)
    }

    fn cdr_impl(
        &self,
        take: bool,
        handle: dds_instance_handle_t,
        mask: u32,
        use_instance: bool,
        use_mask: bool,
    ) -> DdsResult<Vec<CdrSample>> {
        unsafe {
            let max_samples: usize = 256;
            let mut buf: Vec<*mut ddsi_serdata> = vec![std::ptr::null_mut(); max_samples];
            let mut infos: Vec<dds_sample_info_t> = vec![std::mem::zeroed(); max_samples];

            let n = if use_instance && take {
                dds_takecdr_instance(
                    self.entity(),
                    buf.as_mut_ptr(),
                    max_samples as u32,
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    handle,
                    mask,
                )
            } else if use_instance {
                dds_readcdr_instance(
                    self.entity(),
                    buf.as_mut_ptr(),
                    max_samples as u32,
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    handle,
                    mask,
                )
            } else if use_mask && take {
                dds_takecdr(
                    self.entity(),
                    buf.as_mut_ptr(),
                    max_samples as u32,
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    mask,
                )
            } else if use_mask {
                dds_readcdr(
                    self.entity(),
                    buf.as_mut_ptr(),
                    max_samples as u32,
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    mask,
                )
            } else if take {
                dds_takecdr(
                    self.entity(),
                    buf.as_mut_ptr(),
                    max_samples as u32,
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    0,
                )
            } else {
                dds_readcdr(
                    self.entity(),
                    buf.as_mut_ptr(),
                    max_samples as u32,
                    infos.as_mut_ptr() as *mut dds_sample_info_t,
                    0,
                )
            };

            if n < 0 {
                return Err(DdsError::from(n));
            }
            let n = (n as usize).min(max_samples);

            let mut result = Vec::with_capacity(n);
            for i in 0..n {
                let sd = buf[i];
                if sd.is_null() || !infos[i].valid_data {
                    if !sd.is_null() {
                        ddsi_serdata_unref(sd);
                    }
                    continue;
                }

                let size = ddsi_serdata_size(sd) as usize;
                let mut data = vec![0u8; size];
                ddsi_serdata_to_ser(sd, 0, size, data.as_mut_ptr() as *mut std::ffi::c_void);

                ddsi_serdata_unref(sd);

                result.push(CdrSample {
                    data,
                    info: infos[i],
                });
            }

            Ok(result)
        }
    }

    /// Deserialize CDR bytes into a typed sample.
    ///
    /// Convenience wrapper around [`CdrDeserializer::deserialize`].
    pub fn deserialize_cdr(&self, data: &[u8], encoding: CdrEncoding) -> DdsResult<T> {
        CdrDeserializer::<T>::deserialize(data, encoding)
    }

    pub fn matched_publications(&self) -> DdsResult<Vec<dds_instance_handle_t>> {
        unsafe {
            let count = dds_get_matched_publications(self.entity(), std::ptr::null_mut(), 0);
            if count < 0 {
                return Err(DdsError::from(count));
            }
            let count = count as usize;
            if count == 0 {
                return Ok(Vec::new());
            }

            let mut handles = vec![0; count];
            let actual =
                dds_get_matched_publications(self.entity(), handles.as_mut_ptr(), handles.len());
            if actual < 0 {
                return Err(DdsError::from(actual));
            }
            handles.truncate(actual as usize);
            Ok(handles)
        }
    }

    pub fn matched_publication_endpoints(&self) -> DdsResult<Vec<MatchedEndpoint>> {
        let handles = self.matched_publications()?;
        handles
            .into_iter()
            .map(|handle| MatchedEndpoint::from_publication(self.entity(), handle))
            .collect()
    }

    /// Get detailed endpoint data for a specific matched publication.
    pub fn get_matched_publication_data(
        &self,
        handle: dds_instance_handle_t,
    ) -> DdsResult<MatchedEndpoint> {
        MatchedEndpoint::from_publication(self.entity(), handle)
    }
}

impl<T: DdsType> DdsEntity for DataReader<T> {
    fn entity(&self) -> dds_entity_t {
        self.inner.handle()
    }

    fn get_sertype(&self) -> DdsResult<crate::xtypes::SertypeHandle> {
        crate::xtypes::SertypeHandle::from_entity(self.entity(), Arc::clone(&self.inner))
    }
}

impl<T: DdsType> OwnedHandle for DataReader<T> {
    fn owned(&self) -> &Arc<OwnedEntity> {
        &self.inner
    }
}
