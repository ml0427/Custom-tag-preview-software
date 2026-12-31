//! Only accept Shell operations that request recycling and return a recycled item.
use super::Item;
use anyhow::{ensure, Result as AppResult};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use windows::{
    core::{implement, Error, Ref, Result, HRESULT, HSTRING, PCWSTR},
    Win32::{Foundation::E_ABORT, System::Com::*, UI::Shell::*},
};

#[implement(IFileOperationProgressSink)]
struct BinGuard {
    item: Item,
    completed: Arc<AtomicUsize>,
}

#[allow(unused_variables)]
impl IFileOperationProgressSink_Impl for BinGuard_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, hrresult: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
        hrrename: HRESULT,
        psinewlycreated: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        psidestinationfolder: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        psidestinationfolder: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
        hrmove: HRESULT,
        psinewlycreated: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        psidestinationfolder: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        psidestinationfolder: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
        hrcopy: HRESULT,
        psinewlycreated: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, dwflags: u32, psiitem: Ref<'_, IShellItem>) -> Result<()> {
        if dwflags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 || !self.item.unchanged() {
            return Err(Error::from(E_ABORT));
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        dwflags: u32,
        psiitem: Ref<'_, IShellItem>,
        hrdelete: HRESULT,
        psinewlycreated: Ref<'_, IShellItem>,
    ) -> Result<()> {
        hrdelete.ok()?;
        if psinewlycreated.is_null() {
            return Err(Error::from(E_ABORT));
        }
        self.completed.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn PreNewItem(
        &self,
        dwflags: u32,
        psidestinationfolder: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        dwflags: u32,
        psidestinationfolder: Ref<'_, IShellItem>,
        psznewname: &PCWSTR,
        psztemplatename: &PCWSTR,
        dwfileattributes: u32,
        hrnew: HRESULT,
        psinewitem: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, iworktotal: u32, iworksofar: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: created only after successful initialization on this worker.
        unsafe { CoUninitialize() }
    }
}

pub(super) fn move_items(items: &[Item]) -> AppResult<()> {
    let completed = Arc::new(AtomicUsize::new(0));
    // SAFETY: all COM objects and per-file callbacks stay in this apartment.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // Do not auto-confirm a permanent deletion if the bin is unavailable.
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOF_ALLOWUNDO
                | FOF_SILENT
                | FOF_NOERRORUI
                | FOF_WANTNUKEWARNING
                | FOFX_EARLYFAILURE,
        )?;
        for item in items {
            let target: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(item.path.as_os_str()), None)?;
            let sink: IFileOperationProgressSink = BinGuard {
                item: item.clone(),
                completed: completed.clone(),
            }
            .into();
            op.DeleteItem(&target, &sink)?;
        }
        let result = op.PerformOperations();
        let aborted = op.GetAnyOperationsAborted()?.as_bool();
        result?;
        ensure!(
            !aborted && completed.load(Ordering::Relaxed) == items.len(),
            "Windows 未確認所有檔案都已移至資源回收筒"
        );
    }
    Ok(())
}
