#!/bin/sh
# Normal package-manager hook: rebuild caches, without choosing a user's defaults.
for cmd in update-mime-database update-desktop-database gtk-update-icon-cache; do
    command -v "$cmd" >/dev/null 2>&1 || continue
    case "$cmd" in
        update-mime-database) "$cmd" /usr/share/mime || : ;;
        update-desktop-database) "$cmd" /usr/share/applications || : ;;
        gtk-update-icon-cache) "$cmd" -f -t /usr/share/icons/hicolor || : ;;
    esac
done
exit 0
