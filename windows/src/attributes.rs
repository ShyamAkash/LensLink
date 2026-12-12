use super::*;
// IMFActivate inherits the entire attribute store. Delegate to Media Foundation.
impl IMFAttributes_Impl for Activation_Impl {
    fn GetItem(&self, guidkey: *const GUID, pvalue: *mut PROPVARIANT) -> Result<()> {
        unsafe { (self.attrs.vtable().GetItem)(self.attrs.as_raw(), guidkey, pvalue).ok() }
    }
    fn GetItemType(&self, guidkey: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> {
        unsafe {
            let mut result = MF_ATTRIBUTE_TYPE::default();
            (self.attrs.vtable().GetItemType)(self.attrs.as_raw(), guidkey, &mut result).ok()?;
            Ok(result)
        }
    }
    fn CompareItem(&self, guidkey: *const GUID, value: *const PROPVARIANT) -> Result<BOOL> {
        unsafe {
            let mut result = BOOL::default();
            (self.attrs.vtable().CompareItem)(self.attrs.as_raw(), guidkey, value, &mut result)
                .ok()?;
            Ok(result)
        }
    }
    fn Compare(
        &self,
        ptheirs: Ref<'_, IMFAttributes>,
        matchtype: MF_ATTRIBUTES_MATCH_TYPE,
    ) -> Result<BOOL> {
        unsafe {
            let mut result = BOOL::default();
            (self.attrs.vtable().Compare)(
                self.attrs.as_raw(),
                ptheirs.ok()?.as_raw(),
                matchtype,
                &mut result,
            )
            .ok()?;
            Ok(result)
        }
    }
    fn GetUINT32(&self, guidkey: *const GUID) -> Result<u32> {
        unsafe {
            let mut result = u32::default();
            (self.attrs.vtable().GetUINT32)(self.attrs.as_raw(), guidkey, &mut result).ok()?;
            Ok(result)
        }
    }
    fn GetUINT64(&self, guidkey: *const GUID) -> Result<u64> {
        unsafe {
            let mut result = u64::default();
            (self.attrs.vtable().GetUINT64)(self.attrs.as_raw(), guidkey, &mut result).ok()?;
            Ok(result)
        }
    }
    fn GetDouble(&self, guidkey: *const GUID) -> Result<f64> {
        unsafe {
            let mut result = f64::default();
            (self.attrs.vtable().GetDouble)(self.attrs.as_raw(), guidkey, &mut result).ok()?;
            Ok(result)
        }
    }
    fn GetGUID(&self, guidkey: *const GUID) -> Result<GUID> {
        unsafe {
            let mut result = GUID::default();
            (self.attrs.vtable().GetGUID)(self.attrs.as_raw(), guidkey, &mut result).ok()?;
            Ok(result)
        }
    }
    fn GetStringLength(&self, guidkey: *const GUID) -> Result<u32> {
        unsafe {
            let mut result = u32::default();
            (self.attrs.vtable().GetStringLength)(self.attrs.as_raw(), guidkey, &mut result)
                .ok()?;
            Ok(result)
        }
    }
    fn GetString(
        &self,
        guidkey: *const GUID,
        pwszvalue: PWSTR,
        cchbufsize: u32,
        pcchlength: *mut u32,
    ) -> Result<()> {
        unsafe {
            (self.attrs.vtable().GetString)(
                self.attrs.as_raw(),
                guidkey,
                pwszvalue,
                cchbufsize,
                pcchlength,
            )
            .ok()
        }
    }
    fn GetAllocatedString(
        &self,
        guidkey: *const GUID,
        ppwszvalue: *mut PWSTR,
        pcchlength: *mut u32,
    ) -> Result<()> {
        unsafe {
            (self.attrs.vtable().GetAllocatedString)(
                self.attrs.as_raw(),
                guidkey,
                ppwszvalue,
                pcchlength,
            )
            .ok()
        }
    }
    fn GetBlobSize(&self, guidkey: *const GUID) -> Result<u32> {
        unsafe {
            let mut result = u32::default();
            (self.attrs.vtable().GetBlobSize)(self.attrs.as_raw(), guidkey, &mut result).ok()?;
            Ok(result)
        }
    }
    fn GetBlob(
        &self,
        guidkey: *const GUID,
        pbuf: *mut u8,
        cbbufsize: u32,
        pcbblobsize: *mut u32,
    ) -> Result<()> {
        unsafe {
            (self.attrs.vtable().GetBlob)(
                self.attrs.as_raw(),
                guidkey,
                pbuf,
                cbbufsize,
                pcbblobsize,
            )
            .ok()
        }
    }
    fn GetAllocatedBlob(
        &self,
        guidkey: *const GUID,
        ppbuf: *mut *mut u8,
        pcbsize: *mut u32,
    ) -> Result<()> {
        unsafe {
            (self.attrs.vtable().GetAllocatedBlob)(self.attrs.as_raw(), guidkey, ppbuf, pcbsize)
                .ok()
        }
    }
    fn GetUnknown(
        &self,
        guidkey: *const GUID,
        riid: *const GUID,
        ppv: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        unsafe { (self.attrs.vtable().GetUnknown)(self.attrs.as_raw(), guidkey, riid, ppv).ok() }
    }
    fn SetItem(&self, guidkey: *const GUID, value: *const PROPVARIANT) -> Result<()> {
        unsafe { (self.attrs.vtable().SetItem)(self.attrs.as_raw(), guidkey, value).ok() }
    }
    fn DeleteItem(&self, guidkey: *const GUID) -> Result<()> {
        unsafe { (self.attrs.vtable().DeleteItem)(self.attrs.as_raw(), guidkey).ok() }
    }
    fn DeleteAllItems(&self) -> Result<()> {
        unsafe { (self.attrs.vtable().DeleteAllItems)(self.attrs.as_raw()).ok() }
    }
    fn SetUINT32(&self, guidkey: *const GUID, unvalue: u32) -> Result<()> {
        unsafe { (self.attrs.vtable().SetUINT32)(self.attrs.as_raw(), guidkey, unvalue).ok() }
    }
    fn SetUINT64(&self, guidkey: *const GUID, unvalue: u64) -> Result<()> {
        unsafe { (self.attrs.vtable().SetUINT64)(self.attrs.as_raw(), guidkey, unvalue).ok() }
    }
    fn SetDouble(&self, guidkey: *const GUID, fvalue: f64) -> Result<()> {
        unsafe { (self.attrs.vtable().SetDouble)(self.attrs.as_raw(), guidkey, fvalue).ok() }
    }
    fn SetGUID(&self, guidkey: *const GUID, guidvalue: *const GUID) -> Result<()> {
        unsafe { (self.attrs.vtable().SetGUID)(self.attrs.as_raw(), guidkey, guidvalue).ok() }
    }
    fn SetString(&self, guidkey: *const GUID, wszvalue: &PCWSTR) -> Result<()> {
        unsafe { (self.attrs.vtable().SetString)(self.attrs.as_raw(), guidkey, *wszvalue).ok() }
    }
    fn SetBlob(&self, guidkey: *const GUID, pbuf: *const u8, cbbufsize: u32) -> Result<()> {
        unsafe { (self.attrs.vtable().SetBlob)(self.attrs.as_raw(), guidkey, pbuf, cbbufsize).ok() }
    }
    fn SetUnknown(&self, guidkey: *const GUID, punknown: Ref<'_, IUnknown>) -> Result<()> {
        unsafe {
            (self.attrs.vtable().SetUnknown)(self.attrs.as_raw(), guidkey, punknown.ok()?.as_raw())
                .ok()
        }
    }
    fn LockStore(&self) -> Result<()> {
        unsafe { (self.attrs.vtable().LockStore)(self.attrs.as_raw()).ok() }
    }
    fn UnlockStore(&self) -> Result<()> {
        unsafe { (self.attrs.vtable().UnlockStore)(self.attrs.as_raw()).ok() }
    }
    fn GetCount(&self) -> Result<u32> {
        unsafe {
            let mut result = u32::default();
            (self.attrs.vtable().GetCount)(self.attrs.as_raw(), &mut result).ok()?;
            Ok(result)
        }
    }
    fn GetItemByIndex(
        &self,
        unindex: u32,
        pguidkey: *mut GUID,
        pvalue: *mut PROPVARIANT,
    ) -> Result<()> {
        unsafe {
            (self.attrs.vtable().GetItemByIndex)(self.attrs.as_raw(), unindex, pguidkey, pvalue)
                .ok()
        }
    }
    fn CopyAllItems(&self, pdest: Ref<'_, IMFAttributes>) -> Result<()> {
        unsafe {
            (self.attrs.vtable().CopyAllItems)(self.attrs.as_raw(), pdest.ok()?.as_raw()).ok()
        }
    }
}
