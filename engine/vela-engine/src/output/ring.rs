//! Gyűrűpuffer egy író és egy olvasó szál között, zár nélkül.
//!
//! A visszahívásos kimeneteknél (ASIO) a lejátszó szála ír bele, a hangkártya meghajtójának
//! valós idejű szála olvas belőle. Az olvasó soha nem vár és nem foglal memóriát, így a
//! meghajtó szála nem akadhat el a lejátszón.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Ring {
    buf: UnsafeCell<Box<[u8]>>,
    cap: usize,
    /// Az eddig beírt bájtok száma (csak az író növeli).
    written: AtomicUsize,
    /// Az eddig kiolvasott bájtok száma (csak az olvasó növeli).
    read: AtomicUsize,
}

// Az író csak a `written`-t, az olvasó csak a `read`-et növeli, és mindkettő csak a saját,
// a másik által már elengedett tartományához nyúl.
unsafe impl Sync for Ring {}
unsafe impl Send for Ring {}

impl Ring {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            buf: UnsafeCell::new(vec![0; capacity].into_boxed_slice()),
            cap: capacity,
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        }
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    /// Olvasásra váró bájtok.
    pub fn len(&self) -> usize {
        self.written.load(Ordering::Acquire).wrapping_sub(self.read.load(Ordering::Acquire))
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Szabad hely bájtban.
    pub fn free(&self) -> usize {
        self.cap - self.len()
    }

    /// Legfeljebb a szabad helynyit írja be; visszaadja, mennyit. Csak az író szál hívhatja.
    pub fn push(&self, data: &[u8]) -> usize {
        let w = self.written.load(Ordering::Relaxed);
        let r = self.read.load(Ordering::Acquire);
        let n = data.len().min(self.cap - w.wrapping_sub(r));
        if n == 0 {
            return 0;
        }
        let at = w % self.cap;
        let first = n.min(self.cap - at);
        // SAFETY: a [w, w+n) tartományt az olvasó már kiolvasta (vagy még sosem írtuk), és amíg a
        // `written` nem nő, nem is nyúl hozzá.
        unsafe {
            let base = (*self.buf.get()).as_mut_ptr();
            std::ptr::copy_nonoverlapping(data.as_ptr(), base.add(at), first);
            std::ptr::copy_nonoverlapping(data.as_ptr().add(first), base, n - first);
        }
        self.written.store(w.wrapping_add(n), Ordering::Release);
        n
    }

    /// Legfeljebb `out.len()` bájtot olvas ki; visszaadja, mennyit. Csak az olvasó szál hívhatja.
    pub fn pop(&self, out: &mut [u8]) -> usize {
        let r = self.read.load(Ordering::Relaxed);
        let w = self.written.load(Ordering::Acquire);
        let n = out.len().min(w.wrapping_sub(r));
        if n == 0 {
            return 0;
        }
        let at = r % self.cap;
        let first = n.min(self.cap - at);
        // SAFETY: a [r, r+n) tartományt az író már beírta és elengedte (Release a `written`-en).
        unsafe {
            let base = (*self.buf.get()).as_ptr();
            std::ptr::copy_nonoverlapping(base.add(at), out.as_mut_ptr(), first);
            std::ptr::copy_nonoverlapping(base, out.as_mut_ptr().add(first), n - first);
        }
        self.read.store(r.wrapping_add(n), Ordering::Release);
        n
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn wraps_around_without_losing_bytes() {
        let ring = Ring::new(7);
        let mut out = [0u8; 5];
        assert_eq!(ring.push(&[1, 2, 3, 4, 5]), 5);
        assert_eq!(ring.pop(&mut out[..3]), 3);
        assert_eq!(&out[..3], &[1, 2, 3]);
        assert_eq!(ring.free(), 5);
        assert_eq!(ring.push(&[6, 7, 8, 9, 10, 11]), 5, "csak a szabad helynyi fér be");
        assert_eq!(ring.len(), 7);
        let mut all = [0u8; 8];
        assert_eq!(ring.pop(&mut all), 7);
        assert_eq!(&all[..7], &[4, 5, 6, 7, 8, 9, 10]);
        assert!(ring.is_empty());
        assert_eq!(ring.pop(&mut all), 0);
    }

    #[test]
    fn two_threads_see_the_same_stream() {
        let ring = Arc::new(Ring::new(1000));
        let total = 200_000usize;
        let writer = {
            let ring = ring.clone();
            std::thread::spawn(move || {
                let mut next = 0usize;
                while next < total {
                    let chunk: Vec<u8> = (next..(next + 333).min(total)).map(|i| (i % 251) as u8).collect();
                    let n = ring.push(&chunk);
                    next += n;
                    if n == 0 {
                        std::thread::yield_now();
                    }
                }
            })
        };
        let mut got = 0usize;
        let mut buf = [0u8; 97];
        while got < total {
            let n = ring.pop(&mut buf);
            for (k, b) in buf[..n].iter().enumerate() {
                assert_eq!(*b, ((got + k) % 251) as u8, "a {}. bájt", got + k);
            }
            got += n;
            if n == 0 {
                std::thread::yield_now();
            }
        }
        writer.join().unwrap();
    }
}
