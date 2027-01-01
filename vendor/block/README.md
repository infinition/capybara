# block 0.1.6

Source [crates.io](https://crates.io/crates/block/0.1.6), Steven Sheldon, MIT.

Metal and wgpu-hal use the original block API. This local copy takes the address
of the Apple runtime symbol without forming a reference to an uninhabited Rust
type (rust-lang/rust#74840). The C ABI is explicit. The upstream Objective-C
test harness is omitted. Remove this patch when the GPU stack moves to block2.
