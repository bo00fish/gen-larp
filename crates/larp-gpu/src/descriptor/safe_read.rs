//! Fault-handled descriptor header loads. A title table fill bypasses the
//! stripe counter, so the three header words must come from one aligned load.

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY, VirtualQuery,
};

fn readable(at: usize) -> bool {
    const READABLE: u32 = PAGE_READONLY
        | PAGE_READWRITE
        | PAGE_WRITECOPY
        | PAGE_EXECUTE_READ
        | PAGE_EXECUTE_READWRITE
        | PAGE_EXECUTE_WRITECOPY;
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: VirtualQuery fills `info` without accessing the page itself.
    let got = unsafe { VirtualQuery(at as *const _, &mut info, size) };
    got == size
        && info.State == MEM_COMMIT
        && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0
        && info.Protect & READABLE != 0
        && at.checked_sub(info.BaseAddress as usize)
            .and_then(|offset| offset.checked_add(16))
            .is_some_and(|end| end <= info.RegionSize)
}

pub(super) fn header(handle: u64, own_memory: bool) -> Option<[u32; 3]> {
    let at = usize::try_from(handle).ok()?;
    if !own_memory && !readable(at) {
        return None;
    }
    let mut bytes = [0; 16];
    #[cfg(target_arch = "x86_64")]
    let copied = aligned::load(at as *const u8, &mut bytes);
    #[cfg(not(target_arch = "x86_64"))]
    let copied = crate::host::read_into(at as *const u8, &mut bytes);
    if !copied {
        return None;
    }
    let (words, _) = bytes.as_chunks::<4>();
    Some([0, 1, 2].map(|i| u32::from_le_bytes(words[i])))
}

#[cfg(target_arch = "x86_64")]
mod aligned {
    use windows_sys::Win32::Foundation::{
        EXCEPTION_ACCESS_VIOLATION, EXCEPTION_GUARD_PAGE, EXCEPTION_IN_PAGE_ERROR,
    };
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
        EXCEPTION_POINTERS,
    };

    // Unlike the general safecopy handler, recover a guard applied between
    // VirtualQuery and this specific load. Leave every other instruction alone.
    std::arch::global_asm!(
        ".section .text,\"xr\"",
        ".p2align 4",
        ".globl larp_descriptor_load",
        ".def larp_descriptor_load; .scl 2; .type 32; .endef",
        ".seh_proc larp_descriptor_load",
        "larp_descriptor_load:",
        ".seh_endprologue",
        ".globl larp_descriptor_load_at",
        "larp_descriptor_load_at:",
        "movdqa xmm0, xmmword ptr [rdx]",
        "movdqu xmmword ptr [rcx], xmm0",
        "mov eax, 1",
        "ret",
        ".globl larp_descriptor_load_failed",
        "larp_descriptor_load_failed:",
        "xor eax, eax",
        "ret",
        ".seh_endproc",
    );

    unsafe extern "C" {
        fn larp_descriptor_load(dst: *mut u8, src: *const u8) -> u32;
        static larp_descriptor_load_at: u8;
        static larp_descriptor_load_failed: u8;
    }

    unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows supplies the exception and the faulting thread's
        // context. The leaf routine has no stack frame or saved registers.
        unsafe {
            let context = &mut *(*info).ContextRecord;
            if context.Rip == std::ptr::addr_of!(larp_descriptor_load_at) as u64
                && matches!(
                    (*(*info).ExceptionRecord).ExceptionCode,
                    EXCEPTION_ACCESS_VIOLATION | EXCEPTION_IN_PAGE_ERROR | EXCEPTION_GUARD_PAGE
                )
            {
                context.Rip = std::ptr::addr_of!(larp_descriptor_load_failed) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
        }
        EXCEPTION_CONTINUE_SEARCH
    }

    pub(super) fn load(src: *const u8, dst: &mut [u8; 16]) -> bool {
        static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        // SAFETY: the handler stays live for the lifetime of the process.
        let installed = INSTALLED.get_or_init(|| unsafe {
            !AddVectoredExceptionHandler(1, Some(on_fault)).is_null()
        });
        // SAFETY: view_safe checked alignment; the handler covers source
        // faults and the destination is a writable 16-byte local array.
        *installed && unsafe { larp_descriptor_load(dst.as_mut_ptr(), src) != 0 }
    }
}
