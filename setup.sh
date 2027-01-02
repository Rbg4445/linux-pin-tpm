#!/bin/bash
# Installs linux-pin-tpm, or removes it again. See README.md.
#
# The rule for every step: whenever this stops halfway, logging in with the
# password still works. So files appear complete or not at all, PAM learns about
# the module last, and forgets it first.
set -euo pipefail

# "yes" in the copy that a package installs as linux-pin-tpm-setup. The files
# then belong to the package manager; this only turns things on and off.
# "local" in the copy that ./setup.sh install leaves in /usr/local/bin, so that the
# settings window can run it as root: a file of root, not one in someone's home.
PACKAGED=no

BIN=/usr/local/bin
UNIT=/etc/systemd/system/linux-pin-tpmd.service
PACKAGED_UNIT=/usr/lib/systemd/system/linux-pin-tpmd.service
SHELLS=/usr/share/plasma/shells
BOX=org.linux_pin_tpm.lockscreen
KWIN=/etc/systemd/user/plasma-kwin_wayland.service.d/linux-pin-tpm.conf
MODULE=pam_linux_pin_tpm.so
TPM=/dev/tpmrm0
UHID_UNIT=/etc/systemd/system/linux-pin-tpm-uhid.service
WATCH_UNIT=/etc/systemd/user/linux-pin-tpm-watch.service
AGENT_UNIT=/etc/systemd/user/linux-pin-tpm-passkey.service
SETTINGS=/usr/local/share/applications/linux-pin-tpm-settings.desktop
MARK='# linux-pin-tpm: the next line offers the PIN; setup.sh removes both'
# The dash: say nothing if the module is missing.
LINE="-auth sufficient $MODULE"
CREATED='# linux-pin-tpm: this file was created by setup.sh from'

if [ $PACKAGED = yes ]; then
    SELF=linux-pin-tpm-setup
    BIN=/usr/bin
    UNIT=$PACKAGED_UNIT
    UHID_UNIT=/usr/lib/systemd/system/linux-pin-tpm-uhid.service
elif [ $PACKAGED = local ]; then
    SELF=linux-pin-tpm-setup
else
    SELF=./setup.sh
fi

# The language of the session, or else of the system.
turkish=no
language=${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}
[ -n "$language" ] || language=$(sed -n 's/^LANG="\{0,1\}//p' /etc/locale.conf /etc/default/locale 2>/dev/null | head -n 1 || true)
case $language in tr | tr[_.]*) turkish=yes ;; esac

usage() {
    if [ $turkish = yes ]; then
        echo "kullanım: $SELF <komut>"
        cat <<USAGE

  install             kur, PIN belirle ve KDE ekranının kilidini onunla aç;
                      güncellemek için yeniden çalıştır
  install passkey     aynısı, ama yalnızca siteler için: tarayıcıda passkey;
                      bu bilgisayara girişte hiçbir şey değişmez
  enable  YER         orada PIN kullan: sudo, kde veya gnome (kilit ekranı), admin
                      (yönetici izni isteyen pencereler)
  disable YER         orada yalnızca şifre kullan
  enable  passkey     tarayıcılara PIN'li passkey sun (deneysel)
  disable passkey     bunu durdur; passkey'ler ~/.local/share/linux-pin-tpm içinde kalır
USAGE
        [ $PACKAGED = no ] || echo "  off                 her şeyi kapat ama PIN'leri sakla"
        cat <<USAGE
  uninstall           her şeyi geri al, bütün PIN'leri ve onlarla
                      passkey'leri sil
  status              neyin açık olduğunu göster
  check               bu bilgisayarda PIN'i zayıflatan şeyleri ara
  packages            bu dağıtımda gereken paketleri kuran komutu yaz
  report              hata bildirimi için gerekenleri yaz; isim ve PIN içermez

Şifren her yerde çalışmaya devam eder.
USAGE
        exit 2
    fi
    [ $PACKAGED = no ] || cat <<USAGE
usage: linux-pin-tpm-setup <command>

  install             start the daemon, set your PIN, and use it to unlock the
                      KDE screen
  install passkey     the same, but only for websites: passkeys in browsers, and
                      nothing about logging in to this computer changes
  enable  WHERE       use the PIN there: sudo, kde or gnome (the lock screen), admin (the
                      windows that ask before a program acts as administrator)
  disable WHERE       use only the password there
  enable  passkey     offer passkeys behind the PIN to browsers (experimental)
  disable passkey     stop that; the passkeys stay in ~/.local/share/linux-pin-tpm
  off                 turn everything off but keep the PINs
  uninstall           turn everything off and delete all PINs, and with
                      them the passkeys
  status              show what is in use
  check               look for what weakens the PIN on this computer
  packages            print the command that installs what this needs
  report              print what a bug report needs; no names, no PINs

Your password keeps working everywhere.
USAGE
    [ $PACKAGED = yes ] || cat <<USAGE
usage: ./setup.sh <command>

  install             build and install, set your PIN, and use it to unlock the
                      KDE screen; run it again to update
  install passkey     the same, but only for websites: passkeys in browsers, and
                      nothing about logging in to this computer changes
  enable  WHERE       use the PIN there: sudo, kde or gnome (the lock screen), admin (the
                      windows that ask before a program acts as administrator)
  disable WHERE       use only the password there
  enable  passkey     offer passkeys behind the PIN to browsers (experimental)
  disable passkey     stop that; the passkeys stay in ~/.local/share/linux-pin-tpm
  uninstall           undo everything and delete all PINs, and with them
                      the passkeys
  status              show what is in use
  check               look for what weakens the PIN on this computer
  packages            print the command that installs what this needs
  report              print what a bug report needs; no names, no PINs

Your password keeps working everywhere.
USAGE
    exit 2
}

# Each takes the words in English and in Turkish.
tell() { [ $turkish = yes ] && echo "$2" || echo "$1"; }
say() { tell "- $1" "- $2"; }
warn() { tell "! $1" "! $2"; }
die() { tell "error: $1" "hata: $2" >&2; exit 1; }

module_dir() {
    local dir
    for dir in /usr/lib/x86_64-linux-gnu/security /usr/lib/aarch64-linux-gnu/security \
        /usr/lib64/security /usr/lib/security; do
        [ -e "$dir/pam_unix.so" ] && { echo "$dir"; return; }
    done
    die "no PAM modules found on this system" \
        "bu sistemde PAM modülü bulunamadı"
}

# The command that installs what this needs, for building it and for running it.
packages() {
    local id like
    id=$(. /etc/os-release 2>/dev/null && echo "${ID:-}") || true
    like=$(. /etc/os-release 2>/dev/null && echo "${ID_LIKE:-}") || true
    case " $id $like " in
        *" arch "*) echo "sudo pacman -S --needed rust gcc pkgconf tpm2-tss qt6-declarative" ;;
        *" debian "* | *" ubuntu "*)
            echo "sudo apt install cargo g++ pkg-config libtss2-dev libpam0g-dev libsystemd-dev tpm-udev qmake6 qt6-declarative-dev qml6-module-qtquick qml6-module-qtquick-window" ;;
        *" fedora "* | *" rhel "*)
            echo "sudo dnf install cargo gcc-c++ pkgconf-pkg-config tpm2-tss-devel pam-devel systemd-devel qt6-qtdeclarative-devel" ;;
        *suse*)
            echo "sudo zypper install cargo gcc-c++ pkgconf-pkg-config tpm2-0-tss tpm2-0-tss-devel pam-devel systemd-devel qt6-declarative-devel qt6-declarative-imports" ;;
        *) return 1 ;;
    esac
}

# What to do about something that is missing, where it is known.
hint() {
    local command
    command=$(packages) || return 0
    [ $turkish = yes ] && echo "; şunu çalıştır: $command" || echo "; run: $command"
}

# Better now than halfway.
check_system() {
    [ -d /run/systemd/system ] || die "this needs systemd, which does not run here" \
        "bunun için systemd gerekli, burada çalışmıyor"
    [ $PACKAGED = yes ] || [ -w "$(module_dir)" ] || die "/usr is read-only here, as on Fedora Atomic, SteamOS or MicroOS; not supported yet" \
        "burada /usr salt okunur (Fedora Atomic, SteamOS, MicroOS gibi); henüz desteklenmiyor"
}

# Some systems (openSUSE) let sudo ask for the password of root instead of one's own.
# Then sudo never asks for the user's PIN either.
sudo_wants_root() {
    local last
    [ -n "${SUDO_USER:-}" ] || return 1
    last=$(LC_ALL=C sudo -n -l -U "$SUDO_USER" 2>/dev/null | grep -oE '!?\<(targetpw|rootpw|runaspw)\>' | tail -n 1) || return 1
    [[ $last != !* ]]
}

# put MODE SOURCE TARGET: the target is the old file or the whole new one, even
# if the power fails.
put() {
    local tmp
    mkdir -p "$(dirname "$3")"
    tmp=$(mktemp "$(dirname "$3")/.linux-pin-tpm.XXXXXX")
    if ! { cat "$2" >"$tmp" && chmod "$1" "$tmp" && sync "$tmp" && mv -f "$tmp" "$3"; }; then
        rm -f "$tmp"
        die "cannot write $3" "$3 yazılamadı"
    fi
}

pam_file() {
    case $1 in
        sudo | sudo-i | kde) echo "/etc/pam.d/$1" ;;
        # GDM asks for GNOME's lock screen. The module tells that from a login.
        gnome) echo /etc/pam.d/gdm-password ;;
        # The windows that ask before a program may act as administrator.
        admin) echo /etc/pam.d/polkit-1 ;;
        *) usage ;;
    esac
}

# Debian and Ubuntu have a file of its own for sudo -i. Elsewhere it does not exist
# or includes the one for sudo.
own_sudo_i() {
    [ -e /etc/pam.d/sudo-i ] && ! grep -qE '^[^#]*(include|substack)[[:space:]]+sudo([[:space:]]|$)' /etc/pam.d/sudo-i
}

enabled() { grep -qs "^[^#]*$MODULE" "$(pam_file "$1")"; }

# Modules that must also agree, but which the PIN skips, being asked first.
skipped() {
    # Debian's GDM keeps root out like this; so does our module.
    sed -E '/pam_succeed_if\.so[[:space:]]+user != root/d' "$1" | sed -nE 's/^[[:space:]]*-?auth[[:space:]]+(required|requisite|\[[^]]*\])[[:space:]]+([^[:space:]]*\/)?(pam_[a-z0-9_]+\.so).*/\3/p' |
        grep -vxE 'pam_(env|unix|deny|permit|selinux_permit|faillock|faildelay|nologin|linux_pin_tpm)\.so' | sort -u | tr '\n' ' ' || true
}

# Without our lines.
stripped() {
    awk -v mark="$MARK" -v line="$LINE" \
        '$0 == mark { after = 1; next } after && $0 == line { after = 0; next } { after = 0 } 1' "$1"
}

# Where SELinux is on, it keeps GDM away from programs it does not know. This lets GDM,
# which decides about logins anyway, talk to services without rules of their own.
selinux_allow() {
    [ -e /sys/fs/selinux/enforce ] && command -v semodule >/dev/null || return 0
    cat >"$work/linux-pin-tpm.cil" <<'CIL'
(allow xdm_t var_run_t (sock_file (write)))
(allow xdm_t unconfined_service_t (unix_stream_socket (connectto)))
CIL
    semodule -i "$work/linux-pin-tpm.cil" || die "SELinux does not take the rule that GDM needs" \
        "SELinux, GDM'in ihtiyaç duyduğu kuralı kabul etmedi"
}

selinux_forget() {
    command -v semodule >/dev/null || return 0
    ! semodule -l 2>/dev/null | grep -q '^linux-pin-tpm\b' || semodule -r linux-pin-tpm 2>/dev/null ||
        say "SELinux kept a rule; remove it with: semodule -r linux-pin-tpm" \
        "SELinux'ta bir kural kaldı; silmek için: semodule -r linux-pin-tpm"
}

enable() {
    local file source tmp others
    file=$(pam_file "$1")
    enabled "$1" && { say "$1 already offers the PIN" "$1 zaten PIN soruyor"; return; }
    # A module that cannot be loaded must never get into a PAM file.
    [ -e "$(module_dir)/$MODULE" ] || die "not installed yet; run $SELF install" \
        "henüz kurulu değil; çalıştır: $SELF install"
    [ -z "$(LD_BIND_NOW=1 LD_PRELOAD="$(module_dir)/$MODULE" /bin/true 2>&1)" ] || die "$MODULE does not load" "$MODULE yüklenemiyor"
    [ -L "$file" ] && die "$file is a link, which another tool manages; not touching it" \
        "$file başka bir aracın yönettiği bir bağlantı; dokunulmadı"
    source=$file
    if [ ! -e "$file" ]; then
        source=/usr/lib/pam.d/${file##*/}
        [ -e "$source" ] || die "there is no PAM file for $1" "$1 için PAM dosyası yok"
    fi
    grep -qE '^[[:space:]]*(-?auth|@include)[[:space:]]' "$source" || die "$source looks unusual; not touching it" \
        "$source alışılmışın dışında görünüyor; dokunulmadı"
    [ "$1" != gnome ] || selinux_allow
    tmp=$(mktemp)
    {
        [ "$source" = "$file" ] || echo "$CREATED $source"
        awk -v mark="$MARK" -v line="$LINE" \
            '!done && /^[ \t]*(-?auth|@include)[ \t]/ { print mark; print line; done = 1 } 1' "$source"
    } >"$tmp"
    put "$(stat -c %a "$source")" "$tmp" "$file"
    rm -f "$tmp"
    say "$1 offers the PIN ($file)" "$1 artık PIN soruyor ($file)"
    if [ "$1" = sudo ] && sudo_wants_root; then
        say "but sudo asks for root's password here, not for yours, so it will not ask for your PIN; on openSUSE the package sudo-policy-wheel-auth-self changes that for the group wheel" \
        "ama burada sudo senin değil root'un şifresini istiyor, bu yüzden PIN'ini sormaz; openSUSE'de sudo-policy-wheel-auth-self paketi bunu wheel grubu için değiştirir"
    fi
    others=$(skipped "$file")
    [ -z "$others" ] || say "note: the PIN is enough by itself there; it skips $others" \
        "dikkat: orada PIN tek başına yeter, şunlar atlanır: $others"
}

disable() {
    local file source tmp
    file=$(pam_file "$1")
    enabled "$1" || return 0
    tmp=$(mktemp)
    stripped "$file" >"$tmp"
    if grep -q "^[^#]*$MODULE" "$tmp"; then
        rm -f "$tmp"
        die "$file names $MODULE in a line this script did not write; remove it yourself" \
        "$file içindeki $MODULE satırını bu betik yazmadı; o satırı kendin sil"
    fi
    source=$(sed -n "1s|^$CREATED ||p" "$file")
    if [ -n "$source" ]; then
        sed -i 1d "$tmp"
    fi
    if [ -n "$source" ] && [ "$(<"$tmp")" = "$(<"$source")" ]; then
        rm -f "$file"
    else
        put "$(stat -c %a "$file")" "$tmp" "$file"
        [ -z "$source" ] || say "$file stays, because it differs from $source by now; delete it if you did not change it" \
        "$file duruyor, çünkü artık $source ile aynı değil; sen değiştirmediysen sil"
    fi
    rm -f "$tmp"
    [ "$1" != gnome ] || selinux_forget
    say "$1 uses only the password" "$1 yalnızca şifre soruyor"
}

enable_passkey() {
    [ -S /run/linux-pin-tpm/socket ] || die "not installed yet; run $SELF install" \
        "henüz kurulu değil; çalıştır: $SELF install"
    if [ $PACKAGED = no ]; then
        copy_passkey
    elif [ ! -e $UHID_UNIT ] || [ ! -e $BIN/linux-pin-tpm-dialog ]; then
        die "passkeys are not installed; run ./setup.sh install passkey in the folder with the source" \
        "passkey kurulu değil; kaynak klasöründe çalıştır: ./setup.sh install passkey"
    elif ldd $BIN/linux-pin-tpm-dialog | grep -q 'not found'; then
        die "the PIN window needs Qt 6$(hint)" \
        "PIN penceresi için Qt 6 gerekli$(hint)"
    fi
    systemctl daemon-reload
    systemctl enable --quiet linux-pin-tpm-uhid
    systemctl restart linux-pin-tpm-uhid
    systemctl --global enable --quiet linux-pin-tpm-passkey
    { ! enabled sudo && ! enabled admin; } || has_admin_pin || say "note: the same PIN now also makes someone administrator; see SECURITY.md" \
        "dikkat: aynı PIN yönetici izni de veriyor; bak: SECURITY.tr.md"
    say "browsers can use passkeys with the PIN after you log out and in again" \
        "oturumu kapatıp yeniden açınca tarayıcılar PIN'li passkey kullanabilir"
}

copy_passkey() {
    local file
    for file in linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
        [ -e "target/release/$file" ] || die "not built yet; run this as your normal user" \
        "henüz derlenmedi; bunu normal kullanıcınla çalıştır"
    done
    # A daemon from before passkeys does not know what the others ask of it.
    [ "$(sha256sum <target/release/linux-pin-tpmd)" = "$(sha256sum <$BIN/linux-pin-tpmd)" ] || die "update first: ./setup.sh install" "önce güncelle: ./setup.sh install"
    for file in linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
        put 755 "target/release/$file" "$BIN/$file"
    done
    put 644 dist/linux-pin-tpm-uhid.service $UHID_UNIT
    put 644 dist/linux-pin-tpm-passkey.service $AGENT_UNIT
}

disable_passkey() {
    [ -e $UHID_UNIT ] || return 0
    systemctl --global disable --quiet linux-pin-tpm-passkey || true
    systemctl disable --quiet --now linux-pin-tpm-uhid || true
    say "browsers no longer see passkeys from here" \
        "tarayıcılar artık buradaki passkey'leri görmüyor"
}

install_box() {
    [ -e "$SHELLS/org.kde.plasma.desktop/contents/lockscreen/LockScreen.qml" ] || return 1
    [ $PACKAGED != no ] || copy_box
    [ -e "$SHELLS/$BOX" ] || return 1
    # Only for KWin, which starts the lock screen. The desktop keeps its shell.
    printf '[Service]\nEnvironment=PLASMA_DEFAULT_SHELL=%s\n' "$BOX" >"$work/kwin"
    put 644 "$work/kwin" "$KWIN"
}

copy_box() {
    local new
    # A lock screen that starts between the two moves shows Plasma's own.
    # In an "if", bash does not stop at errors by itself.
    if ! { new=$(mktemp -d "$SHELLS/.linux-pin-tpm.XXXXXX") && cp -r kde/metadata.json kde/contents "$new/" &&
        chmod -R u=rwX,go=rX "$new" && sync -f "$new" && rm -rf "${SHELLS:?}/$BOX" && mv "$new" "$SHELLS/$BOX"; }; then
        [ -z "$new" ] || rm -rf "$new"
        die "cannot write $SHELLS/$BOX" "$SHELLS/$BOX yazılamadı"
    fi
}

check_build() {
    local file bad
    [ ! -e $PACKAGED_UNIT ] || die "already installed by your package manager; use linux-pin-tpm-setup" \
        "paket yöneticinle zaten kurulmuş; linux-pin-tpm-setup kullan"
    for file in linux-pin-tpm linux-pin-tpmd libpam_linux_pin_tpm.so; do
        [ -e "target/release/$file" ] || die "not built yet; run this as your normal user" \
        "henüz derlenmedi; bunu normal kullanıcınla çalıştır"
        bad=$(ldd "target/release/$file" | grep 'not found' || true)
        [ -z "$bad" ] || die "missing libraries$(hint)"$'\n'"$bad" \
        "eksik kitaplıklar var$(hint)"$'\n'"$bad"
    done
}

# copy_daemon [passkey]
copy_daemon() {
    put 755 target/release/linux-pin-tpm $BIN/linux-pin-tpm
    put 755 target/release/linux-pin-tpmd $BIN/linux-pin-tpmd
    # Without a PIN for this computer there is no need for the PAM module.
    if [ "${1:-}" != passkey ] || [ -e "$(module_dir)/$MODULE" ]; then
        put 755 target/release/libpam_linux_pin_tpm.so "$(module_dir)/$MODULE"
    fi
    put 644 dist/linux-pin-tpmd.service $UNIT
    put 644 dist/linux-pin-tpm-watch.service $WATCH_UNIT
    # Not built where Qt's development files are missing.
    if [ -e target/release/linux-pin-tpm-dialog ]; then
        put 755 target/release/linux-pin-tpm-dialog $BIN/linux-pin-tpm-dialog
        put 644 dist/linux-pin-tpm-settings.desktop $SETTINGS
        copy_passkey # off until someone turns it on
    fi
    sed 's/^PACKAGED=no$/PACKAGED=local/' setup.sh >"$work/setup"
    put 755 "$work/setup" $BIN/linux-pin-tpm-setup
}

# do_install [passkey] [guided]
do_install() {
    local uid=${SUDO_UID:-0} only= pin=0
    if [ "${1:-}" = passkey ]; then
        only=passkey
        shift
    fi
    check_system
    [ $PACKAGED = yes ] || check_build
    [ -c "$TPM" ] || die "no TPM 2.0 at $TPM; it may be turned off in the firmware (fTPM, PTT)" \
        "$TPM yok, yani TPM 2.0 bulunamadı; BIOS'ta kapalı olabilir (fTPM, PTT)"
    # The rule that gives the chip to the group may have come only a moment ago, with the
    # packages. Then udev has not applied it yet.
    [ "$(stat -c %G "$TPM")" = tss ] || ! udevadm trigger --action=change --settle "$TPM" 2>/dev/null || sleep 1
    [ "$(stat -c %G "$TPM")" = tss ] || die "$TPM does not belong to the group tss$(hint), then restart" \
        "$TPM, tss grubuna ait değil$(hint), sonra yeniden başlat"

    [ $PACKAGED = yes ] || copy_daemon $only
    systemctl daemon-reload
    systemctl enable --quiet linux-pin-tpmd
    systemctl --global enable --quiet linux-pin-tpm-watch
    systemctl restart linux-pin-tpmd
    for _ in $(seq 50); do
        [ -S /run/linux-pin-tpm/socket ] && break
        sleep 0.1
    done
    systemctl is-active --quiet linux-pin-tpmd || die "the daemon does not start; see: journalctl -u linux-pin-tpmd" \
        "servis başlamıyor; bak: journalctl -u linux-pin-tpmd"
    say "daemon installed and running" "servis kuruldu ve çalışıyor"
    # Before the PIN is chosen, since it should then be a longer one.
    [ "$(disk_encrypted)" != no ] || warn_about_disk

    # Setting a PIN over an old one makes all passkeys useless, so only where the
    # daemon says that there is none. It also answers 2, while the PIN is blocked.
    [ "$uid" = 0 ] || $BIN/linux-pin-tpm status --uid "$uid" >/dev/null 2>&1 || pin=$?
    if [ "$uid" = 0 ]; then
        say "no PIN set, since root has none; run: sudo linux-pin-tpm set-pin --uid UID" \
        "root için PIN olmaz, bu yüzden belirlenmedi; çalıştır: sudo linux-pin-tpm set-pin --uid UID"
    elif [ $pin = 0 ] || [ $pin = 2 ]; then
        say "your PIN is unchanged" "PIN'in değişmedi"
    elif [ $pin != 4 ]; then
        die "cannot tell whether you have a PIN, so it is unchanged; see: journalctl -u linux-pin-tpmd" \
        "PIN'in olup olmadığı anlaşılamadı, bu yüzden dokunulmadı; bak: journalctl -u linux-pin-tpmd"
    elif [ "${1:-}" = guided ]; then
        say "a window will help you to choose your PIN" \
        "PIN'ini açılacak pencerede belirleyeceksin"
    else
        tell "Choose a PIN of 6 to 12 digits. It works only on this computer." \
            "6-12 rakamlı bir PIN belirle. Yalnızca bu bilgisayarda geçerlidir."
        $BIN/linux-pin-tpm set-pin --uid "$uid" || die "no PIN set; run this again to continue" \
        "PIN belirlenmedi; devam etmek için bunu yeniden çalıştır"
    fi

    if [ -n "$only" ]; then
        enable_passkey
        tell "Done. To update, run this again. To use the PIN for this computer as well: $SELF install" \
            "Tamam. Güncellemek için bunu yeniden çalıştır. PIN'i bu bilgisayarda da kullanmak için: $SELF install"
        return
    fi

    if install_box; then
        enable kde
        say "log out and in again to see the PIN box on the lock screen" \
        "kilit ekranındaki PIN kutusu için oturumu kapatıp yeniden aç"
    else
        say "Plasma's lock screen was not found, so the PIN is not used anywhere yet" \
        "Plasma'nın kilit ekranı bulunamadı, yani PIN henüz hiçbir yerde kullanılmıyor"
        [ ! -x /usr/bin/gnome-shell ] || tell "For GNOME's lock screen (new, try it with care): $SELF enable gnome" \
            "GNOME'un kilit ekranı için (yeni, dikkatli dene): $SELF enable gnome"
    fi
    tell "Done. To use the PIN for sudo as well: $SELF enable sudo" \
        "Tamam. PIN'i sudo için de kullanmak istersen: $SELF enable sudo"
    tell "For the windows that ask for an administrator: $SELF enable admin" \
        "Yönetici izni isteyen pencereler için: $SELF enable admin"
}

do_off() {
    disable_passkey
    disable sudo
    disable sudo-i
    disable admin
    disable kde
    disable gnome
    # A "required" line someone added by hand would lock them out.
    local others
    others=$(grep -ls "^[^#]*$MODULE" /etc/pam.d/* /etc/pam.conf /usr/lib/pam.d/* || true)
    [ -z "$others" ] || die "still used by these files; remove the lines yourself first:"$'\n'"$others" \
        "şu dosyalar hâlâ kullanıyor; önce o satırları kendin sil:"$'\n'"$others"
    rm -f "$KWIN"
    rmdir "$(dirname "$KWIN")" 2>/dev/null || true
    [ ! -e $UNIT ] || systemctl disable --quiet --now linux-pin-tpmd || true
    systemctl --global disable --quiet linux-pin-tpm-watch 2>/dev/null || true
}

do_uninstall() {
    do_off
    local pins="all PINs are deleted, which makes their passkeys and SSH keys useless" \
        pinler="bütün PIN'ler silindi, onlara bağlı passkey'ler ve SSH anahtarları artık çalışmaz"
    if [ -e $UNIT ] && ! systemctl clean --what=state linux-pin-tpmd; then
        pins="but the PINs could NOT be deleted; they are in /var/lib/private/linux-pin-tpm"
        pinler="ama PIN'ler SİLİNEMEDİ; /var/lib/private/linux-pin-tpm içindeler"
    fi
    if [ $PACKAGED = yes ]; then
        say "everything is off; $pins" "her şey kapatıldı; $pinler"
        say "now remove the package" "şimdi paketi kaldır"
        return
    fi
    rm -rf "${SHELLS:?}/$BOX"
    if [ -e $UNIT ]; then
        rm -f $UNIT $WATCH_UNIT $UHID_UNIT $AGENT_UNIT
        systemctl daemon-reload
    fi
    rm -f "$(module_dir)/$MODULE" $BIN/linux-pin-tpm $BIN/linux-pin-tpmd $BIN/linux-pin-tpm-dialog \
        $BIN/linux-pin-tpm-uhid $BIN/linux-pin-tpm-passkey $BIN/linux-pin-tpm-setup $SETTINGS
    # Left over if the power failed while installing.
    rm -rf "$(module_dir)"/.linux-pin-tpm.?????? $BIN/.linux-pin-tpm.?????? \
        /etc/pam.d/.linux-pin-tpm.?????? /etc/systemd/system/.linux-pin-tpm.?????? \
        /etc/systemd/user/.linux-pin-tpm.?????? "$(dirname "$KWIN")"/.linux-pin-tpm.?????? \
        "$(dirname $SETTINGS)"/.linux-pin-tpm.?????? "$SHELLS"/.linux-pin-tpm.??????
    say "removed; $pins" "kaldırıldı; $pinler"
}

do_status() {
    local service
    systemctl is-active --quiet linux-pin-tpmd && say "daemon: running" "servis: çalışıyor" || say "daemon: not running" "servis: çalışmıyor"
    for service in kde gnome sudo admin; do
        enabled $service && say "$service: PIN or password" "$service: PIN veya şifre" || say "$service: password only" "$service: yalnızca şifre"
    done
    systemctl is-active --quiet linux-pin-tpm-uhid && say "passkeys: offered to browsers" "passkey: tarayıcılara açık" || say "passkeys: off" "passkey: kapalı"
    [ ! -x $BIN/linux-pin-tpm ] || $BIN/linux-pin-tpm status --uid "${SUDO_UID:-$(id -u)}" || true
}

# Whether what is on the disk is unreadable without a password: yes, no or unknown.
disk_encrypted() {
    local device layers
    device=$(findmnt -nvo SOURCE / 2>/dev/null | head -n 1) || true
    [[ $device = /dev/* ]] || { echo unknown; return; } # ZFS, a live system, a container
    layers=$(lsblk -snro TYPE,FSTYPE "$device" 2>/dev/null) || true
    [ -n "$layers" ] || { echo unknown; return; }
    grep -qE '^crypt( |$)|crypto_LUKS' <<<"$layers" && echo yes || echo no
}

warn_about_disk() {
    warn "the disk is NOT encrypted: whoever steals this computer can read your files, find out a PIN of 6 digits and use its passkeys; use 12 random digits, and encrypt the disk when you next install the system" \
        "disk ŞİFRELİ DEĞİL: bu bilgisayarı çalan biri dosyalarını okuyabilir, 6 haneli PIN'i bulup ona bağlı passkey'leri kullanabilir; 12 haneli rastgele bir PIN seç, sistemi bir daha kurarken de diski şifrele"
}

others_can_change() {
    local uid gid mode
    read -r uid gid mode < <(stat -Lc '%u %g 0%a' "$1")
    [ "$uid" = 0 ] && (((mode & 02) == 0)) || return 0
    # Debian lets the group staff write to /usr/local, but nobody is in it.
    [ "$gid" != 0 ] && (((mode & 020) != 0)) && [ -n "$(getent group "$gid" | cut -d: -f4)" ]
}

# A second PIN for becoming administrator. 2: it is set, but blocked at the moment.
has_admin_pin() {
    local code=0
    $BIN/linux-pin-tpm status --admin --uid "${SUDO_UID:-$(id -u)}" >/dev/null 2>&1 || code=$?
    [ $code = 0 ] || [ $code = 2 ]
}

# Looks for what makes the PIN weaker than it should be. Changes nothing. The answer
# is 0 if it finds nothing.
do_check() {
    local found=0 file service others loose=
    case $(disk_encrypted) in
        yes) say "the disk is encrypted" "disk şifreli" ;;
        no) warn_about_disk; found=1 ;;
        *) say "cannot tell whether the disk is encrypted" "diskin şifreli olup olmadığı anlaşılamadı" ;;
    esac

    # Whoever can change one of these can become root or read PINs.
    for file in $BIN $BIN/linux-pin-tpm $BIN/linux-pin-tpmd $BIN/linux-pin-tpm-{uhid,passkey,dialog,setup} \
        "$(module_dir)" "$(module_dir)/$MODULE" $UNIT $WATCH_UNIT $UHID_UNIT $AGENT_UNIT \
        /etc/pam.d /etc/pam.d/{sudo,sudo-i,kde,gdm-password,polkit-1}; do
        [ -e "$file" ] || continue
        ! others_can_change "$file" || loose+=" $file"
    done
    if [ -n "$loose" ]; then
        warn "others than root can change:$loose" "root dışında biri şunları değiştirebilir:$loose"
        found=1
    else
        say "only root can change the installed files" "kurulu dosyaları yalnızca root değiştirebilir"
    fi

    if systemctl is-active --quiet linux-pin-tpm-uhid && { enabled sudo || enabled admin; } && ! has_admin_pin; then
        warn "the same PIN signs in to websites and makes someone administrator; malware that sees you type it can do both. Set an administrator PIN to separate them, in the settings of PinGuin" \
        "aynı PIN hem sitelere giriyor hem yönetici izni veriyor; onu yazarken gören kötü bir yazılım ikisini de yapabilir. Ayırmak için PinGuin ayarlarından bir yönetici PIN'i belirle"
        found=1
    fi
    for service in kde gnome sudo admin; do
        enabled $service || continue
        others=$(skipped "$(pam_file $service)")
        [ -z "$others" ] || { found=1; warn "$service: the PIN is enough by itself there; it skips $others" \
        "$service: orada PIN tek başına yeter, şunlar atlanır: $others"; }
    done
    if ! systemctl is-active --quiet linux-pin-tpmd; then
        warn "the daemon is not running, so only the password works" "servis çalışmıyor, yani yalnızca şifre geçerli"
        found=1
    fi
    [ $found = 0 ] && tell "Nothing found. What a PIN cannot protect against is in SECURITY.md." \
        "Bir sorun bulunmadı. PIN'in koruyamadığı şeyler SECURITY.tr.md içinde." ||
        tell "Your password and PIN keep working; the points above are for you to decide." \
        "Şifren ve PIN'in çalışmaya devam ediyor; yukarıdakilere sen karar verirsin."
    return $found
}

do_report() {
    # For whoever reads the bug report.
    turkish=no
    export LC_ALL=C.UTF-8
    local vendor=/sys/class/dmi/id
    echo "linux-pin-tpm: $($BIN/linux-pin-tpm --version 2>/dev/null || echo unknown version)"
    echo "system: $(. /etc/os-release; echo "$PRETTY_NAME"), Linux $(uname -r)"
    echo "computer: $(cat $vendor/sys_vendor $vendor/product_name 2>/dev/null | paste -sd ' ')"
    echo "plasma: $(plasmashell --version 2>/dev/null | cut -d ' ' -f 2 || true)"
    echo "polkit: $(pkexec --version 2>/dev/null || true)"
    echo "tpm: $(TSS2_LOG=all+none $BIN/linux-pin-tpmd --show-tpm 2>&1 | head -n 2 | paste -sd ';' || true)"
    do_status
    echo "log since the last start:"
    journalctl -b -u linux-pin-tpmd -u linux-pin-tpm-uhid -o cat --no-pager 2>/dev/null | tail -n 20 || true
}

[ $PACKAGED != no ] || cd "$(dirname "$(readlink -f "$0")")"
command=${1:-}
[ "$PACKAGED $command" != "local install" ] || die "run ./setup.sh install in the folder with the source" \
        "kaynak klasöründe çalıştır: ./setup.sh install"
case $command in
    # "guided": the window asks for the first PIN, not the terminal.
    install)
        case $* in
            install | "install guided" | "install passkey" | "install passkey guided") ;;
            *) usage ;;
        esac
        ;;
    uninstall | off) [ $# = 1 ] || usage ;;
    enable | disable) [ $# = 2 ] || usage; [ "$2" = passkey ] || pam_file "$2" >/dev/null ;;
    status) [ $# = 1 ] || usage; do_status; exit ;;
    check) [ $# = 1 ] || usage; do_check && exit || exit 1 ;;
    packages)
        [ $# = 1 ] || usage
        packages || die "this distribution is not known here; README.md names what is needed" \
        "bu dağıtım burada tanınmıyor; gerekenler README.tr.md içinde"
        exit
        ;;
    report) [ $# = 1 ] || usage ;;
    *) usage ;;
esac

# As far as the installed program can tell; before 0.8 it answered 3.
no_pin() {
    local answer=0
    $BIN/linux-pin-tpm status >/dev/null 2>&1 || answer=$?
    [ $answer != 0 ] && [ $answer != 2 ]
}

if [ "$(id -u)" != 0 ]; then
    # Not as root: building runs code from all dependencies.
    if [ "$PACKAGED $command" = "no install" ]; then
        command -v cargo >/dev/null || die "Rust is not installed$(hint)" "Rust kurulu değil$(hint)"
        cargo build --release --locked --workspace
        if ! passkey/dialog/build.sh target/release/linux-pin-tpm-dialog 2>/dev/null; then
            rm -f target/release/linux-pin-tpm-dialog
            [ "${2:-}" != passkey ] || die "passkeys need Qt 6, its development files and a C++ compiler" \
        "passkey için Qt 6, geliştirme dosyaları ve bir C++ derleyicisi gerekli"
            say "without the window for PIN settings, which needs Qt 6 and its development files" \
        "PIN ayarları penceresi olmadan kuruluyor; onun için Qt 6 ve geliştirme dosyaları gerekli"
        fi
    fi
    if [ "$PACKAGED $command ${2:-}" = "no enable passkey" ]; then
        cargo build --release --locked --workspace
        passkey/dialog/build.sh target/release/linux-pin-tpm-dialog
    fi
    window=$BIN/linux-pin-tpm-dialog
    [ $PACKAGED != no ] || window=target/release/linux-pin-tpm-dialog
    if [[ "$*" = install || "$*" = "install passkey" ]] && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] && [ -e "$window" ] &&
        ! ldd "$window" | grep -q 'not found' && no_pin; then
        sudo -- "$(readlink -f "$0")" "$@" guided
        $BIN/linux-pin-tpm welcome || true
        $BIN/linux-pin-tpm status >/dev/null 2>&1 ||
            say "no PIN set yet; run linux-pin-tpm welcome, or: sudo linux-pin-tpm set-pin --uid $(id -u)" \
        "henüz PIN yok; çalıştır: linux-pin-tpm welcome veya sudo linux-pin-tpm set-pin --uid $(id -u)"
        exit
    fi
    exec sudo -- "$(readlink -f "$0")" "$@"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022
exec 9>/run/linux-pin-tpm-setup.lock
flock -n 9 || die "setup.sh is already running" "setup.sh zaten çalışıyor"
case $command in
    install) do_install "${@:2}" ;;
    uninstall | off | report) "do_$command" ;;
    *)
        # The PIN box, for those who first installed without the lock screen.
        [ "$command $2" != "enable kde" ] || install_box || true
        if [ "$2" = passkey ]; then "${command}_passkey"; else "$command" "$2"; fi
        [ "$command $2" != "enable sudo" ] || ! own_sudo_i || enable sudo-i
        [ "$command $2" != "disable sudo" ] || disable sudo-i
        ;;
esac
