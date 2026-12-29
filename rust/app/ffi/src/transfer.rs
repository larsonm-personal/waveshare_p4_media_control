//! One borrowed payload and one bounded result per operation. No raw pointer
//! enters a policy crate. The caller still owns provenance and lifetimes.
use super::{abi::*, session::State};
use core::mem::{align_of, size_of};
use core::ops::Range;

pub(super) fn bounds(addr: usize, bytes: usize, align: usize) -> Result<Range<usize>, u32> {
    if addr == 0 || !addr.is_multiple_of(align) || bytes > isize::MAX as usize {
        return Err(PK_STATUS_INVALID);
    }
    Ok(addr..addr.checked_add(bytes).ok_or(PK_STATUS_INVALID)?)
}

pub(super) fn range<T>(value: *const T) -> Range<usize> {
    value.addr()..value.addr() + size_of::<T>()
}

pub(super) fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

pub(super) struct Transfer<'a> {
    pub batch: &'a PkBatch,
    reserved: [Range<usize>; 6],
}

impl<'a> Transfer<'a> {
    /// SAFETY: the outer records were checked by step. All inner buffers
    /// denote live initialized native storage for at least this invocation.
    pub unsafe fn new(
        batch: &'a PkBatch,
        state: *mut State,
        reply: *mut PkReply,
    ) -> Result<Self, u32> {
        let result = Self {
            batch,
            reserved: [range(batch), range(state), range(reply), 0..0, 0..0, 0..0],
        };
        if batch.output.bytes != 0 {
            let out = bounds(batch.output.data.addr(), batch.output.bytes, 1)?;
            if result.reserved.iter().any(|r| overlap(&out, r)) {
                return Err(PK_STATUS_INVALID);
            }
        } else if !batch.output.data.is_null() {
            return Err(PK_STATUS_INVALID);
        }
        if batch.payload.bytes != 0 {
            result.check(batch.payload, 1)?;
        } else if !batch.payload.data.is_null() {
            return Err(PK_STATUS_INVALID);
        }
        Ok(result)
    }

    pub(super) fn check(&self, value: PkBytes, alignment: usize) -> Result<(), u32> {
        let span = bounds(value.data.addr(), value.bytes, alignment)?;
        let out = self.batch.output;
        if self.reserved.iter().any(|r| overlap(&span, r))
            || (out.bytes != 0 && overlap(&span, &(out.data.addr()..out.data.addr() + out.bytes)))
        {
            return Err(PK_STATUS_INVALID);
        }
        Ok(())
    }

    // Register the additional writable spans before reading nested data.
    // Both the inputs and every other output must be disjoint from them.
    pub fn reserve<T>(&mut self, index: usize, b: PkBuffer, limit: usize) -> Result<usize, u32> {
        if index >= 3
            || !self.reserved[index + 3].is_empty()
            || !b.bytes.is_multiple_of(size_of::<T>())
            || b.bytes / size_of::<T>() > limit
        {
            return Err(PK_STATUS_INVALID);
        }
        if b.bytes == 0 {
            return if b.data.is_null() {
                Ok(0)
            } else {
                Err(PK_STATUS_INVALID)
            };
        }
        let span = PkBytes {
            data: b.data,
            bytes: b.bytes,
        };
        self.check(span, align_of::<T>())?;
        self.reserved[index + 3] = bounds(b.data.addr(), b.bytes, align_of::<T>())?;
        self.check(self.batch.payload, 1)?;
        Ok(b.bytes / size_of::<T>())
    }

    pub fn bare(&self) -> Result<(), u32> {
        let b = self.batch;
        if (PkBatch {
            now_ms: b.now_ms,
            kind: b.kind,
            payload: b.payload,
            output: b.output,
            ..PkBatch::default()
        }) != *b
        {
            return Err(PK_STATUS_INVALID);
        }
        Ok(())
    }

    pub fn output<T>(&self, bytes: usize) -> Result<*mut T, u32> {
        let out = self.batch.output;
        if out.bytes < bytes {
            return Err(PK_STATUS_CAPACITY);
        }
        if out.bytes != bytes || bytes < size_of::<T>() || !out.data.cast::<T>().is_aligned() {
            return Err(PK_STATUS_INVALID);
        }
        Ok(out.data.cast())
    }

    /// SAFETY: only use with generated C records valid for all bit patterns.
    pub unsafe fn input<T>(&self) -> Result<&'a T, u32> {
        let value = self.batch.payload;
        if value.bytes != size_of::<T>() {
            return Err(PK_STATUS_INVALID);
        }
        self.check(value, align_of::<T>())?;
        Ok(unsafe { &*value.data.cast() })
    }

    /// SAFETY: caller selects the generated element type for the enclosing tag.
    /// The buffer must be initialized and immutably borrowed for the call.
    pub unsafe fn slice<T>(&self, value: PkBytes, limit: usize) -> Result<&'a [T], u32> {
        if value.bytes == 0 {
            return if value.data.is_null() {
                Ok(&[])
            } else {
                Err(PK_STATUS_INVALID)
            };
        }
        if !value.bytes.is_multiple_of(size_of::<T>()) || value.bytes / size_of::<T>() > limit {
            return Err(PK_STATUS_INVALID);
        }
        self.check(value, align_of::<T>())?;
        Ok(unsafe {
            core::slice::from_raw_parts(value.data.cast::<T>(), value.bytes / size_of::<T>())
        })
    }

    pub fn text(&self, value: PkBytes, limit: usize) -> Result<&'a str, u32> {
        // SAFETY: the scope belongs to this call and every byte is a valid u8.
        let bytes = unsafe { self.slice::<u8>(value, limit) }?;
        if bytes.contains(&0) {
            return Err(PK_STATUS_INVALID);
        }
        core::str::from_utf8(bytes).map_err(|_| PK_STATUS_INVALID)
    }
}
