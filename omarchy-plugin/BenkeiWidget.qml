import QtQuick
import Quickshell
import Quickshell.Io
import qs.Ui
import qs.Commons as Commons

// Shows Benkei's state and toggles it on click.
// State comes from `benkei watch`, which prints a JSON line on every change:
// {"enabled":true,"ime":"ja",...}. When the daemon is not running the watch
// exits, and the widget retries every few seconds.
BarWidget {
  id: root
  moduleName: "eswai.benkei"

  property bool running: false
  property bool enabled: false
  property string ime: "en"
  property string error: ""

  Commons.Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  function apply(line) {
    var s
    try { s = JSON.parse(line) } catch (e) { return }
    root.running = true
    root.enabled = s.enabled === true
    root.ime = s.ime === "ja" ? "ja" : "en"
    // Shown in the shared tooltip (Text.AutoText): neutralize angle brackets
    // without HTML entities, which would display literally in plain-text mode.
    root.error = typeof s.error === "string"
      ? s.error.slice(0, 200).replace(/</g, "‹").replace(/>/g, "›")
      : ""
  }

  Process {
    id: watcher
    command: ["benkei", "watch"]
    running: true
    stdout: SplitParser { onRead: data => root.apply(data) }
    onExited: {
      root.running = false
      retry.restart()
    }
  }

  Timer {
    id: retry
    interval: 3000
    onTriggered: watcher.running = true
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: "薙"
    active: root.running && root.enabled && root.ime === "ja"
    dimmed: !root.running || !root.enabled
    tooltipText: !root.running ? strings.t("tooltip.stopped")
      : root.error !== "" ? strings.t("tooltip.error").arg(root.error)
      : !root.enabled ? strings.t("tooltip.suspended")
      : root.ime === "ja" ? strings.t("tooltip.kana")
      : strings.t("tooltip.direct")
    onPressed: function(b) {
      if (!root.running) root.bar.run("systemctl --user start benkei.service")
      else if (b === Qt.RightButton) root.bar.run("benkei reload")
      else root.bar.run("benkei toggle")
    }
  }
}
