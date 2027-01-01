set -x
O=/tmp/out; mkdir -p $O; L=$O/app.log
swiftc uitest/ev.swift -o /tmp/ev
APP=$(ls -d src-tauri/target/release/bundle/macos/*.app); BIN=$(ls -d "$APP"/Contents/MacOS/* | head -1)
KEYVIZ_TEST=1 "$BIN" >> $L 2>&1 &
sleep 20; screencapture -x $O/0-open.png
mark(){ echo "=== $1" >> $L; }
mark "key 2 (arrow)"; /tmp/ev key 19; sleep 1
mark "key = (snip), hint still up"; /tmp/ev key 24; sleep 3; screencapture -x $O/1-snip.png
mark "key 3 during selection"; /tmp/ev key 20; sleep 1.5
mark "drag selection"; /tmp/ev drag 300 300; sleep 1; screencapture -x $O/2-selected.png
mark "Esc"; /tmp/ev key 53; sleep 2; screencapture -x $O/3-after-esc.png
mark "draw, then key ="; /tmp/ev drag 300 300; sleep 1; /tmp/ev key 24; sleep 3; screencapture -x $O/4-snip-again.png
mark "Esc"; /tmp/ev key 53; sleep 1.5
mark "key 3"; /tmp/ev key 20; sleep 1.5; screencapture -x $O/5-number.png
mark "T, click, type 12"; /tmp/ev key 17; sleep 1; /tmp/ev click 300 500; sleep 1; /tmp/ev key 18; /tmp/ev key 19; sleep 1; screencapture -x $O/6-typing.png
mark "Esc in text"; /tmp/ev key 53; sleep 1.5; screencapture -x $O/7-after-text-esc.png
mark "Esc on drawing"; /tmp/ev key 53; sleep 1.5; screencapture -x $O/8-closed.png
mark end; kill %1; cat $L; sips -Z 1200 $O/*.png >/dev/null; true
