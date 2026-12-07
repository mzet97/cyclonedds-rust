use crate::{
    entity::{DdsEntity, OwnedHandle},
    error::check,
    qos::Qos,
    DdsError, DdsResult, TopicKeyDescriptor, UntypedTopic, DDS_OP_MASK_CONST,
    DDS_OP_SUBTYPE_MASK_CONST, DDS_OP_TYPE_MASK_CONST, OP_ADR, OP_DLC, OP_FLAG_EXT, OP_FLAG_KEY,
    OP_FLAG_MU, OP_FLAG_OPT, OP_JEQ4, OP_KOF, OP_MID, OP_RTS, SUBTYPE_BSQ, SUBTYPE_BST,
    SUBTYPE_ENU, SUBTYPE_SEQ, SUBTYPE_STU, TYPE_1BY, TYPE_2BY, TYPE_4BY, TYPE_8BY, TYPE_ARR,
    TYPE_BSQ, TYPE_BST, TYPE_ENU, TYPE_EXT, TYPE_SEQ, TYPE_STR, TYPE_UNI,
};
use cyclonedds_rust_sys::*;
use std::ffi::CStr;

pub struct TypeInfo {
    ptr: *mut dds_typeinfo_t,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeIncludeDeps {
    Ignore,
    Include,
}

impl TypeIncludeDeps {
    fn as_raw(self) -> ddsi_type_include_deps_t {
        match self {
            Self::Ignore => DDSI_TYPE_IGNORE_DEPS,
            Self::Include => DDSI_TYPE_INCLUDE_DEPS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeIdKind {
    Minimal,
    Complete,
    PlainCollectionMinimal,
    PlainCollectionComplete,
    FullyDescriptive,
    Invalid,
}

pub struct TypeIdRef<'a> {
    ptr: *const dds_typeid_t,
    _marker: std::marker::PhantomData<&'a TypeInfo>,
}

pub struct OwnedTypeId {
    ptr: *mut dds_typeid_t,
}

impl TypeIdRef<'_> {
    pub fn as_ptr(&self) -> *const dds_typeid_t {
        self.ptr
    }

    pub fn equals(&self, other: &TypeIdRef<'_>) -> bool {
        unsafe { ddsi_typeid_compare(self.ptr, other.ptr) == 0 }
    }

    pub fn is_none(&self) -> bool {
        unsafe { ddsi_typeid_is_none(self.ptr) }
    }

    pub fn is_hash(&self) -> bool {
        unsafe { ddsi_typeid_is_hash(self.ptr) }
    }

    pub fn is_minimal(&self) -> bool {
        unsafe { ddsi_typeid_is_minimal(self.ptr) }
    }

    pub fn is_complete(&self) -> bool {
        unsafe { ddsi_typeid_is_complete(self.ptr) }
    }

    pub fn is_fully_descriptive(&self) -> bool {
        unsafe { ddsi_typeid_is_fully_descriptive(self.ptr) }
    }

    pub fn kind(&self) -> TypeIdKind {
        match unsafe { ddsi_typeid_kind(self.ptr) } {
            DDSI_TYPEID_KIND_MINIMAL => TypeIdKind::Minimal,
            DDSI_TYPEID_KIND_COMPLETE => TypeIdKind::Complete,
            DDSI_TYPEID_KIND_PLAIN_COLLECTION_MINIMAL => TypeIdKind::PlainCollectionMinimal,
            DDSI_TYPEID_KIND_PLAIN_COLLECTION_COMPLETE => TypeIdKind::PlainCollectionComplete,
            DDSI_TYPEID_KIND_FULLY_DESCRIPTIVE => TypeIdKind::FullyDescriptive,
            _ => TypeIdKind::Invalid,
        }
    }

    pub fn resolve_type_object(
        &self,
        participant: &crate::DomainParticipant,
        timeout: dds_duration_t,
    ) -> DdsResult<TypeObject> {
        TypeObject::from_entity_type_id(participant.entity(), self.ptr, timeout)
    }

    pub fn equivalence_hash(&self) -> [u8; 14] {
        let mut hash = [0u8; 14];
        unsafe { ddsi_typeid_get_equivalence_hash(self.ptr, &mut hash) };
        hash
    }

    pub fn display_string(&self) -> String {
        let mut buf = ddsi_typeid_str { str_: [0; 50] };
        let ptr = unsafe { ddsi_make_typeid_str(&mut buf, self.ptr) };
        if ptr.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned()
        }
    }

    pub fn to_owned_type_id(&self) -> DdsResult<OwnedTypeId> {
        let ptr = unsafe { ddsi_typeid_dup(self.ptr) };
        if ptr.is_null() {
            Err(DdsError::OutOfResources)
        } else {
            Ok(OwnedTypeId { ptr })
        }
    }
}

impl OwnedTypeId {
    pub fn as_ptr(&self) -> *const dds_typeid_t {
        self.ptr.cast_const()
    }

    pub fn equals_ref(&self, other: &TypeIdRef<'_>) -> bool {
        unsafe { ddsi_typeid_compare(self.as_ptr(), other.as_ptr()) == 0 }
    }

    pub fn equals(&self, other: &OwnedTypeId) -> bool {
        unsafe { ddsi_typeid_compare(self.as_ptr(), other.as_ptr()) == 0 }
    }

    pub fn is_none(&self) -> bool {
        unsafe { ddsi_typeid_is_none(self.as_ptr()) }
    }

    pub fn is_hash(&self) -> bool {
        unsafe { ddsi_typeid_is_hash(self.as_ptr()) }
    }

    pub fn is_minimal(&self) -> bool {
        unsafe { ddsi_typeid_is_minimal(self.as_ptr()) }
    }

    pub fn is_complete(&self) -> bool {
        unsafe { ddsi_typeid_is_complete(self.as_ptr()) }
    }

    pub fn is_fully_descriptive(&self) -> bool {
        unsafe { ddsi_typeid_is_fully_descriptive(self.as_ptr()) }
    }

    pub fn kind(&self) -> TypeIdKind {
        match unsafe { ddsi_typeid_kind(self.as_ptr()) } {
            DDSI_TYPEID_KIND_MINIMAL => TypeIdKind::Minimal,
            DDSI_TYPEID_KIND_COMPLETE => TypeIdKind::Complete,
            DDSI_TYPEID_KIND_PLAIN_COLLECTION_MINIMAL => TypeIdKind::PlainCollectionMinimal,
            DDSI_TYPEID_KIND_PLAIN_COLLECTION_COMPLETE => TypeIdKind::PlainCollectionComplete,
            DDSI_TYPEID_KIND_FULLY_DESCRIPTIVE => TypeIdKind::FullyDescriptive,
            _ => TypeIdKind::Invalid,
        }
    }

    pub fn equivalence_hash(&self) -> [u8; 14] {
        let mut hash = [0u8; 14];
        unsafe { ddsi_typeid_get_equivalence_hash(self.as_ptr(), &mut hash) };
        hash
    }

    pub fn display_string(&self) -> String {
        let mut buf = ddsi_typeid_str { str_: [0; 50] };
        let ptr = unsafe { ddsi_make_typeid_str(&mut buf, self.as_ptr()) };
        if ptr.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned()
        }
    }

    pub fn resolve_type_object(
        &self,
        participant: &crate::DomainParticipant,
        timeout: dds_duration_t,
    ) -> DdsResult<TypeObject> {
        TypeObject::from_entity_type_id(participant.entity(), self.as_ptr(), timeout)
    }
}

impl Drop for OwnedTypeId {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ddsi_typeid_fini(self.ptr);
                dds_free(self.ptr.cast());
            }
        }
    }
}

pub struct SertypeHandle {
    ptr: *mut ddsi_sertype,
    /// Retains the originating entity (and transitively its DomainParticipant)
    /// so `gv->sertypes_lock` stays alive until `SertypeHandle::drop` runs
    /// `ddsi_sertype_unref`.
    _owner: Option<std::sync::Arc<crate::entity::OwnedEntity>>,
}

pub struct OwnedSertype {
    ptr: *mut ddsi_sertype,
    _owner: Option<std::sync::Arc<crate::entity::OwnedEntity>>,
}

impl SertypeHandle {
    pub(crate) fn from_raw(ptr: *const ddsi_sertype) -> DdsResult<Self> {
        Self::from_raw_with_owner(ptr, None)
    }

    pub(crate) fn from_raw_with_owner(
        ptr: *const ddsi_sertype,
        owner: Option<std::sync::Arc<crate::entity::OwnedEntity>>,
    ) -> DdsResult<Self> {
        if ptr.is_null() {
            return Err(DdsError::Other("CycloneDDS returned null sertype".into()));
        }
        // SAFETY: `dds_get_entity_sertype` returns a borrowed pointer valid while
        // the calling entity is alive; incrementing its refcount here and
        // retaining `owner` keeps both the sertype and its domain `gv` alive
        // until `SertypeHandle::drop` calls `ddsi_sertype_unref`.
        let owned = unsafe { ddsi_sertype_ref(ptr) };
        if owned.is_null() {
            Err(DdsError::OutOfResources)
        } else {
            Ok(Self {
                ptr: owned,
                _owner: owner,
            })
        }
    }

    pub(crate) fn from_entity(
        entity: dds_entity_t,
        owner: std::sync::Arc<crate::entity::OwnedEntity>,
    ) -> DdsResult<Self> {
        let mut ptr = std::ptr::null();
        // SAFETY: `entity` is kept alive by `owner`; CycloneDDS writes the
        // borrowed sertype pointer into `ptr` on success.
        unsafe { check(dds_get_entity_sertype(entity, &mut ptr))? };
        Self::from_raw_with_owner(ptr, Some(owner))
    }

    pub fn as_ptr(&self) -> *const ddsi_sertype {
        self.ptr.cast_const()
    }

    pub fn hash(&self) -> u32 {
        unsafe { ddsi_sertype_hash(self.ptr) }
    }

    pub fn equals(&self, other: &SertypeHandle) -> bool {
        unsafe { ddsi_sertype_equal(self.ptr, other.ptr) }
    }

    pub fn clone_ref(&self) -> DdsResult<OwnedSertype> {
        let ptr = unsafe { ddsi_sertype_ref(self.ptr) };
        if ptr.is_null() {
            Err(DdsError::OutOfResources)
        } else {
            Ok(OwnedSertype {
                ptr,
                _owner: self._owner.clone(),
            })
        }
    }

    pub fn create_topic(
        &self,
        participant: &crate::DomainParticipant,
        name: &str,
        qos: Option<&Qos>,
    ) -> DdsResult<UntypedTopic> {
        self.clone_ref()?.create_topic(participant, name, qos)
    }
}

impl Drop for SertypeHandle {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: `self.ptr` owns a CycloneDDS sertype reference acquired in `from_raw`.
            unsafe { ddsi_sertype_unref(self.ptr) };
        }
    }
}

impl OwnedSertype {
    pub fn as_ptr(&self) -> *const ddsi_sertype {
        self.ptr.cast_const()
    }

    pub fn hash(&self) -> u32 {
        unsafe { ddsi_sertype_hash(self.ptr) }
    }

    pub fn equals(&self, other: &SertypeHandle) -> bool {
        unsafe { ddsi_sertype_equal(self.ptr, other.as_ptr()) }
    }

    pub fn create_topic(
        mut self,
        participant: &crate::DomainParticipant,
        name: &str,
        qos: Option<&Qos>,
    ) -> DdsResult<UntypedTopic> {
        let name = std::ffi::CString::new(name)
            .map_err(|_| DdsError::BadParameter("topic name contains null".into()))?;
        let mut sertype = self.ptr;
        let handle = unsafe {
            dds_create_topic_sertype(
                participant.entity(),
                name.as_ptr(),
                &mut sertype,
                qos.map_or(std::ptr::null(), |q| q.as_ptr()),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        crate::error::check_entity(handle)?;
        self.ptr = std::ptr::null_mut();
        Ok(UntypedTopic::adopt(
            handle,
            vec![participant.owned().clone()],
        ))
    }
}

impl Drop for OwnedSertype {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { ddsi_sertype_unref(self.ptr) };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindScope {
    Global,
    LocalDomain,
    Participant,
}

impl FindScope {
    pub(crate) fn as_raw(self) -> dds_find_scope_t {
        match self {
            Self::Global => dds_find_scope_DDS_FIND_SCOPE_GLOBAL,
            Self::LocalDomain => dds_find_scope_DDS_FIND_SCOPE_LOCAL_DOMAIN,
            Self::Participant => dds_find_scope_DDS_FIND_SCOPE_PARTICIPANT,
        }
    }
}

/// Sole owner of a `dds_topic_descriptor_t`, released once the last
/// [`TopicDescriptor`] handle to it is dropped.
///
/// `TopicDescriptor` used to hold the raw pointer directly while implementing
/// *both* a `Clone` that copied that pointer verbatim and a `Drop` that called
/// `dds_delete_topic_descriptor` on it. Two clones therefore owned the same
/// allocation: the second drop was a double free and any access after the first
/// drop a use-after-free. Nothing in this repository cloned one, so it never
/// fired here — but `Clone` is public API.
struct DescriptorOwner {
    ptr: *mut dds_topic_descriptor_t,
}

impl Drop for DescriptorOwner {
    fn drop(&mut self) {
        unsafe {
            let _ = dds_delete_topic_descriptor(self.ptr);
        }
    }
}

pub struct TopicDescriptor {
    owner: std::rc::Rc<DescriptorOwner>,
}

impl std::fmt::Debug for TopicDescriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TopicDescriptor").finish()
    }
}

impl Clone for TopicDescriptor {
    /// Shares the underlying descriptor; it is released when the last clone is
    /// dropped. (`Rc<DescriptorOwner>` keeps this type `!Send`/`!Sync`, exactly
    /// as the raw-pointer version was.)
    fn clone(&self) -> Self {
        Self {
            owner: std::rc::Rc::clone(&self.owner),
        }
    }
}

impl TopicDescriptor {
    pub(crate) fn from_raw(ptr: *mut dds_topic_descriptor_t) -> Self {
        Self {
            owner: std::rc::Rc::new(DescriptorOwner { ptr }),
        }
    }

    fn raw(&self) -> *mut dds_topic_descriptor_t {
        self.owner.ptr
    }

    pub fn as_ptr(&self) -> *const dds_topic_descriptor_t {
        self.owner.ptr.cast_const()
    }

    pub fn create_topic(
        &self,
        participant: &crate::DomainParticipant,
        name: &str,
    ) -> DdsResult<UntypedTopic> {
        participant.create_topic_from_descriptor(name, self)
    }

    pub fn create_topic_with_qos(
        &self,
        participant: &crate::DomainParticipant,
        name: &str,
        qos: &Qos,
    ) -> DdsResult<UntypedTopic> {
        participant.create_topic_from_descriptor_with_qos(name, self, qos)
    }

    pub fn size(&self) -> u32 {
        unsafe { (*self.raw()).m_size }
    }

    pub fn align(&self) -> u32 {
        unsafe { (*self.raw()).m_align }
    }

    pub fn key_count(&self) -> u32 {
        unsafe { (*self.raw()).m_nkeys }
    }

    pub fn flagset(&self) -> u32 {
        unsafe { (*self.raw()).m_flagset }
    }

    pub fn op_count(&self) -> u32 {
        unsafe { (*self.raw()).m_nops }
    }

    pub fn ops(&self) -> &[u32] {
        unsafe {
            if (*self.raw()).m_ops.is_null() || (*self.raw()).m_nops == 0 {
                &[]
            } else {
                std::slice::from_raw_parts((*self.raw()).m_ops, (*self.raw()).m_nops as usize)
            }
        }
    }

    pub fn key_descriptors(&self) -> Vec<TopicKeyDescriptor> {
        unsafe {
            if (*self.raw()).m_keys.is_null() || (*self.raw()).m_nkeys == 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts((*self.raw()).m_keys, (*self.raw()).m_nkeys as usize)
                .iter()
                .map(|key| TopicKeyDescriptor {
                    name: if key.m_name.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(key.m_name).to_string_lossy().into_owned()
                    },
                    offset: key.m_offset,
                    index: key.m_idx,
                })
                .collect()
        }
    }

    pub fn metadata_xml(&self) -> String {
        unsafe {
            let ptr = (*self.raw()).m_meta;
            if ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    pub fn type_information_bytes(&self) -> &[u8] {
        unsafe {
            let meta = &(*self.raw()).type_information;
            if meta.data.is_null() || meta.sz == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(meta.data, meta.sz as usize)
            }
        }
    }

    pub fn type_mapping_bytes(&self) -> &[u8] {
        unsafe {
            let meta = &(*self.raw()).type_mapping;
            if meta.data.is_null() || meta.sz == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(meta.data, meta.sz as usize)
            }
        }
    }

    pub fn restrict_data_representation(&self) -> u32 {
        unsafe { (*self.raw()).restrict_data_representation }
    }

    pub fn type_name(&self) -> String {
        unsafe {
            let ptr = (*self.raw()).m_typename;
            if ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }
}

impl TypeInfo {
    pub(crate) fn from_raw(ptr: *mut dds_typeinfo_t) -> Self {
        Self { ptr }
    }

    /// Duplicate a borrowed `dds_typeinfo_t` pointer (such as the one returned
    /// by `dds_builtintopic_get_endpoint_type_info`) into an owned [`TypeInfo`]
    /// that can safely call `dds_free_typeinfo` on drop without double-freeing
    /// the endpoint QoS.
    pub(crate) fn from_borrowed(ptr: *const dds_typeinfo_t) -> DdsResult<Self> {
        if ptr.is_null() {
            return Err(DdsError::Other(
                "CycloneDDS returned null endpoint typeinfo".into(),
            ));
        }
        // SAFETY: `ptr` is non-null and points to a valid `dds_typeinfo_t`
        // borrowed from a live CycloneDDS endpoint for the duration of this call.
        let dup = unsafe { ddsi_typeinfo_dup(ptr) };
        if dup.is_null() {
            return Err(DdsError::OutOfMemory);
        }
        Ok(Self { ptr: dup })
    }

    pub(crate) fn from_entity(entity: dds_entity_t) -> DdsResult<Self> {
        let mut ptr = std::ptr::null_mut();
        unsafe {
            check(dds_get_typeinfo(entity, &mut ptr))?;
        }
        if ptr.is_null() {
            return Err(DdsError::Other("CycloneDDS returned null typeinfo".into()));
        }
        Ok(Self { ptr })
    }

    pub fn as_ptr(&self) -> *const dds_typeinfo_t {
        self.ptr.cast_const()
    }

    pub fn is_present(&self) -> bool {
        self.minimal_type_id().is_some() || self.complete_type_id().is_some()
    }

    pub fn is_valid(&self) -> bool {
        self.is_present()
    }

    pub fn minimal_type_id(&self) -> Option<TypeIdRef<'_>> {
        let ptr = unsafe { ddsi_typeinfo_minimal_typeid(self.as_ptr()) };
        (!ptr.is_null()).then_some(TypeIdRef {
            ptr,
            _marker: std::marker::PhantomData,
        })
    }

    pub fn complete_type_id(&self) -> Option<TypeIdRef<'_>> {
        let ptr = unsafe { ddsi_typeinfo_complete_typeid(self.as_ptr()) };
        (!ptr.is_null()).then_some(TypeIdRef {
            ptr,
            _marker: std::marker::PhantomData,
        })
    }

    pub fn matches(&self, other: &TypeInfo) -> bool {
        match (
            self.minimal_type_id(),
            other.minimal_type_id(),
            self.complete_type_id(),
            other.complete_type_id(),
        ) {
            (Some(a_min), Some(b_min), Some(a_compl), Some(b_compl)) => {
                a_min.equals(&b_min) && a_compl.equals(&b_compl)
            }
            (Some(a_min), Some(b_min), None, None) => a_min.equals(&b_min),
            (None, None, Some(a_compl), Some(b_compl)) => a_compl.equals(&b_compl),
            _ => false,
        }
    }

    pub fn equals(&self, other: &TypeInfo, deps: TypeIncludeDeps) -> bool {
        unsafe { ddsi_typeinfo_equal(self.as_ptr(), other.as_ptr(), deps.as_raw()) }
    }

    pub fn type_id(&self, kind: TypeIdKind) -> Option<TypeIdRef<'_>> {
        match kind {
            TypeIdKind::Minimal => self.minimal_type_id(),
            TypeIdKind::Complete => self.complete_type_id(),
            _ => None,
        }
    }

    pub fn type_id_owned(&self, kind: TypeIdKind) -> DdsResult<Option<OwnedTypeId>> {
        match self.type_id(kind) {
            Some(type_id) => type_id.to_owned_type_id().map(Some),
            None => Ok(None),
        }
    }

    pub fn duplicate(&self) -> DdsResult<TypeInfo> {
        let ptr = unsafe { ddsi_typeinfo_dup(self.as_ptr()) };
        if ptr.is_null() {
            Err(DdsError::OutOfResources)
        } else {
            Ok(TypeInfo::from_raw(ptr))
        }
    }

    pub fn minimal_type_object(
        &self,
        participant: &crate::DomainParticipant,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<TypeObject>> {
        self.minimal_type_object_from_entity(participant.entity(), timeout)
    }

    pub(crate) fn minimal_type_object_from_entity(
        &self,
        entity: dds_entity_t,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<TypeObject>> {
        match self.minimal_type_id() {
            Some(type_id) => {
                TypeObject::from_entity_type_id(entity, type_id.as_ptr(), timeout).map(Some)
            }
            None => Ok(None),
        }
    }

    pub fn complete_type_object(
        &self,
        participant: &crate::DomainParticipant,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<TypeObject>> {
        self.complete_type_object_from_entity(participant.entity(), timeout)
    }

    pub(crate) fn complete_type_object_from_entity(
        &self,
        entity: dds_entity_t,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<TypeObject>> {
        match self.complete_type_id() {
            Some(type_id) => {
                TypeObject::from_entity_type_id(entity, type_id.as_ptr(), timeout).map(Some)
            }
            None => Ok(None),
        }
    }

    pub fn create_topic_descriptor(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
    ) -> DdsResult<TopicDescriptor> {
        let mut ptr = std::ptr::null_mut();
        unsafe {
            check(dds_create_topic_descriptor(
                scope.as_raw(),
                participant.entity(),
                self.as_ptr(),
                timeout,
                &mut ptr,
            ))?;
        }
        if ptr.is_null() {
            return Err(DdsError::Other(
                "CycloneDDS returned null topic descriptor".into(),
            ));
        }
        Ok(TopicDescriptor::from_raw(ptr))
    }

    pub fn create_topic(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
        name: &str,
    ) -> DdsResult<UntypedTopic> {
        let descriptor = self.create_topic_descriptor(participant, scope, timeout)?;
        descriptor.create_topic(participant, name)
    }

    pub fn create_topic_with_qos(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
        name: &str,
        qos: &Qos,
    ) -> DdsResult<UntypedTopic> {
        let descriptor = self.create_topic_descriptor(participant, scope, timeout)?;
        descriptor.create_topic_with_qos(participant, name, qos)
    }

    pub fn find_topic(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
        name: &str,
    ) -> DdsResult<Option<UntypedTopic>> {
        let name = std::ffi::CString::new(name)
            .map_err(|_| DdsError::BadParameter("topic name contains null".into()))?;
        let handle = unsafe {
            dds_find_topic(
                scope.as_raw(),
                participant.entity(),
                name.as_ptr(),
                self.as_ptr(),
                timeout,
            )
        };
        if handle == 0 {
            return Ok(None);
        }
        crate::error::check_entity(handle).map(|entity| {
            Some(UntypedTopic::adopt(
                entity,
                vec![participant.owned().clone()],
            ))
        })
    }
}

impl Drop for TypeInfo {
    fn drop(&mut self) {
        unsafe {
            let _ = dds_free_typeinfo(self.ptr);
        }
    }
}

pub struct TypeObject {
    ptr: *mut dds_typeobj_t,
}

impl TypeObject {
    pub(crate) fn from_entity_type_id(
        entity: dds_entity_t,
        type_id: *const dds_typeid_t,
        timeout: dds_duration_t,
    ) -> DdsResult<Self> {
        if type_id.is_null() {
            return Err(DdsError::BadParameter("type_id pointer is null".into()));
        }
        let mut ptr = std::ptr::null_mut();
        unsafe {
            check(dds_get_typeobj(entity, type_id, timeout, &mut ptr))?;
        }
        if ptr.is_null() {
            return Err(DdsError::Other(
                "CycloneDDS returned null type object".into(),
            ));
        }
        Ok(Self { ptr })
    }

    pub fn as_ptr(&self) -> *const dds_typeobj_t {
        self.ptr.cast_const()
    }
}

impl Drop for TypeObject {
    fn drop(&mut self) {
        unsafe {
            let _ = dds_free_typeobj(self.ptr);
        }
    }
}

pub struct MatchedEndpoint {
    ptr: *mut dds_builtintopic_endpoint_t,
}

impl MatchedEndpoint {
    pub(crate) fn from_subscription(
        writer: dds_entity_t,
        handle: dds_instance_handle_t,
    ) -> DdsResult<Self> {
        let ptr = unsafe { dds_get_matched_subscription_data(writer, handle) };
        if ptr.is_null() {
            return Err(DdsError::Other(
                "failed to fetch matched subscription endpoint".into(),
            ));
        }
        Ok(Self { ptr })
    }

    pub(crate) fn from_publication(
        reader: dds_entity_t,
        handle: dds_instance_handle_t,
    ) -> DdsResult<Self> {
        let ptr = unsafe { dds_get_matched_publication_data(reader, handle) };
        if ptr.is_null() {
            return Err(DdsError::Other(
                "failed to fetch matched publication endpoint".into(),
            ));
        }
        Ok(Self { ptr })
    }

    pub fn key(&self) -> dds_guid_t {
        unsafe { (*self.ptr).key }
    }

    pub fn participant_key(&self) -> dds_guid_t {
        unsafe { (*self.ptr).participant_key }
    }

    pub fn participant_instance_handle(&self) -> dds_instance_handle_t {
        unsafe { (*self.ptr).participant_instance_handle }
    }

    pub fn topic_name(&self) -> String {
        unsafe {
            let ptr = (*self.ptr).topic_name;
            if ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    pub fn type_name(&self) -> String {
        unsafe {
            let ptr = (*self.ptr).type_name;
            if ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    pub fn qos(&self) -> DdsResult<Option<Qos>> {
        unsafe { Qos::from_raw_clone((*self.ptr).qos) }
    }

    pub fn create_topic_descriptor(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
    ) -> DdsResult<TopicDescriptor> {
        self.type_info()?
            .create_topic_descriptor(participant, scope, timeout)
    }

    pub fn create_topic(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
    ) -> DdsResult<UntypedTopic> {
        let descriptor = self.create_topic_descriptor(participant, scope, timeout)?;
        descriptor.create_topic(participant, &self.topic_name())
    }

    pub fn create_topic_with_qos(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
        qos: &Qos,
    ) -> DdsResult<UntypedTopic> {
        let descriptor = self.create_topic_descriptor(participant, scope, timeout)?;
        descriptor.create_topic_with_qos(participant, &self.topic_name(), qos)
    }

    pub fn find_topic(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<UntypedTopic>> {
        self.type_info()?
            .find_topic(participant, scope, timeout, &self.topic_name())
    }

    pub fn type_info(&self) -> DdsResult<TypeInfo> {
        let mut ptr = std::ptr::null();
        unsafe {
            check(dds_builtintopic_get_endpoint_type_info(self.ptr, &mut ptr))?;
        }
        TypeInfo::from_borrowed(ptr)
    }

    pub fn minimal_type_object(
        &self,
        participant: &crate::DomainParticipant,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<TypeObject>> {
        self.type_info()?.minimal_type_object(participant, timeout)
    }

    pub fn complete_type_object(
        &self,
        participant: &crate::DomainParticipant,
        timeout: dds_duration_t,
    ) -> DdsResult<Option<TypeObject>> {
        self.type_info()?.complete_type_object(participant, timeout)
    }
}

impl Drop for MatchedEndpoint {
    fn drop(&mut self) {
        unsafe {
            dds_builtintopic_free_endpoint(self.ptr);
        }
    }
}

// ---------------------------------------------------------------------------
// High-level XTypes type-descriptor wrappers (Phase 7.3)
// ---------------------------------------------------------------------------

/// Kind of a DDS type (matches XTypes TypeKind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeKind {
    Struct,
    Union,
    Enum,
    Bitmask,
    Alias,
    Sequence,
    Array,
    String,
    Map,
    Primitive,
}

/// Extensibility of a DDS type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeExtensibility {
    Final,
    Appendable,
    Mutable,
}

/// Description of a single type member (struct field, union case, enum literal).
#[derive(Debug, Clone)]
pub struct MemberDescriptor {
    pub name: String,
    pub id: u32,
    pub type_kind: TypeKind,
    pub is_key: bool,
    pub is_optional: bool,
    pub is_external: bool,
    pub is_must_understand: bool,
}

/// High-level navigable type descriptor parsed from a [`TopicDescriptor`]'s ops.
#[derive(Debug, Clone)]
pub struct TypeDescriptor {
    pub name: String,
    pub kind: TypeKind,
    pub extensibility: TypeExtensibility,
    pub members: Vec<MemberDescriptor>,
    pub key_count: u32,
    pub has_nested_types: bool,
}

/// Classify the primary type from an ADR opcode's type bits.
fn classify_primary_type(primary: u32) -> TypeKind {
    match primary {
        TYPE_1BY | TYPE_2BY | TYPE_4BY | TYPE_8BY => TypeKind::Primitive,
        TYPE_STR => TypeKind::String,
        TYPE_BST => TypeKind::String,
        TYPE_SEQ => TypeKind::Sequence,
        TYPE_BSQ => TypeKind::Sequence,
        TYPE_ARR => TypeKind::Array,
        TYPE_ENU => TypeKind::Enum,
        TYPE_EXT => TypeKind::Struct,
        TYPE_UNI => TypeKind::Union,
        _ => TypeKind::Primitive,
    }
}

/// Number of `u32` words an ADR instruction at `i` occupies.
///
/// Widths come from the `[ADR, ...]` table in `dds_opcodes.h`. Getting one wrong
/// makes [`TopicDescriptor::parse_type`] land mid-instruction, read a data word
/// as an opcode and invent members that do not exist.
///
/// The previous version omitted `ENU`, `ARR`, `UNI` and `EXT` entirely — they all
/// fell through to 2 — so any type containing an enum, array, union or nested
/// struct was mis-walked. `ARR` alone is 3 words minimum, so a plain `[i32; N]`
/// field put the walk permanently out of phase.
///
/// The derive had the same class of defect and was fixed by *deleting* its
/// scanner: it knows where it emitted each instruction. That is not available
/// here, since this parses an ops array handed over by CycloneDDS, so the table
/// has to be right.
pub(crate) fn adr_step(ops: &[u32], i: usize) -> usize {
    if i >= ops.len() {
        return ops.len().saturating_sub(i).max(1);
    }
    let op = ops[i];
    let primary = op & DDS_OP_TYPE_MASK_CONST;
    let subtype = op & DDS_OP_SUBTYPE_MASK_CONST;
    // Composite element types carry [elem-size] and a [next-insn, elem-insn] word.
    let sub_composite = subtype == SUBTYPE_STU
        || subtype == SUBTYPE_SEQ
        || subtype == SUBTYPE_BSQ
        || subtype == (TYPE_ARR >> 8);
    let step = match primary {
        // [ADR, BST, 0, f] [offset] [max-size]
        TYPE_BST => 3,
        // [ADR, ENU, 0, f] [offset] [max]
        TYPE_ENU => 3,
        // [ADR, SEQ, ...] [offset] (+[max] | +[max-size] | +[elem-size][next-insn])
        TYPE_SEQ => {
            if sub_composite {
                4
            } else if subtype == SUBTYPE_ENU || subtype == SUBTYPE_BST {
                3
            } else {
                2
            }
        }
        // [ADR, BSQ, ...] [offset] [sbound] (+...)
        TYPE_BSQ => {
            if sub_composite {
                5
            } else if subtype == SUBTYPE_ENU || subtype == SUBTYPE_BST {
                4
            } else {
                3
            }
        }
        // [ADR, ARR, ...] [offset] [alen] (+...); ARR|BST adds [0] [max-size]
        TYPE_ARR => {
            if sub_composite || subtype == SUBTYPE_BST {
                5
            } else if subtype == SUBTYPE_ENU {
                4
            } else {
                3
            }
        }
        // [ADR, UNI, d, z] [offset] [alen] [next-insn, cases] (+[max] for ENU)
        TYPE_UNI => {
            if subtype == SUBTYPE_ENU {
                5
            } else {
                4
            }
        }
        // [ADR, e|EXT, 0, f] [offset] [next-insn, elem-insn]
        // [elem-size iff the external flag e is set, or f has DDS_OP_FLAG_OPT]
        TYPE_EXT => {
            if (op & (OP_FLAG_EXT | OP_FLAG_OPT)) != 0 {
                4
            } else {
                3
            }
        }
        // 1BY/2BY/4BY/8BY/BLN/STR/WSTR: [ADR, ..] [offset]
        _ => 2,
    };
    // Never return 0: the caller's loop would not terminate.
    step.max(1)
}

impl TopicDescriptor {
    /// Parse the ops array into a high-level [`TypeDescriptor`].
    ///
    /// This walks the topic descriptor's streaming ops to extract member
    /// information, key count, extensibility, and nested-type presence.
    /// Member names are sourced from key descriptors when available, or
    /// synthesised from the member index otherwise.
    pub fn parse_type(&self) -> DdsResult<TypeDescriptor> {
        let ops = self.ops();
        let flagset = self.flagset();
        let nkeys = self.key_count();
        let key_descs = self.key_descriptors();
        let type_name = self.type_name();
        let metadata = self.metadata_xml();

        // Determine extensibility from the flagset.
        // OP_FLAG_EXT bit set in flagset means mutable extensibility.
        // A non-zero flagset without OP_FLAG_EXT typically means appendable.
        // Zero flagset means final.
        let extensibility = if (flagset & OP_FLAG_EXT) != 0 {
            TypeExtensibility::Mutable
        } else if flagset != 0 {
            TypeExtensibility::Appendable
        } else {
            TypeExtensibility::Final
        };

        // Detect overall type kind from ops content.
        let mut has_union = false;
        let mut has_enum = false;
        let mut has_nested = false;
        let mut member_index: u32 = 0;
        let mut members: Vec<MemberDescriptor> = Vec::new();

        let mut i: usize = 0;
        while i < ops.len() {
            let op = ops[i];
            let opcode = op & DDS_OP_MASK_CONST;

            match opcode {
                OP_ADR => {
                    let primary = op & DDS_OP_TYPE_MASK_CONST;
                    let kind = classify_primary_type(primary);
                    let is_key = (op & OP_FLAG_KEY) != 0;
                    let is_optional = (op & OP_FLAG_OPT) != 0;
                    let is_mu = (op & OP_FLAG_MU) != 0;

                    if matches!(kind, TypeKind::Struct) {
                        has_nested = true;
                    }

                    // Try to find name from key descriptors.
                    let name = key_descs
                        .iter()
                        .find(|kd| kd.index == member_index)
                        .map(|kd| kd.name.clone())
                        .unwrap_or_else(|| format!("field_{}", member_index));

                    members.push(MemberDescriptor {
                        name,
                        id: member_index,
                        type_kind: kind,
                        is_key,
                        is_optional,
                        is_external: false,
                        is_must_understand: is_mu,
                    });

                    member_index += 1;
                    i += adr_step(ops, i);
                }
                OP_DLC => {
                    // Delimiter close -- skip
                    i += 1;
                }
                OP_RTS => {
                    // Return from subtopic -- end of top-level type
                    break;
                }
                OP_JEQ4 => {
                    // Jump-equal for unions: 4 words wide
                    i += 4;
                }
                OP_KOF => {
                    // Key offset format: skip the count + indices
                    if i + 1 < ops.len() {
                        let count = ops[i] & 0x00FFFFFF;
                        i += 1 + count as usize;
                    } else {
                        i += 1;
                    }
                }
                OP_MID => {
                    // Member ID: skip (2 words: MID + actual id value)
                    i += 2;
                }
                _ => {
                    // Unknown opcode -- skip one word
                    i += 1;
                }
            }
        }

        // Check the metadata XML for union/enum hints if available
        if !metadata.is_empty() {
            if metadata.contains("<union") || metadata.contains("union ") {
                has_union = true;
            }
            if metadata.contains("<enum") || metadata.contains("enum ") {
                has_enum = true;
            }
        }

        // Also inspect ops directly for TYPE_UNI / TYPE_ENU opcodes
        for &op in ops.iter() {
            let primary = op & DDS_OP_TYPE_MASK_CONST;
            if primary == TYPE_UNI {
                has_union = true;
            }
            if primary == TYPE_ENU {
                has_enum = true;
            }
        }

        let kind = if has_union {
            TypeKind::Union
        } else if has_enum && members.is_empty() {
            TypeKind::Enum
        } else {
            TypeKind::Struct
        };

        Ok(TypeDescriptor {
            name: type_name,
            kind,
            extensibility,
            members,
            key_count: nkeys,
            has_nested_types: has_nested,
        })
    }
}

impl TypeInfo {
    /// Convenience method: create a topic descriptor and parse it into a
    /// high-level [`TypeDescriptor`] in a single call.
    pub fn parse_type_descriptor(
        &self,
        participant: &crate::DomainParticipant,
        scope: FindScope,
        timeout: dds_duration_t,
    ) -> DdsResult<TypeDescriptor> {
        let desc = self.create_topic_descriptor(participant, scope, timeout)?;
        desc.parse_type()
    }
}
