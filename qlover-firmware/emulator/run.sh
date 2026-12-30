#!/usr/bin/env bash
# Runs the engine with a table in QEMU, checks that it does the same as on this computer, and
# prints the memory that it takes.
#
# Usage: run.sh <TABLE> [<TARGET>] [<STROKES>]
set -euo pipefail

table=$(realpath "$1")
target=${2:-thumbv7em-none-eabihf}
strokes=${3:-2000}
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../..
out=$root/target/emulator/$target
mkdir -p "$out"

case $target in
thumbv6m-none-eabi) board=mps2-an385 cpu=(-mcpu=cortex-m0plus) ;;
thumbv7em-none-eabihf) board=mps2-an386 cpu=(-mcpu=cortex-m4 -mfpu=fpv4-sp-d16 -mfloat-abi=hard) ;;
*)
    echo "no board for $target" >&2
    exit 1
    ;;
esac

cd "$root"
cargo build --quiet -p qlover-firmware --profile firmware --target "$target" &
cargo build --quiet -p qlover-firmware
wait $!

flags=(-I "$here/../include" -DHEAP_SIZE=200000 "-DSTROKES=$strokes" "-DTABLE=\"$table\"")
arm-none-eabi-gcc "${cpu[@]}" -mthumb -Os -ffunction-sections -Wall -Wextra "${flags[@]}" \
    "$here"/{main.c,start.c,table.S} "target/$target/firmware/libqlover_firmware.a" \
    -nostartfiles --specs=rdimon.specs -Wl,--gc-sections,-z,noexecstack -T "$here/board.ld" -o "$out/emulated.elf"
qemu-system-arm -M "$board" -nographic -semihosting -kernel "$out/emulated.elf" >"$out/emulated.txt"

libs=(-lpthread -ldl -lm)
[[ $(uname) == Darwin ]] && libs=()
table_object=$out/table.o
if [[ $(uname) == Darwin ]]; then
    sed -e 's/\.section .*/.const/' -e 's/table/_table/g' "$here/table.S" >"$out/table.S"
    cc "${flags[@]}" -c "$out/table.S" -o "$table_object"
else
    cc "${flags[@]}" -c "$here/table.S" -o "$table_object"
fi
cc "${flags[@]}" "$here/main.c" "$table_object" target/debug/libqlover_firmware.a \
    "${libs[@]}" -o "$out/native"
"$out/native" >"$out/native.txt" 2>/dev/null
diff -q "$out/native.txt" "$out/emulated.txt"
echo "$strokes strokes do the same"
