use crate::{
    entity::{DdsEntity, OwnedEntity, OwnedHandle},
    error::{check, check_entity, retry_while},
    serialization::CdrSerializer,
    write_arena::WriteArena,
    xtypes::MatchedEndpoint,
    DdsResult, DdsType, Listener, Qos,
};
use cyclonedds_rust_sys::*;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::sync::Arc;

/// A typed DDS DataWriter that publishes samples of type `T`.
pub struct DataWriter<T: DdsType> {
    inner: Arc<OwnedEntity>,
    _marker: PhantomData<T>,
}

impl<T: DdsType> DataWriter<T> {
    fn with_native_ptr<R>(
        &self,
        data: &T,
        f: impl FnOnce(*const c_void) -> DdsResult<R>,
    ) -> DdsResult<R> {
        let mut arena = WriteArena::new();
        let ptr = data.write_to_native(&mut arena)?;
        f(ptr)
    }

    /// Create a datawriter for `topic` on `publisher`.
    ///
    /// Both parents are taken by reference. The handle-based form accepted any
    /// `dds_entity_t`, so a `Topic<A>` handle could be passed to a
    /// `DataWriter<B>` -- CycloneDDS would then hand back samples laid out as
    /// `A` while `clone_out` reinterpreted them as `B`. Nothing in the type
    /// system stopped it. `&Topic<T>` does. See [`DataWriter::from_entities`]
    /// for the raw escape hatch.
    pub fn new(publisher: &crate::Publisher, topic: &crate::Topic<T>) -> DdsResult<Self> {
        Self::with_qos_and_listener(publisher, topic, None, None)
    }

    pub fn with_qos(
        publisher: &crate::Publisher,
        topic: &crate::Topic<T>,
        qos: Option<&Qos>,
    ) -> DdsResult<Self> {
        Self::with_qos_and_listener(publisher, topic, qos, None)
    }

    pub fn with_listener(
        publisher: &crate::Publisher,
        topic: &crate::Topic<T>,
        listener: &Listener,
    ) -> DdsResult<Self> {
        Self::with_qos_and_listener(publisher, topic, None, Some(listener))
    }

    pub fn with_qos_and_listener(
        publisher: &crate::Publisher,
        topic: &crate::Topic<T>,
        qos: Option<&Qos>,
        listener: Option<&Listener>,
    ) -> DdsResult<Self> {
        Self::create(
            publisher.entity(),
            topic.entity(),
            qos,
            listener,
            vec![publisher.owned().clone(), topic.owned().clone()],
        )
    }

    /// Create from raw handles.
    ///
    /// # Safety
    ///
    /// Escape hatch for handles obtained outside this crate (FFI interop). The
    /// caller guarantees `topic` really is a topic of type `T` and that both
    /// handles outlive the returned datawriter; neither is checked, and unlike
    /// [`DataWriter::new`] nothing is held alive on your behalf.
    ///
    /// ```compile_fail
    /// use cyclonedds::{DataWriter, DdsTypeDerive};
    ///
    /// #[derive(DdsTypeDerive)]
    /// struct Message { value: i32 }
    ///
    /// let _writer = DataWriter::<Message>::from_entities(1, 2);
    /// ```
    pub unsafe fn from_entities(publisher: dds_entity_t, topic: dds_entity_t) -> DdsResult<Self> {
        unsafe { Self::from_entities_with(publisher, topic, None, None) }
    }

    /// Create from raw handles with QoS and an optional listener.
    ///
    /// # Safety
    ///
    /// The requirements of [`DataWriter::from_entities`] apply unchanged.
    pub unsafe fn from_entities_with(
        publisher: dds_entity_t,
        topic: dds_entity_t,
        qos: Option<&Qos>,
        listener: Option<&Listener>,
    ) -> DdsResult<Self> {
        Self::create(publisher, topic, qos, listener, Vec::new())
    }

    fn create(
        publisher: dds_entity_t,
        topic: dds_entity_t,
        qos: Option<&Qos>,
        listener: Option<&Listener>,
        parents: Vec<Arc<OwnedEntity>>,
    ) -> DdsResult<Self> {
        unsafe {
            let q = qos.map_or(std::ptr::null(), |q| q.as_ptr());
            let l = listener.map_or(std::ptr::null_mut(), |l| l.as_ptr());
            let handle = dds_create_writer(publisher, topic, q, l);
            check_entity(handle)?;
            Ok(DataWriter {
                inner: OwnedEntity::new(handle, "DataWriter", listener.cloned(), parents),
                _marker: PhantomData,
            })
        }
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self, data)))]
    pub fn write(&self, data: &T) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe { check(dds_write(self.entity(), ptr)) })
    }

    /// Write a sample, retrying while the failure is transient.
    ///
    /// A blocking write that times out or runs out of resources is tried
    /// again, at most `max_retries` times; the wait starts at `base_delay_ms`
    /// and doubles up to a second. Any other error -- a bad parameter, a
    /// deleted writer, a sample that does not serialize -- returns at once.
    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self, data)))]
    pub fn write_with_retry(
        &self,
        data: &T,
        max_retries: u32,
        base_delay_ms: u64,
    ) -> DdsResult<()> {
        retry_while(
            max_retries,
            std::time::Duration::from_millis(base_delay_ms),
            |err| err.is_transient(),
            || self.write(data),
        )
    }

    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self, data)))]
    pub fn write_dispose(&self, data: &T) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_writedispose(self.entity(), ptr))
        })
    }

    pub fn register_instance(&self, data: &T) -> DdsResult<dds_instance_handle_t> {
        self.with_native_ptr(data, |ptr| unsafe {
            let mut handle: dds_instance_handle_t = 0;
            check(dds_register_instance(self.entity(), &mut handle, ptr))?;
            Ok(handle)
        })
    }

    pub fn unregister_instance(&self, data: &T) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_unregister_instance(self.entity(), ptr))
        })
    }

    pub fn unregister_instance_handle(&self, handle: dds_instance_handle_t) -> DdsResult<()> {
        unsafe { check(dds_unregister_instance_ih(self.entity(), handle)) }
    }

    pub fn dispose(&self, data: &T) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_dispose(self.entity(), ptr))
        })
    }

    pub fn dispose_instance_handle(&self, handle: dds_instance_handle_t) -> DdsResult<()> {
        unsafe { check(dds_dispose_ih(self.entity(), handle)) }
    }

    pub fn lookup_instance(&self, data: &T) -> dds_instance_handle_t {
        self.with_native_ptr(data, |ptr| unsafe {
            Ok(dds_lookup_instance(self.entity(), ptr))
        })
        .unwrap_or(0)
    }

    pub fn write_ts(&self, data: &T, timestamp: dds_time_t) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_write_ts(self.entity(), ptr, timestamp))
        })
    }

    pub fn write_dispose_ts(&self, data: &T, timestamp: dds_time_t) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_writedispose_ts(self.entity(), ptr, timestamp))
        })
    }

    pub fn write_flush(&self) -> DdsResult<()> {
        unsafe { check(dds_write_flush(self.entity())) }
    }

    pub fn wait_for_acks(&self, timeout: dds_duration_t) -> DdsResult<()> {
        unsafe { check(dds_wait_for_acks(self.entity(), timeout)) }
    }

    pub fn assert_liveliness(&self) -> DdsResult<()> {
        unsafe { check(dds_assert_liveliness(self.entity())) }
    }

    /// Atualiza o QoS do writer em runtime (knobs online: TransportPriority,
    /// LatencyBudget, OwnershipStrength — o conjunto mutável avaliado pelo
    /// decisor de QoS, ver `dds-contract::qos::OnlineKnobs`).
    pub fn set_qos(&self, qos: &crate::Qos) -> DdsResult<()> {
        unsafe { check(dds_set_qos(self.entity(), qos.as_ptr())) }
    }

    pub fn unregister_instance_ts(&self, data: &T, timestamp: dds_time_t) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_unregister_instance_ts(self.entity(), ptr, timestamp))
        })
    }

    pub fn unregister_instance_handle_ts(
        &self,
        handle: dds_instance_handle_t,
        timestamp: dds_time_t,
    ) -> DdsResult<()> {
        unsafe {
            check(dds_unregister_instance_ih_ts(
                self.entity(),
                handle,
                timestamp,
            ))
        }
    }

    pub fn dispose_ts(&self, data: &T, timestamp: dds_time_t) -> DdsResult<()> {
        self.with_native_ptr(data, |ptr| unsafe {
            check(dds_dispose_ts(self.entity(), ptr, timestamp))
        })
    }

    pub fn dispose_instance_handle_ts(
        &self,
        handle: dds_instance_handle_t,
        timestamp: dds_time_t,
    ) -> DdsResult<()> {
        unsafe { check(dds_dispose_ih_ts(self.entity(), handle, timestamp)) }
    }

    // ── Raw CDR write (Part 1.2) ──

    /// Write a sample that has already been serialized to CDR bytes.
    ///
    /// The `data` slice must contain a valid CDR encoding (including the
    /// encoding header) that matches the topic type of this writer.  The
    /// bytes are deserialized into a native sample and then written.
    ///
    /// For a more efficient zero-copy CDR write path, use `dds_writecdr`
    /// directly through the FFI layer.
    pub fn write_cdr(&self, data: &[u8]) -> DdsResult<()> {
        // Deserialize the CDR bytes into a native sample, then write it.
        // This is the safe and portable approach.
        //
        // We try XCDR2 first (for appendable/mutable types), then fall back
        // to XCDR1.
        let sample = crate::serialization::CdrDeserializer::<T>::deserialize(
            data,
            crate::serialization::CdrEncoding::Xcdr2,
        )
        .or_else(|_| {
            crate::serialization::CdrDeserializer::<T>::deserialize(
                data,
                crate::serialization::CdrEncoding::Xcdr1,
            )
        })?;

        self.write(&sample)
    }

    // ── Request Loan for zero-copy writes (Part 1.3) ──

    /// Request a loaned sample buffer from DDS for zero-copy writing.
    ///
    /// Returns a [`WriteLoan`] that holds a pointer to the loaned memory, typed
    /// as [`DdsType::Native`] — the DDS wire-compatible representation of `T`
    /// (for types with `String`/`Vec` fields this is a distinct, smaller struct
    /// with `DdsString`/`DdsSequence` fields; see the trait docs). Populate the
    /// sample via `loan.get_mut()`, then call [`WriteLoan::write`] to publish
    /// it.
    ///
    /// If the loan is dropped without being written, it is automatically
    /// returned to DDS without being published (and any fields already
    /// populated, e.g. a `DdsString`, are dropped correctly first).
    ///
    /// # SAFETY (history)
    ///
    /// Earlier versions of this method zero-initialized and cast the loaned
    /// buffer as `*mut T` directly. That was doubly unsound whenever `T` had
    /// heap-allocated fields: (1) `dds_request_loan` allocates exactly
    /// `T::descriptor_size()` bytes — `size_of::<T::Native>()` — which is
    /// *smaller* than `size_of::<T>()` once `String`(24B)/`Vec` fields are
    /// swapped for `DdsString`(8B)/`DdsSequence`, so zero-initializing
    /// `size_of::<T>()` bytes wrote past the end of the allocation (heap
    /// buffer overflow on every loan, regardless of whether the caller ever
    /// touched a string field); and (2) even with the size fixed, a zeroed
    /// `String`/`Vec` is not a valid bit-pattern, so assigning through
    /// `&mut T` would run `Drop` on an invalid value. Operating on
    /// `T::Native` (whose zero bit-pattern is valid by construction —
    /// `DdsString`/`DdsSequence`'s null/empty state — and whose size matches
    /// exactly what was allocated) fixes both issues. Found while
    /// implementing zero-copy writes for `tese/src/rust`'s `TaskOutput` (3
    /// `String` fields) — see that repo's `OPTIMIZATION_PLAN.md` Fase 4 for
    /// the full writeup.
    ///
    /// Known remaining gap (not a regression, pre-existing and out of scope
    /// for this fix): the derive macro's handling of a `Vec<Composite>` field
    /// uses the inner composite type directly as `DdsSequence<Inner>`'s
    /// element type rather than `<Inner as DdsType>::Native`. This is correct
    /// only when `Inner` has no heap fields of its own (true for every type
    /// this crate currently derives that use nested `Vec<Composite>`). A
    /// nested composite *with* `String`/`Vec` fields inside a `Vec<..>` would
    /// need the same treatment as this fix, recursively.
    pub fn request_loan(&self) -> DdsResult<WriteLoan<T>> {
        unsafe {
            let mut sample_ptr: *mut c_void = std::ptr::null_mut();
            check(dds_request_loan(self.entity(), &mut sample_ptr))?;
            if sample_ptr.is_null() {
                return Err(crate::DdsError::OutOfResources);
            }
            if (sample_ptr as usize) % std::mem::align_of::<T::Native>() != 0 {
                return Err(crate::DdsError::BadParameter(format!(
                    "request_loan returned unaligned sample pointer for {}",
                    T::type_name()
                )));
            }
            // Zero-initialize exactly `size_of::<T::Native>()` bytes — this is
            // what CycloneDDS actually allocated (topic m_size ==
            // T::descriptor_size() == size_of::<T::Native>() by construction)
            // and `T::Native`'s all-zero state is a valid value (DdsString's
            // null pointer, DdsSequence's empty/unreleased state, or plain
            // zero-valid primitives).
            std::ptr::write_bytes(sample_ptr as *mut u8, 0, std::mem::size_of::<T::Native>());
            Ok(WriteLoan {
                sample: NonNull::new(sample_ptr as *mut T::Native)
                    .ok_or(crate::DdsError::OutOfResources)?,
                writer: Arc::clone(&self.inner),
                written: false,
                _marker: PhantomData,
            })
        }
    }

    pub fn matched_subscriptions(&self) -> DdsResult<Vec<dds_instance_handle_t>> {
        unsafe {
            let count = dds_get_matched_subscriptions(self.entity(), std::ptr::null_mut(), 0);
            if count < 0 {
                return Err(crate::DdsError::from(count));
            }
            let count = count as usize;
            if count == 0 {
                return Ok(Vec::new());
            }

            let mut handles = vec![0; count];
            let actual =
                dds_get_matched_subscriptions(self.entity(), handles.as_mut_ptr(), handles.len());
            if actual < 0 {
                return Err(crate::DdsError::from(actual));
            }
            handles.truncate(actual as usize);
            Ok(handles)
        }
    }

    pub fn matched_subscription_endpoints(&self) -> DdsResult<Vec<MatchedEndpoint>> {
        let handles = self.matched_subscriptions()?;
        handles
            .into_iter()
            .map(|handle| MatchedEndpoint::from_subscription(self.entity(), handle))
            .collect()
    }

    /// Get detailed endpoint data for a specific matched subscription.
    pub fn get_matched_subscription_data(
        &self,
        handle: dds_instance_handle_t,
    ) -> DdsResult<MatchedEndpoint> {
        MatchedEndpoint::from_subscription(self.entity(), handle)
    }

    /// Serialize a sample to CDR bytes without writing.
    ///
    /// Convenience wrapper around [`CdrSerializer::serialize`] using XCDR1.
    pub fn serialize(&self, data: &T) -> DdsResult<Vec<u8>> {
        CdrSerializer::serialize(data, crate::serialization::CdrEncoding::Xcdr1)
    }

    /// Serialize a sample to CDR bytes with the specified encoding.
    pub fn serialize_with_encoding(
        &self,
        data: &T,
        encoding: crate::serialization::CdrEncoding,
    ) -> DdsResult<Vec<u8>> {
        CdrSerializer::serialize(data, encoding)
    }

    /// Request a loaned sample buffer and write it asynchronously.
    ///
    /// The `f` closure receives `&mut T::Native` (the wire-compatible
    /// representation — see [`DdsType::Native`]), allowing the caller to
    /// populate it in place. The sample is then published in a single
    /// zero-copy operation.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use cyclonedds::*;
    ///
    /// # #[derive(DdsTypeDerive)]
    /// # struct HelloWorld { id: i32, message: DdsString }
    /// # async fn example(writer: &DataWriter<HelloWorld>) -> DdsResult<()> {
    /// unsafe {
    ///     writer.write_loan_async(|sample| {
    ///         sample.id = 42;
    ///     }).await
    /// }
    /// # }
    /// ```
    #[cfg_attr(feature = "tracing", tracing::instrument(skip(self, f)))]
    ///
    /// # Safety
    ///
    /// The closure must leave every field of `T::Native` in a valid native
    /// representation. In particular, it must not install arbitrary pointers
    /// in optional members or invalid discriminants in DDS enums.
    pub async unsafe fn write_loan_async<F>(&self, f: F) -> DdsResult<()>
    where
        F: FnOnce(&mut T::Native),
    {
        let mut loan = self.request_loan()?;
        f(unsafe { loan.get_mut() });
        WriteLoan::write(loan)
    }
}

impl<T: DdsType> DdsEntity for DataWriter<T> {
    fn entity(&self) -> dds_entity_t {
        self.inner.handle()
    }

    fn get_sertype(&self) -> DdsResult<crate::xtypes::SertypeHandle> {
        crate::xtypes::SertypeHandle::from_entity(self.entity(), Arc::clone(&self.inner))
    }
}

impl<T: DdsType> OwnedHandle for DataWriter<T> {
    fn owned(&self) -> &Arc<OwnedEntity> {
        &self.inner
    }
}

// ---------------------------------------------------------------------------
// WriteLoan  (Part 1.3)
// ---------------------------------------------------------------------------

/// A loaned sample buffer for zero-copy writing.
///
/// Obtain one via [`DataWriter::request_loan`], populate it via
/// [`get_mut`](WriteLoan::get_mut) — which gives you `&mut T::Native`, the
/// wire-compatible representation, not `&mut T` — then call
/// [`write`](WriteLoan::write) to publish it.
///
/// If dropped without calling `write`, any fields already populated (e.g. a
/// `DdsString`) are dropped correctly, and the loan is returned to DDS (the
/// sample is *not* published).
pub struct WriteLoan<T: DdsType> {
    sample: NonNull<T::Native>,
    writer: Arc<OwnedEntity>,
    written: bool,
    _marker: PhantomData<T>,
}

impl<T: DdsType> WriteLoan<T> {
    /// Get a mutable reference to the loaned sample so you can populate it.
    ///
    /// This is `&mut T::Native` (the wire-compatible representation), not
    /// `&mut T` — for a type with `String` fields, populate the corresponding
    /// `DdsString` field via `DdsString::new(..)` instead of assigning a
    /// `String` directly.
    ///
    /// # Safety
    ///
    /// The caller must preserve all invariants of `T::Native`, including
    /// pointer provenance for optional members and valid enum discriminants.
    pub unsafe fn get_mut(&mut self) -> &mut T::Native {
        unsafe { self.sample.as_mut() }
    }

    /// Consume the loan and publish the sample.
    ///
    /// On success the loan is transferred to DDS (no copy needed) — DDS now
    /// owns the buffer and any heap-allocated fields it holds. On failure the
    /// loan is consumed just the same: `dds_write_impl` takes the loan out of
    /// the writer's pool before it tries anything and releases it on every
    /// error path, so the drop that follows must not return it again. (The one
    /// path that leaves the loan alone, a writer handle that is not one, is out
    /// of reach: this value keeps the writer alive.)
    pub fn write(mut loan: Self) -> DdsResult<()> {
        loan.written = true;
        unsafe {
            let ret = dds_write(loan.writer.handle(), loan.sample.as_ptr() as *const c_void);
            check(ret)
        }
    }
}

impl<T: DdsType> Drop for WriteLoan<T> {
    fn drop(&mut self) {
        if !self.written {
            unsafe {
                // SAFETY: do not run T::Native's destructor here, and do
                // not clear the sample either. dds_return_loan releases the
                // sample through the sertype destructor (heap_loan_free ->
                // ddsi_sertype_free_sample with DDS_FREE_ALL), which walks
                // the type's ops and frees every allocation exactly once:
                // inline DdsString/DdsSequence contents (including heap
                // fields nested inside inline composites) and, for
                // OP_FLAG_OPT|OP_FLAG_EXT members, the pointed-to value.
                // Running the Rust destructor first double-frees the inline
                // fields; zeroing the sample afterwards instead leaks the
                // external members, whose pointers it erases before the C
                // walk can see them. Leaving the sample untouched keeps the
                // C side the single owner of the release. If
                // dds_return_loan itself fails, the sample stays registered
                // in the writer's loan pool rather than being freed twice.
                // Return the loan buffer itself.  dds_return_loan expects
                // a *mut *mut c_void array.
                let mut ptr = self.sample.as_ptr() as *mut c_void;
                let _ = dds_return_loan(self.writer.handle(), &mut ptr, 1);
            }
        }
    }
}
