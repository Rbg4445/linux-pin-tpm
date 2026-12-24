#!/bin/sh
# Draws into memory only: no window, no session bus of yours, no real PAM.
cd "$(dirname "$0")" && mkdir -p out || exit 1
exec env QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software LANG="${LANG:-C.UTF-8}" \
    dbus-run-session --config-file=bus.conf -- "${QMLTESTRUNNER:-/usr/lib/qt6/bin/qmltestrunner}" \
    -import stub -input tst_pinmode.qml "$@"
