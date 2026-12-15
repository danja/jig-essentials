// crates/jig-dsp/src/cell.rs

use core::cell::UnsafeCell;
use core::mem::MaybeUninit;

/// Where a plugin module keeps its state: a static, built once at init.
///
/// Why not `Option<State>`: Rust stores `None` in any spare bit pattern a
/// field of `State` has (an enum, a bool, an `Option` inside), and a `None`
/// spelt that way is a non-zero byte. A static that is not all zeros goes
/// into the module's data section whole, zeros included: JigLimit's 136 KB.
/// `MaybeUninit` has no such pattern and a `bool` of false is zero, so this
/// cell is zero memory however `State` changes.
///
/// Single-threaded by contract: a worklet calls into its module from one
/// thread only.
pub struct StateCell<T> {
    value: UnsafeCell<MaybeUninit<T>>,
    ready: UnsafeCell<bool>,
}

// See above: the module has one thread.
unsafe impl<T> Sync for StateCell<T> {}

impl<T> StateCell<T> {
    pub const fn new() -> Self {
        Self { value: UnsafeCell::new(MaybeUninit::uninit()), ready: UnsafeCell::new(false) }
    }

    /// The state, built by `make` the first time. Call it first from init,
    /// so building never happens on the audio path.
    ///
    /// # Safety
    /// The caller holds no other reference from this cell: one call at a
    /// time, on one thread, as an exported function's body does.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self, make: impl FnOnce() -> T) -> &mut T {
        let ready = &mut *self.ready.get();
        let slot = &mut *self.value.get();
        if !*ready {
            slot.write(make());
            *ready = true;
        }
        slot.assume_init_mut()
    }
}

impl<T> Default for StateCell<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_once() {
        let cell = StateCell::new();
        let mut built = 0;
        unsafe {
            *cell.get(|| {
                built += 1;
                5
            }) += 1;
            assert_eq!(*cell.get(|| 0), 6);
        }
        assert_eq!(built, 1);
    }
}
