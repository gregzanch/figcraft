#!/bin/sh
# deb/rpm post-install and post-remove: refresh the desktop, MIME and icon caches.
#
# It adds no package repository and changes nothing else on the system. A repository that a
# package of another FigCraft build or Craft app set up is left as it is: other apps may use it,
# and the package manager may be reading it during this transaction (docs/offline.md says how to
# turn it off).

# A chrootless dpkg transaction must never update caches on the host.
[ -z "${DPKG_ROOT:-}" ] || [ "$DPKG_ROOT" = / ] || exit 0

# Every cache tool is optional; missing ones are skipped.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
elif command -v gtk4-update-icon-cache >/dev/null 2>&1; then
  gtk4-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
