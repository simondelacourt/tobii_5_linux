//! Minimal support for the two freestanding x64 MSVC targets.
// MSVC requires this marker when floating point instructions are used.
#[unsafe(no_mangle)]
static _fltused: i32 = 0x9875;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // No unwinding across the foreign ABI.
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}
