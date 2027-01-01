#!/bin/sh
# tetrad-bootstrap.sh: one-shot boot installer staged by `tetrad-usb bootstrap` at
# /etc/init.d/S79tetrad-install (BusyBox ash 1.23.1, POSIX sh only).
#
# Runs during rcS immediately before S80drvinit (neither ZenWatchdog nor ZenUI is running yet).
# On every exit path (success or failure) it removes /etc/init.d/S79tetrad-install and unmounts
# /media/p4 if this script mounted it, so a failure can never boot-loop and S80drvinit runs
# normally.
#
# All staged files live in /media/p4/tetrad/bootstrap/ with expected MD5 sums in manifest.md5.
# Optional SSH credentials live in /media/p4/tetrad/bootstrap/ssh/ (authorized_keys and/or
# root.hash); SSH is staged OFF so no network port opens until the user enables it in Tetrad.
# Sourcing the file defines the functions and runs nothing (host tests set TD_ROOT).

TD_ROOT=${TD_ROOT:-}
TD_P4_DEV=${TD_P4_DEV:-/dev/mmcblk0p4}
TD_P4_MOUNT=$TD_ROOT/media/p4
TD_HOME=$TD_P4_MOUNT/tetrad
TD_STAGE=$TD_HOME/bootstrap
TD_LOG=$TD_HOME/bootstrap.log
TD_SELF=$TD_ROOT/etc/init.d/S79tetrad-install
TD_SCRIPTS='tetrad-launch.sh tetrad-launcher.sh tetrad-update.sh'
TD_MOUNTED_BY_US=0

td_boot_log() {
    echo "tetrad-bootstrap: $*"
    [ -d "$TD_HOME" ] && echo "$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo boot) $*" >>"$TD_LOG" 2>/dev/null
    return 0
}

td_boot_md5() {
    md5sum <"$1" | cut -c1-32
}

td_boot_cleanup() {
    if [ -f "$TD_SELF" ]; then
        rm -f "$TD_SELF"
    fi
    sync
    if [ "$TD_MOUNTED_BY_US" = 1 ]; then
        umount "$TD_P4_MOUNT" >/dev/null 2>&1 || true
        TD_MOUNTED_BY_US=0
    fi
}

td_boot_mount_p4() {
    # Host tests set TD_ROOT and pre-populate $TD_ROOT/media/p4 without a block device.
    [ -n "$TD_ROOT" ] && return 0
    if grep -q ' /media/p4 ' /proc/mounts 2>/dev/null; then
        return 0
    fi
    mkdir -p "$TD_P4_MOUNT" || return 1
    if mount -t ext4 "$TD_P4_DEV" "$TD_P4_MOUNT"; then
        TD_MOUNTED_BY_US=1
        return 0
    fi
    return 1
}

# Appends non-comment lines from $1 to $2 without duplicating existing lines or concatenating onto
# a final line that lacked a trailing newline.
td_boot_append_keys() {
    td_ak_src=$1
    td_ak_dst=$2
    touch "$td_ak_dst" || return 1
    if [ -s "$td_ak_dst" ] && [ -n "$(tail -c 1 "$td_ak_dst")" ]; then
        printf '\n' >>"$td_ak_dst" || return 1
    fi
    while IFS= read -r td_line || [ -n "$td_line" ]; do
        case $td_line in '' | '#'*) continue ;; esac
        grep -qxF -e "$td_line" "$td_ak_dst" || printf '%s\n' "$td_line" >>"$td_ak_dst" || return 1
    done <"$td_ak_src"
    chmod 600 "$td_ak_dst" || return 1
    return 0
}

# Stages optional SSH credentials (keys and/or salted $6$ hash) with SSH disabled by default.
td_boot_stage_ssh() {
    td_ssh_src=$TD_STAGE/ssh
    [ -d "$td_ssh_src" ] || return 0
    td_ssh_dst=$TD_HOME/ssh
    mkdir -p "$td_ssh_dst" || return 1
    chmod 700 "$td_ssh_dst" || return 1

    td_has_pw=0
    if [ -f "$td_ssh_src/authorized_keys" ]; then
        td_boot_append_keys "$td_ssh_src/authorized_keys" "$td_ssh_dst/authorized_keys" || return 1

        td_root_ssh=$TD_ROOT/root/.ssh
        mkdir -p "$td_root_ssh" && chmod 700 "$td_root_ssh" || return 1
        td_boot_append_keys "$td_ssh_src/authorized_keys" "$td_root_ssh/authorized_keys" || return 1
        td_boot_log "staged SSH authorized_keys"
    fi

    if [ -f "$td_ssh_src/root.hash" ]; then
        cp "$td_ssh_src/root.hash" "$td_ssh_dst/root.hash.tmp" &&
            chmod 600 "$td_ssh_dst/root.hash.tmp" &&
            mv -f "$td_ssh_dst/root.hash.tmp" "$td_ssh_dst/root.hash" || return 1
        td_has_pw=1
        td_boot_log "staged SSH password hash"
    fi

    # Keep SSH disabled by default; turn password_auth on only when a hash was staged so the user
    # only needs to flip SSH access on in Settings > Tetrad > SSH.
    if [ ! -f "$TD_HOME/ssh.json" ]; then
        if [ "$td_has_pw" = 1 ]; then
            echo '{"enabled":false,"password_auth":true}' >"$TD_HOME/ssh.json.tmp"
        else
            echo '{"enabled":false,"password_auth":false}' >"$TD_HOME/ssh.json.tmp"
        fi
        mv -f "$TD_HOME/ssh.json.tmp" "$TD_HOME/ssh.json" || return 1
    fi
    return 0
}

# Stages the selected Tetrad update channel (stable or nightly) into /media/p4/tetrad/updates.json.
td_boot_stage_channel() {
    [ -f "$TD_STAGE/channel" ] || return 0
    td_ch=$(tr -d '\r\n ' <"$TD_STAGE/channel")
    case $td_ch in
        stable | nightly)
            echo "{\"channel\":\"$td_ch\"}" >"$TD_HOME/updates.json.tmp" &&
                mv -f "$TD_HOME/updates.json.tmp" "$TD_HOME/updates.json" || return 1
            td_boot_log "staged update channel: $td_ch"
            ;;
        *)
            td_boot_log "ignored unknown staged channel: $td_ch"
            ;;
    esac
    return 0
}

td_manifest_has() {
    case " $td_verified " in
        *" $1 "*) return 0 ;;
        *) return 1 ;;
    esac
}

td_boot_install() {
    trap td_boot_cleanup EXIT
    if ! td_boot_mount_p4; then
        echo "tetrad-bootstrap: cannot mount $TD_P4_DEV on $TD_P4_MOUNT; skipping" >&2
        return 0
    fi
    if [ ! -f "$TD_STAGE/manifest.md5" ]; then
        td_boot_log "no $TD_STAGE/manifest.md5; nothing to install"
        return 0
    fi

    # Verify every staged file listed in manifest.md5 (`<32-hex>  <relative-path>`).
    td_verified=''
    while IFS= read -r td_entry || [ -n "$td_entry" ]; do
        case $td_entry in '') continue ;; esac
        td_want=$(printf '%s' "$td_entry" | cut -c1-32)
        td_rel=$(printf '%s' "$td_entry" | sed 's/^[0-9a-f]\{32\}[[:space:]]*//')
        case $td_rel in '' | /* | *..* | *' '* | *'	'*)
            td_boot_log "refused unsafe manifest path: $td_rel"
            return 0
            ;;
        esac
        td_path=$TD_STAGE/$td_rel
        if [ ! -f "$td_path" ]; then
            td_boot_log "missing staged file: $td_rel; nothing installed"
            return 0
        fi
        td_have=$(td_boot_md5 "$td_path")
        if [ -z "$td_have" ] || [ "$td_have" != "$td_want" ]; then
            td_boot_log "md5 mismatch for $td_rel ($td_have != $td_want); nothing installed"
            return 0
        fi
        td_verified="$td_verified $td_rel"
    done <"$TD_STAGE/manifest.md5"

    # Require manifest coverage for tetrad, every launcher script, and any optional staged files.
    for td_req in tetrad $TD_SCRIPTS; do
        if ! td_manifest_has "$td_req"; then
            td_boot_log "manifest.md5 is missing required file $td_req; nothing installed"
            return 0
        fi
    done
    for td_opt in channel ssh/authorized_keys ssh/root.hash; do
        if [ -f "$TD_STAGE/$td_opt" ] && ! td_manifest_has "$td_opt"; then
            td_boot_log "manifest.md5 is missing staged file $td_opt; nothing installed"
            return 0
        fi
    done

    for td_s in $TD_SCRIPTS; do
        if [ ! -f "$TD_STAGE/$td_s" ] || ! sh -n "$TD_STAGE/$td_s" 2>/dev/null; then
            td_boot_log "staged script $td_s missing or failed sh -n; nothing installed"
            return 0
        fi
    done

    if [ ! -f "$TD_STAGE/tetrad" ]; then
        td_boot_log "staged binary missing; nothing installed"
        return 0
    fi
    chmod 755 "$TD_STAGE/tetrad" || return 0

    # Check that S80drvinit matches a known stock or hooked file before moving anything.
    td_init=$TD_ROOT/etc/init.d/S80drvinit
    if [ ! -r "$td_init" ]; then
        td_boot_log "missing or unreadable $td_init; refused"
        return 0
    fi
    td_stock_md5=$(sed -n 's/^TD_INIT_STOCK_MD5=\([0-9a-f]\{32\}\).*/\1/p' "$TD_STAGE/tetrad-launcher.sh")
    td_hooked_md5=$(sed -n 's/^TD_INIT_HOOKED_MD5=\([0-9a-f]\{32\}\).*/\1/p' "$TD_STAGE/tetrad-launcher.sh")
    td_420_stock_md5=$(sed -n 's/^TD_INIT_420_STOCK_MD5=\([0-9a-f]\{32\}\).*/\1/p' "$TD_STAGE/tetrad-launcher.sh")
    td_420_hooked_md5=$(sed -n 's/^TD_INIT_420_HOOKED_MD5=\([0-9a-f]\{32\}\).*/\1/p' "$TD_STAGE/tetrad-launcher.sh")
    td_have_init=$(td_boot_md5 "$td_init")
    if [ -z "$td_have_init" ] || [ -z "$td_stock_md5" ] || [ -z "$td_hooked_md5" ] \
        || [ -z "$td_420_stock_md5" ] || [ -z "$td_420_hooked_md5" ]; then
        td_boot_log "could not compute S80drvinit md5 values; refused"
        return 0
    fi
    case $td_have_init in
        "$td_stock_md5" | "$td_hooked_md5" | "$td_420_stock_md5" | "$td_420_hooked_md5") ;;
        *)
            td_boot_log "S80drvinit md5 $td_have_init is not a known CorOS 4.1.x or 4.2.0 file; refused"
            return 0
            ;;
    esac

    # Check that the staged binary supports the running CorOS build.
    if ! ( cd "$TD_ROOT/opt/neuraldsp" && "$TD_STAGE/tetrad" run --check ); then
        td_boot_log "tetrad run --check failed; this CorOS build is not supported"
        return 0
    fi

    mkdir -p "$TD_HOME/bin" "$TD_HOME/launcher" || return 0
    cp "$TD_STAGE/tetrad" "$TD_HOME/bin/tetrad.part" &&
        chmod 755 "$TD_HOME/bin/tetrad.part" || return 0
    for td_s in $TD_SCRIPTS; do
        cp "$TD_STAGE/$td_s" "$TD_HOME/launcher/$td_s.part" &&
            chmod 755 "$TD_HOME/launcher/$td_s.part" || return 0
    done
    mv -f "$TD_HOME/bin/tetrad.part" "$TD_HOME/bin/tetrad" || return 0
    for td_s in $TD_SCRIPTS; do
        mv -f "$TD_HOME/launcher/$td_s.part" "$TD_HOME/launcher/$td_s" || return 0
    done
    sync

    if ! TD_ROOT="$TD_ROOT" sh "$TD_HOME/launcher/tetrad-launcher.sh" install-hook; then
        td_boot_log "tetrad-launcher.sh install-hook failed; stock CorOS will boot"
        return 0
    fi
    if ! TD_ROOT="$TD_ROOT" sh "$TD_HOME/launcher/tetrad-launcher.sh" arm; then
        td_boot_log "tetrad-launcher.sh arm failed; stock CorOS will boot"
        return 0
    fi

    td_boot_stage_ssh || td_boot_log "warning: SSH credential staging failed (Tetrad is still installed)"
    td_boot_stage_channel || td_boot_log "warning: update channel staging failed"
    rm -rf "$TD_STAGE"
    sync
    td_boot_log "install complete; handing off to hooked S80drvinit"
    return 0
}

case ${0##*/} in
    tetrad-bootstrap.sh | S79tetrad-install) td_boot_install "$@"; exit $? ;;
esac
