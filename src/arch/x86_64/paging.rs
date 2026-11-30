use core::ptr;
pub const ENTRY_COUNT: usize = 512;
pub const PAGE_SIZE: u64 = 4096;
pub const PHYS_ADDR_MASK: u64 = 0x000f_ffff_ffff_f000;
const TABLE_POOL_FRAMES: usize = 64;
static mut CURRENT_PML4: *mut PageTable = core::ptr::null_mut();

pub mod flags {
    pub const PRESENT: u64 = 1 << 0;
    pub const WRITABLE: u64 = 1 << 1;
    pub const USER_ACCESSIBLE: u64 = 1 << 2;
    pub const WRITE_THROUGH: u64 = 1 << 3;
    pub const CACHE_DISABLE: u64 = 1 << 4;
    pub const ACCESSED: u64 = 1 << 5;
    pub const DIRTY: u64 = 1 << 6;
    pub const HUGE_PAGE: u64 = 1 << 7;
    pub const NO_EXECUTE: u64 = 1 << 63;
}
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageTableEntry(u64);

impl PageTableEntry {
    pub const fn new() -> Self {
        Self(0)
    }
    pub const fn is_unused(&self) -> bool {
        self.0 == 0
    }
    pub const fn is_present(&self) -> bool {
        (self.0 &flags::PRESENT) != 0
    }
    pub const fn flags(&self) -> u64 {
        self.0 & !PHYS_ADDR_MASK
    }

    pub const fn addr(&self) -> u64 {
        self.0 & PHYS_ADDR_MASK
    }

    pub fn set(&mut self, phys_addr: u64, entry_flags: u64) {
        assert_eq!(phys_addr & !PHYS_ADDR_MASK, 0, "physical address must be 4KB aligned");
        self.0 = (phys_addr & PHYS_ADDR_MASK) | (entry_flags & !flags::HUGE_PAGE);
    }

    pub fn set_raw(&mut self, raw: u64) {
        self.0 = raw;
    }
}

pub struct PageTable {
    pub entries: [PageTableEntry; ENTRY_COUNT],
}

impl PageTable {
    pub const fn new() -> Self {
        Self {
            entries: [PageTableEntry::new(); ENTRY_COUNT],
        }
    }

    pub fn zero(&mut self) {
        for entry in self.entries.iter_mut() {
            *entry = PageTableEntry::new();
        }
    }
}
#[repr(align(4096))]
#[repr(C)]
pub struct PageIndices {
    pub pml4: usize,
    pub pdpt: usize,
    pub pd: usize,
    pub pt: usize,
    pub offset: usize,
}

impl PageIndices {
    pub const fn from_addr(virt_addr: u64) -> Self {
        Self {
            pml4: ((virt_addr >> 39) & 0x1ff) as usize,
            pdpt: ((virt_addr >> 30) & 0x1ff) as usize,
            pd: ((virt_addr >> 21) & 0x1ff) as usize,
            pt: ((virt_addr >> 12) & 0x1ff) as usize,
            offset: (virt_addr & 0xfff) as usize,
        }
    }
}


#[repr(align(4096))]
struct TablePool {
    frames: [PageTable; TABLE_POOL_FRAMES],
    next: usize,
}

static mut TABLE_POOL: TablePool = TablePool {
    frames: [const { PageTable::new() }; TABLE_POOL_FRAMES],
    next: 0,
};

unsafe fn alloc_table_frame() -> *mut PageTable {
    let pool = ptr::addr_of_mut!(TABLE_POOL);
    let idx = (*pool).next;
    assert!(idx < TABLE_POOL_FRAMES, "page table frame pool exhausted");
    (*pool).next = idx + 1;

    let table_ptr = ptr::addr_of_mut!((*pool).frames[idx]);
    (*table_ptr).zero();
    table_ptr
}

unsafe fn next_or_create_table(entry: &mut PageTableEntry, child_flags: u64) -> *mut PageTable {
    if !entry.is_present() {
        let new_table = alloc_table_frame();
        let phys = new_table as u64;
        entry.set(phys, child_flags | flags::PRESENT);
        new_table
    } else {
        entry.addr() as *mut PageTable
    }
}


pub unsafe fn map_4k(
    pml4: &mut PageTable,
    virt_addr: u64,
    phys_addr: u64,
    page_flags: u64,
) {
    assert_eq!(virt_addr & 0xfff, 0, "virt_addr must be 4KB aligned");
    assert_eq!(phys_addr & 0xfff, 0, "phys_addr must be 4KB aligned");

    let idx = PageIndices::from_addr(virt_addr);
    let intermediate_flags = flags::PRESENT | flags::WRITABLE;

    let pdpt = next_or_create_table(&mut pml4.entries[idx.pml4], intermediate_flags);
    let pd = next_or_create_table(&mut (*pdpt).entries[idx.pdpt], intermediate_flags);
    let pt = next_or_create_table(&mut (*pd).entries[idx.pd], intermediate_flags);

    (*pt).entries[idx.pt].set(phys_addr, page_flags | flags::PRESENT);
}

pub unsafe fn switch_cr3(pml4_phys: u64) {
    assert_eq!(pml4_phys & !PHYS_ADDR_MASK, 0, "CR3 address must be 4KB aligned");
    core::arch::asm!(
        "mov cr3, {}",
        in(reg) pml4_phys,
        options(nostack, preserves_flags)
    );
}

pub unsafe fn init_4k_paging() {
    unsafe {
        let pml4 = &mut *alloc_table_frame();
        CURRENT_PML4 = pml4 as *mut PageTable;
        let map_end: u64 = 0x0040_0000; // 4 MiB
        let page_flags = flags::PRESENT | flags::WRITABLE;

        let mut addr = 0;
        while addr < map_end {
            map_4k(pml4, addr, addr, page_flags);
            addr += PAGE_SIZE;
        }

        let pml4_phys = core::ptr::addr_of!(*pml4) as u64;
        switch_cr3(pml4_phys);
    }
}

pub unsafe fn map_range_4k(
    pml4: &mut PageTable,
    start_addr: u64,
    end_addr: u64,
    page_flags: u64,
) {
    let start = start_addr & !0xfff;
    let end = (end_addr + 0xfff) & !0xfff;

    let mut addr = start;
    while addr < end {
        unsafe {
            map_4k(pml4, addr, addr, page_flags);
        }
        addr += PAGE_SIZE;
    }
}

pub unsafe fn map_rw_len(start_addr: u64, len: u64) {
    let end_addr = start_addr.saturating_add(len);
    let page_flags = flags::PRESENT | flags::WRITABLE;
    unsafe {
        let pml4_ptr = core::ptr::addr_of!(CURRENT_PML4).read();
        assert!(!pml4_ptr.is_null(), "CURRENT_PML4 is not initialized");
        map_range_4k(&mut *pml4_ptr,start_addr, end_addr, page_flags);
    }
}