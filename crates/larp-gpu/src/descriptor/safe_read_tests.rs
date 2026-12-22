use super::*;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS,
    PAGE_READWRITE, VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery,
};

#[test]
fn checked_bounds_require_a_nonempty_shader_visible_view_heap() {
    let mut heap = test_view_heap();
    assert_eq!(heap.checked_view_bounds(), None);
    assert!(!heap.owns_memory());
    heap.start = 0x1000;
    heap.desc.count = 2;
    heap.desc.flags = SHADER_VISIBLE | 2;
    assert_eq!(heap.checked_view_bounds(), Some((0x1000, 0x1040)));

    for kind in [SAMPLERS, 2, 3, u32::MAX] {
        heap.desc.kind = kind;
        assert_eq!(heap.checked_view_bounds(), None);
    }
    heap.desc.kind = VIEWS_KIND;
    heap.desc.flags = 2;
    assert_eq!(heap.checked_view_bounds(), None);
    heap.desc.flags = SHADER_VISIBLE;
    heap.desc.count = 0;
    assert_eq!(heap.checked_view_bounds(), None);
    heap.desc.count = 1;
    heap.start = u64::MAX - 31;
    assert_eq!(heap.checked_view_bounds(), None);
}

#[test]
fn safe_view_rejects_busy_stripes_even_with_an_intact_header() {
    let mut heap = test_view_heap();
    let memory = Memory::zeroed(32, 64).unwrap();
    heap.start = memory.address();
    heap.memory = Some(memory);
    heap.desc.count = 1;
    assert!(heap.owns_memory());
    let handle = heap.start;
    assert_eq!(view_safe(handle, heap.owns_memory()), None);
    let expected = View::Constant(0x1_1234_5600, 256);
    assert!(write_record(handle, expected.clone()));
    assert_eq!(view_safe(handle, heap.owns_memory()), Some(expected.clone()));

    let first = writing(handle);
    let second = writing(handle);
    assert_eq!(view_safe(handle, true), None);
    drop(first);
    assert_eq!(view_safe(handle, true), None);
    drop(second);
    assert_eq!(view_safe(handle, true), Some(expected));
    assert_eq!(view_safe(handle, false), view(handle));
}

#[test]
fn safe_view_rejects_invalid_handles_and_inaccessible_pages_without_consuming_guards() {
    // SAFETY: reserve a private page for this test and release it after the probes.
    let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
    assert!(!page.is_null());
    let handle = page as u64;
    let expected = View::Constant(0x1234_5600, 256);
    assert!(write_record(handle, expected.clone()));
    assert_eq!(view_safe(handle, false), Some(expected));
    for owned in [false, true] {
        for invalid in [0, 0x1000, handle + 4, u64::MAX - 15] {
            assert_eq!(view_safe(invalid, owned), None);
        }
    }

    let mut old = 0;
    // SAFETY: the test owns this entire committed page.
    assert_ne!(unsafe { VirtualProtect(page, 4096, PAGE_READWRITE | PAGE_GUARD, &mut old) }, 0);
    assert_eq!(view_safe(handle, false), None);
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: VirtualQuery writes only to `info` and does not touch the guarded bytes.
    assert_eq!(unsafe { VirtualQuery(page, &mut info, size) }, size);
    assert_ne!(info.Protect & PAGE_GUARD, 0);
    // SAFETY: the page is still exclusively owned by this test.
    assert_ne!(unsafe { VirtualProtect(page, 4096, PAGE_NOACCESS, &mut old) }, 0);
    assert_eq!(view_safe(handle, false), None);
    assert_eq!(view_safe(handle, true), None);
    // SAFETY: this is the original allocation base and there are no outstanding reads.
    assert_ne!(unsafe { VirtualFree(page, 0, MEM_RELEASE) }, 0);
}
