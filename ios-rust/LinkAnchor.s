# Xcode needs one source object to schedule its linker and Info.plist phases.
# No executable instructions: _main and all application code are Rust.
.text
.globl _nightwell_build_anchor
_nightwell_build_anchor:
