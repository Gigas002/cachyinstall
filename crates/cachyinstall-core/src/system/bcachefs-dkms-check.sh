#!/bin/sh
# cachyinstall: make sure every installed kernel has a bcachefs module.
#
# Runs after pacman's DKMS hook (from 71-bcachefs-dkms-check.hook) and once during the
# install. For a kernel whose module is missing it rebuilds bcachefs-dkms with known,
# narrowly detected fixes for released bcachefs versions that don't build against a
# newer kernel; the source in /usr/src is restored after each build. Exits 1, naming
# the kernels, if any kernel is still without the module: with a bcachefs root,
# don't reboot into it.
set -u

src=$(find /usr/src -maxdepth 1 -name 'bcachefs-*' -print 2>/dev/null | sort | tail -n 1)
[ -n "$src" ] || { echo "cachyinstall: bcachefs-dkms is not installed" >&2; exit 1; }
ver=${src##*/bcachefs-}

has_module() { modinfo -k "$1" -F filename bcachefs >/dev/null 2>&1; }

# Edits $1 with sed script $2, keeping the original to restore after the build.
edited=""
fix() {
    [ -f "$1" ] || return 0
    [ -e "$1.cachyinstall-orig" ] || cp "$1" "$1.cachyinstall-orig"
    sed -i "$2" "$1"
    edited="$edited $1"
}
restore() {
    for f in $edited; do
        [ -e "$f.cachyinstall-orig" ] && mv "$f.cachyinstall-orig" "$f"
    done
    edited=""
}
trap restore EXIT INT TERM

missing=""
for kdir in /usr/lib/modules/*/; do
    kver=$(basename "$kdir")
    [ -e "${kdir}vmlinuz" ] || continue
    has_module "$kver" && continue
    build=${kdir}build
    if [ ! -d "$build" ]; then
        echo "cachyinstall: $kver: no headers installed, can't build bcachefs" >&2
        missing="$missing $kver"
        continue
    fi

    # Known breakages of released bcachefs versions against newer kernels. Each fix
    # applies only where its signature matches.
    why=""
    major=${kver%%.*}; rest=${kver#*.}; minor=${rest%%.*}
    # Kernels before 6.19 with the inode_state helpers backported (6.18.64+ LTS) clash
    # with bcachefs's own copies of them.
    fsh=$src/src/fs/bcachefs/vfs/fs.h
    if [ "$major" -lt 6 ] || { [ "$major" -eq 6 ] && [ "$minor" -lt 19 ]; }; then
        if grep -q 'inode_state_set_raw' "$build/include/linux/fs.h" 2>/dev/null &&
            grep -q '^static inline void inode_state_set_raw' "$fsh" 2>/dev/null; then
            fix "$fsh" '/^#if LINUX_VERSION_CODE < KERNEL_VERSION(6,19,0)$/{N;/inode_state_read(struct inode \*inode)/s/^#if .*\n/#if 0\n/}'
            why="$why, backported inode_state helpers"
        fi
    fi
    # Kernel 7.3.6 renamed the Rust workqueue::system_unbound() to system_dfl().
    aex=$src/src/fs/bcachefs/util/async_exec.rs
    rmeta=$build/rust/libkernel.rmeta
    if [ -f "$rmeta" ] && ! grep -qa 'system_unbound' "$rmeta" && grep -qa 'system_dfl' "$rmeta" &&
        grep -q 'kernel::workqueue::system_unbound()' "$aex" 2>/dev/null; then
        fix "$aex" 's/kernel::workqueue::system_unbound()/kernel::workqueue::system_dfl()/'
        why="$why, Rust workqueue::system_unbound renamed to system_dfl"
    fi
    # Kernel 7.3 dropped task_euid(); the vendored Rust stack (used when rustc doesn't
    # match the kernel's) still calls it. task_cred_xxx() is what it expanded to.
    th=$src/src/fs/bcachefs/vendor/kernel-rust/helpers/task.c
    if grep -q 'return task_euid(task);' "$th" 2>/dev/null &&
        ! grep -q 'define task_euid' "$build/include/linux/cred.h" 2>/dev/null; then
        fix "$th" 's/return task_euid(task);/return task_cred_xxx(task, euid);/'
        why="$why, task_euid() removed (vendored Rust helpers)"
    fi
    if [ -n "$why" ]; then
        echo "cachyinstall: $kver: rebuilding bcachefs $ver with fixes for:${why#,}"
        dkms install --force --no-depmod "bcachefs/$ver" -k "$kver" >/dev/null 2>&1 || true
        restore
        depmod "$kver"
    fi

    if has_module "$kver"; then
        echo "cachyinstall: $kver: bcachefs module built"
    else
        echo "cachyinstall: $kver: bcachefs $ver does not build (see /var/lib/dkms/bcachefs/$ver/build/make.log)" >&2
        missing="$missing $kver"
    fi
done

if [ -n "$missing" ]; then
    echo "cachyinstall: no bcachefs module for:$missing. A bcachefs root can't boot with these kernels;" >&2
    echo "cachyinstall: wait for a bcachefs-dkms update, or boot another kernel." >&2
    exit 1
fi
