#!/usr/bin/env bash
# Shared helpers for Polvo login/autostart services.

POLVO_SERVICE_LABEL="org.polvera.Polvo"
POLVO_SYSTEMD_UNIT="polvo.service"

polvo_macos_plist_path() {
  echo "$HOME/Library/LaunchAgents/${POLVO_SERVICE_LABEL}.plist"
}

polvo_linux_unit_path() {
  echo "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/${POLVO_SYSTEMD_UNIT}"
}

polvo_xml_escape() {
  printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g'
}

install_macos_launch_agent() {
  local bin="$1"
  local plist log_dir log_file
  plist="$(polvo_macos_plist_path)"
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

  local uid
  uid="$(id -u)"
  launchctl bootout "gui/${uid}/${POLVO_SERVICE_LABEL}" >/dev/null 2>&1 || true
  if launchctl bootstrap "gui/${uid}" "$plist"; then
    launchctl enable "gui/${uid}/${POLVO_SERVICE_LABEL}" >/dev/null 2>&1 || true
    launchctl kickstart -k "gui/${uid}/${POLVO_SERVICE_LABEL}" >/dev/null 2>&1 || true
    echo "Installed macOS LaunchAgent at $plist"
    echo "Polvo will start at login. Logs: $log_file"
  else
    echo "Wrote $plist, but launchctl could not start it in this session."
    echo "Load it later with: launchctl bootstrap gui/${uid} \"$plist\""
  fi
}

install_linux_systemd_user_service() {
  local bin="$1"
  local unit_path unit_dir
  unit_path="$(polvo_linux_unit_path)"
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

[Install]
WantedBy=default.target
EOF

  if command -v systemctl >/dev/null 2>&1 && systemctl --user daemon-reload >/dev/null 2>&1; then
    systemctl --user enable --now "$POLVO_SYSTEMD_UNIT"
    echo "Installed systemd user service at $unit_path"
    echo "Polvo will start at login. Status: systemctl --user status polvo"
  else
    echo "Wrote $unit_path, but systemd --user is not available in this session."
    echo "Enable it later with: systemctl --user enable --now polvo"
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

uninstall_autostart_service() {
  local os uid plist unit_path
  os="$(uname -s)"
  case "$os" in
    Darwin)
      plist="$(polvo_macos_plist_path)"
      uid="$(id -u)"
      launchctl bootout "gui/${uid}/${POLVO_SERVICE_LABEL}" >/dev/null 2>&1 || true
      if [[ -f "$plist" ]]; then
        rm -f "$plist"
        echo "Removed $plist"
      fi
      ;;
    Linux)
      unit_path="$(polvo_linux_unit_path)"
      if command -v systemctl >/dev/null 2>&1; then
        systemctl --user disable --now "$POLVO_SYSTEMD_UNIT" >/dev/null 2>&1 || true
        systemctl --user daemon-reload >/dev/null 2>&1 || true
      fi
      if [[ -f "$unit_path" ]]; then
        rm -f "$unit_path"
        echo "Removed $unit_path"
      fi
      ;;
  esac
}
