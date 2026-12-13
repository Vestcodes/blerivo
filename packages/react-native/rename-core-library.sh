#!/bin/sh
set -eu

framework=${1:-BlerivoFramework.xcframework}
core_library=libblerivo_core.a

# macOS disks are case-insensitive: libblerivo.a would shadow the pod's libBlerivo.a.
for slice in "$framework"/*/; do
  [ -f "${slice}libblerivo.a" ] && mv "${slice}libblerivo.a" "${slice}$core_library"
done
sed -i.bak "s#<string>libblerivo.a</string>#<string>$core_library</string>#" "$framework/Info.plist"
rm "$framework/Info.plist.bak"
