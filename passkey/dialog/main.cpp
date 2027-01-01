// SPDX-License-Identifier: MIT OR Apache-2.0
// Shows Passkey.qml, or Settings.qml with --settings. Lines from standard input
// become `bridge.message`, and `bridge.answer` goes to standard output. Knows
// nothing about their meaning.
#include <QFile>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQmlPropertyMap>
#include <QSettings>
#include <QSocketNotifier>
#include <QStandardPaths>
#include <QWindow>
#include <sys/prctl.h>
#include <unistd.h>

// What the user chose about how the windows look and behave, with what counts until
// then. linux-pin-tpm reads the file too.
static const char *const CHOICES[][2] = {
    {"theme", "system"}, // light, dark
    {"language", "system"}, // en, tr
    {"size", "normal"}, // large
    {"messages", "on"}, // off: none about wrong PINs
    {"updates", "on"}, // off: never asks GitHub for a new version by itself
    {"leave", "slow"}, // fast: the PIN window goes at once after the right PIN
};

// The plain constructor is deprecated, and its successor is too new for most.
struct Bridge : QQmlPropertyMap {
    Bridge() : QQmlPropertyMap(this, nullptr) {}
};

int main(int argc, char **argv)
{
    // No core file, and no other program of the user looking into our memory. That
    // does not stop one that changed how we are started; see SECURITY.md.
    if (prctl(PR_SET_DUMPABLE, 0) != 0)
        return 1;
    QSettings saved(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/linux-pin-tpm.ini"), QSettings::IniFormat);
    // Only possible before the first window.
    if (saved.value(QStringLiteral("size")) == QStringLiteral("large") && !qEnvironmentVariableIsSet("QT_SCALE_FACTOR"))
        qputenv("QT_SCALE_FACTOR", "1.25");
    QGuiApplication app(argc, argv);
    const bool settings = argc == 2 && qstrcmp(argv[1], "--settings") == 0;
    app.setDesktopFileName(settings ? QStringLiteral("linux-pin-tpm-settings") : QStringLiteral("linux-pin-tpm-passkey"));

    Bridge bridge;
    bridge.insert(QStringLiteral("message"), QString());
    bridge.insert(QStringLiteral("answer"), QString());
    QObject::connect(&bridge, &QQmlPropertyMap::valueChanged, &app, [&](const QString &key, const QVariant &value) {
        const QByteArray line = value.toString().toUtf8() + '\n';
        if (key != QLatin1String("answer") || line.size() == 1)
            return;
        if (write(STDOUT_FILENO, line.constData(), line.size()) != line.size())
            app.quit();
        // So that the same answer counts as a change the next time.
        bridge.insert(QStringLiteral("answer"), QString());
    });

    Bridge choices;
    for (const auto &[name, otherwise] : CHOICES)
        choices.insert(QLatin1String(name), saved.value(QLatin1String(name), QLatin1String(otherwise)).toString());
    QObject::connect(&choices, &QQmlPropertyMap::valueChanged, &app, [&](const QString &key, const QVariant &value) {
        saved.setValue(key, value.toString());
        saved.sync();
    });

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("choices"), &choices);
    engine.rootContext()->setContextProperty(QStringLiteral("bridge"), &bridge);
    engine.load(QUrl(settings ? QStringLiteral("qrc:/Settings.qml") : QStringLiteral("qrc:/Passkey.qml")));
    if (engine.rootObjects().isEmpty())
        return 1;

    QByteArray pending;
    QSocketNotifier input(STDIN_FILENO, QSocketNotifier::Read);
    QObject::connect(&input, &QSocketNotifier::activated, &app, [&] {
        char buffer[4096];
        const ssize_t got = read(STDIN_FILENO, buffer, sizeof buffer);
        if (got <= 0) {
            // The agent left. What is on the screen may stay until it is read.
            input.setEnabled(false);
            return;
        }
        pending.append(buffer, got);
        for (qsizetype end; (end = pending.indexOf('\n')) >= 0; pending.remove(0, end + 1)) {
            // `insert` would not tell QML; assigning through the map does not either.
            const QString message = QString::fromUtf8(pending.first(end));
            bridge.insert(QStringLiteral("message"), message);
            Q_EMIT bridge.valueChanged(QStringLiteral("message"), message);
        }
        if (auto *window = qobject_cast<QWindow *>(engine.rootObjects().constFirst()); !window->isVisible()) {
            window->show();
            window->requestActivate();
        }
    });
    return app.exec();
}
