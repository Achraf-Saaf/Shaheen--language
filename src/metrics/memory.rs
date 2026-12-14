use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Global allocator wrapper that tracks peak memory usage
pub struct TrackingAllocator<A: GlobalAlloc>(pub A, AtomicUsize, AtomicUsize);

impl<A: GlobalAlloc> TrackingAllocator<A> {
    pub const fn new(inner: A) -> Self {
        Self(inner, AtomicUsize::new(0), AtomicUsize::new(0))
    }
    pub fn current_usage(&self) -> usize {
        self.1.load(Ordering::SeqCst)
    }
    pub fn peak_usage(&self) -> usize {
        self.2.load(Ordering::SeqCst)
    }
}

unsafe impl<A: GlobalAlloc> GlobalAlloc for TrackingAllocator<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = self.0.alloc(layout);
        if !ptr.is_null() {
            let current = self.1.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            self.2.fetch_max(current, Ordering::SeqCst);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.1.fetch_sub(layout.size(), Ordering::SeqCst);
        self.0.dealloc(ptr, layout);
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemoryMetrics {
    pub peak_heap_bytes: usize,
    pub arena_bytes: usize,
    pub mir_bytes: usize,
    pub llvm_bytes: usize,
    pub intern_pool_bytes: usize,
}

impl MemoryMetrics {
    pub fn peak_heap_mb(&self) -> f64 {
        self.peak_heap_bytes as f64 / 1_048_576.0
    }
    pub fn total_mb(&self) -> f64 {
        (self.peak_heap_bytes
            + self.arena_bytes
            + self.mir_bytes
            + self.llvm_bytes
            + self.intern_pool_bytes) as f64
            / 1_048_576.0
    }
}
