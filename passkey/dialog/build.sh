#!/bin/sh
# Builds the PIN window. Needs a C++ compiler and Qt 6 (Declarative).
# usage: build.sh OUTPUT
set -eu
# Where some distributions keep qmake6.
PATH=$PATH:/usr/lib/qt6/bin:/usr/lib64/qt6/bin
out=$(realpath "$1")
cd "$(dirname "$0")"
libexec=$(qmake6 -query QT_HOST_LIBEXECS)
headers=$(qmake6 -query QT_INSTALL_HEADERS)
libs=$(qmake6 -query QT_INSTALL_LIBS)
"$libexec/rcc" passkey.qrc | c++ -std=c++17 -O2 -fPIC -Wall -Wextra -fstack-protector-strong \
  -I"$headers" -I"$headers/QtCore" -I"$headers/QtGui" -I"$headers/QtQml" -I"$headers/QtNetwork" \
  main.cpp -x c++ - -o "$out" -L"$libs" -Wl,-z,relro,-z,now -lQt6Qml -lQt6Gui -lQt6Core
