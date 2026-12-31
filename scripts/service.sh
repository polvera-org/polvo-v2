#!/usr/bin/env bash
# Shared helpers for the login services of Polvo and of an arm (`polvo arm`).

POLVO_SERVICE_LABEL="org.polvera.Polvo"
POLVO_SYSTEMD_UNIT="polvo.service"
# Names of their own: one computer can run a Polvo that serves and an arm of another hub.
POLVO_ARM_SERVICE_LABEL="org.polvera.Polvo.Arm"
POLVO_ARM_SYSTEMD_UNIT="polvo-arm.service"

polvo_macos_plist_path() {
  echo "$HOME/Library/LaunchAgents/$1.plist"
}

polvo_linux_unit_path() {
  echo "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/$1"
}

# Where `polvo arm` keeps what a join gave it.
polvo_arm_hub_file() {
  if [[ "$(uname -s)" == "Darwin" ]]; then
    echo "$HOME/Library/Application Support/org.polvera.Polvo-Arm/hub.json"
  else
    echo "${XDG_DATA_HOME:-$HOME/.local/share}/polvo-arm/hub.json"
  fi
}

polvo_xml_escape() {
  printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g'
}

install_macos_launch_agent() {
  local bin="$1"
  local plist log_dir log_file
  plist="$(polvo_macos_plist_path "$POLVO_SERVICE_LABEL")"
  log_dir="$HOME/Library/Logs/Polvo"
  log_file="$log_dir/polvo.log"
  mkdir -p "$(dirname "$plist")" "$log_dir"

  cat >"$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>${POLVO_SERVICE_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>$(polvo_xml_escape "$bin")</string>
    <string>--no-open</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>StandardOutPath</key>
  <string>$(polvo_xml_escape "$log_file")</string>
  <key>StandardErrorPath</key>
  <string>$(polvo_xml_escape "$log_file")</string>
</dict>
</plist>
EOF

  load_macos_launch_agent "$POLVO_SERVICE_LABEL" "Polvo" "$log_file"
}

load_macos_launch_agent() {
  local label="$1" name="$2" log_file="$3"
  local plist uid
  plist="$(polvo_macos_plist_path "$label")"
  uid="$(id -u)"
  launchctl bootout "gui/${uid}/${label}" >/dev/null 2>&1 || true
  if launchctl bootstrap "gui/${uid}" "$plist"; then
    launchctl enable "gui/${uid}/${label}" >/dev/null 2>&1 || true
    launchctl kickstart -k "gui/${uid}/${label}" >/dev/null 2>&1 || true
    echo "Installed macOS LaunchAgent at $plist"
    echo "$name will start at login. Logs: $log_file"
  else
    echo "Wrote $plist, but launchctl could not start it in this session."
    echo "Load it later with: launchctl bootstrap gui/${uid} \"$plist\""
  fi
}

install_linux_systemd_user_service() {
  local bin="$1"
  local unit_path unit_dir
  unit_path="$(polvo_linux_unit_path "$POLVO_SYSTEMD_UNIT")"
  unit_dir="$(dirname "$unit_path")"
  mkdir -p "$unit_dir"
  # Behind a reverse proxy, Polvo must know the address people open it at.
  local public_url_line=""
  if [[ -n "${POLVO_PUBLIC_URL:-}" ]]; then
    public_url_line="Environment=\"POLVO_PUBLIC_URL=${POLVO_PUBLIC_URL}\""
  fi

  cat >"$unit_path" <<EOF
[Unit]
Description=Polvo local agent workspace
After=network.target

[Service]
ExecStart=${bin} --no-open
${public_url_line}
Restart=on-failure
RestartSec=2
OOMPolicy=continue

[Install]
WantedBy=default.target
EOF

  enable_linux_user_service "$POLVO_SYSTEMD_UNIT" "Polvo"
}

enable_linux_user_service() {
  local unit="$1" name="$2"
  local unit_path
  unit_path="$(polvo_linux_unit_path "$unit")"
  if command -v systemctl >/dev/null 2>&1 && systemctl --user daemon-reload >/dev/null 2>&1; then
    systemctl --user enable --now "$unit"
    echo "Installed systemd user service at $unit_path"
    echo "$name will start at login. Status: systemctl --user status ${unit%.service}"
  else
    echo "Wrote $unit_path, but systemd --user is not available in this session."
    echo "Enable it later with: systemctl --user enable --now ${unit%.service}"
  fi
}

install_autostart_service() {
  local bin="$1"
  local os
  os="$(uname -s)"
  case "$os" in
    Darwin) install_macos_launch_agent "$bin" ;;
    Linux) install_linux_systemd_user_service "$bin" ;;
    *)
      echo "Autostart is supported on macOS and Linux only." >&2
      return 1
      ;;
  esac
}

# Both files set POLVO_ARM_SERVICE: with it `polvo arm` knows that it is started again after a failure,
# which it needs to update itself.
#
# `polvo arm` exits with 78 when another start cannot help: not joined, or removed on the hub.
# launchd cannot leave out one exit code, it can only restart after a failure and not after a
# success. So this line turns 78 into a success and passes every other exit on.
POLVO_ARM_LAUNCH_SCRIPT='"$1" arm; status=$?; [ "$status" -eq 78 ] && exit 0; exit "$status"'

# Sandcrab, inside the arm, runs `mke2fs` and `docker` by name, and launchd's own PATH has neither.
# The system's folders come first: macOS has neither program, so both are still found. The first is
# expected from Homebrew on Apple Silicon, which keeps it out of its `bin`. Docker Desktop and OrbStack
# may put the second only in a folder of the user.
POLVO_ARM_MACOS_PATH="/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/opt/e2fsprogs/sbin:/opt/homebrew/bin:/usr/local/bin:$HOME/.docker/bin:$HOME/.orbstack/bin"

install_macos_arm_agent() {
  local bin="$1"
  local plist log_dir log_file
  plist="$(polvo_macos_plist_path "$POLVO_ARM_SERVICE_LABEL")"
  log_dir="$HOME/Library/Logs/Polvo"
  log_file="$log_dir/polvo-arm.log"
  mkdir -p "$(dirname "$plist")" "$log_dir"

  cat >"$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>${POLVO_ARM_SERVICE_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/bin/sh</string>
    <string>-c</string>
    <string>$(polvo_xml_escape "$POLVO_ARM_LAUNCH_SCRIPT")</string>
    <string>polvo-arm</string>
    <string>$(polvo_xml_escape "$bin")</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>$(polvo_xml_escape "$POLVO_ARM_MACOS_PATH")</string>
    <key>POLVO_ARM_SERVICE</key>
    <string>1</string>
  </dict>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>StandardOutPath</key>
  <string>$(polvo_xml_escape "$log_file")</string>
  <key>StandardErrorPath</key>
  <string>$(polvo_xml_escape "$log_file")</string>
</dict>
</plist>
EOF

  load_macos_launch_agent "$POLVO_ARM_SERVICE_LABEL" "The arm" "$log_file"
}

# Inside quotes in a unit, `\` and `"` need a `\` before them, and `%` starts a specifier.
polvo_unit_escape() {
  printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/%/%%/g'
}

install_linux_arm_service() {
  local bin="$1"
  local unit_path
  unit_path="$(polvo_linux_unit_path "$POLVO_ARM_SYSTEMD_UNIT")"
  mkdir -p "$(dirname "$unit_path")"
  # The service must read the folder that the join by hand wrote, and systemd does not pass on the
  # variables of a shell.
  local data_home_line=""
  if [[ -n "${XDG_DATA_HOME:-}" ]]; then
    data_home_line="Environment=\"XDG_DATA_HOME=$(polvo_unit_escape "$XDG_DATA_HOME")\""
  fi

  cat >"$unit_path" <<EOF
[Unit]
Description=Polvo arm

[Service]
ExecStart="$(polvo_unit_escape "$bin")" arm
Environment="POLVO_ARM_SERVICE=1"
${data_home_line}
Restart=on-failure
RestartSec=2
OOMPolicy=continue
RestartPreventExitStatus=78

[Install]
WantedBy=default.target
EOF

  # `enable --now` leaves an arm that runs already on its old program. A restart is one job of
  # systemd, so the arm comes back also when this script ends in the middle of it. Without the reload
  # it would come back with its old unit.
  { systemctl --user daemon-reload && systemctl --user try-restart "$POLVO_ARM_SYSTEMD_UNIT"; } \
    >/dev/null 2>&1 ||
    echo "If the arm was running, it may still be the old version. Restart it with: systemctl --user daemon-reload && systemctl --user restart ${POLVO_ARM_SYSTEMD_UNIT%.service}"
  enable_linux_user_service "$POLVO_ARM_SYSTEMD_UNIT" "The arm"
}

install_arm_service() {
  local bin="$1"
  case "$(uname -s)" in
    Darwin) install_macos_arm_agent "$bin" ;;
    Linux) install_linux_arm_service "$bin" ;;
    *)
      echo "Autostart is supported on macOS and Linux only." >&2
      return 1
      ;;
  esac
}

# Removes the service of Polvo and the one of an arm.
uninstall_autostart_service() {
  local os uid label unit path
  os="$(uname -s)"
  case "$os" in
    Darwin)
      uid="$(id -u)"
      for label in "$POLVO_SERVICE_LABEL" "$POLVO_ARM_SERVICE_LABEL"; do
        path="$(polvo_macos_plist_path "$label")"
        launchctl bootout "gui/${uid}/${label}" >/dev/null 2>&1 || true
        if [[ -f "$path" ]]; then
          rm -f "$path"
          echo "Removed $path"
        fi
      done
      ;;
    Linux)
      for unit in "$POLVO_SYSTEMD_UNIT" "$POLVO_ARM_SYSTEMD_UNIT"; do
        path="$(polvo_linux_unit_path "$unit")"
        if command -v systemctl >/dev/null 2>&1; then
          systemctl --user disable --now "$unit" >/dev/null 2>&1 || true
        fi
        if [[ -f "$path" ]]; then
          rm -f "$path"
          echo "Removed $path"
        fi
      done
      if command -v systemctl >/dev/null 2>&1; then
        systemctl --user daemon-reload >/dev/null 2>&1 || true
      fi
      ;;
  esac
}
