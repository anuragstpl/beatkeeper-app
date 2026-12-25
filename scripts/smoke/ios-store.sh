#!/usr/bin/env bash
# App Store screenshots on the iPhone simulator (6.9-inch, no banner), made from ios-smoke.sh.
# settings, then reopen. Run by .github/workflows/ios-sim.yml with SMOKE_HEAD=ios-head.sh.
PKG=com.anuragstpl.beatkeeper
source "$(dirname "$0")/ios-head.sh"
source "$(dirname "$0")/ios-store-head.sh"
W='const w=ms=>new Promise(r=>setTimeout(r,ms));'
store_setup
sshot 01-metronome 1
js "(async()=>{$W const f=document.getElementById('faster'); f.click(); f.click(); f.click(); document.getElementById('start').click(); await w(3000); return JSON.stringify({bpm: document.getElementById('bpm').innerText, label: document.getElementById('start-label').innerText})})()"
sshot 02-playing 1
js "(async()=>{$W const t=document.getElementById('tap'); for (let i=0;i<5;i++){ t.click(); await w(500); } await w(400); return document.getElementById('bpm').innerText})()"
sshot 03-tap-tempo 1
js "(async()=>{$W document.getElementById('start').click(); await w(300); document.getElementById('chip-meter').click(); await w(900); return document.getElementById('sheet-title').innerText})()"
sshot 04-meter-sheet 1
js "(async()=>{$W document.getElementById('scrim').click(); await w(600); document.getElementById('tab-tuner').click(); await w(3500); return JSON.stringify({status: document.getElementById('tune-status-text').innerText, mic: document.getElementById('mic-text').innerText, note: document.getElementById('note-name').innerText})})()"
sshot 05-tuner 1
js "(async()=>{$W document.getElementById('open-settings').click(); await w(900); return document.getElementById('sheet-title').innerText})()"
sshot 06-settings 1
js "(async()=>{$W document.getElementById('scrim').click(); await w(500); document.getElementById('tab-metronome').click(); await w(800); return document.getElementById('bpm').innerText})()"
adb shell am force-stop "$PKG"; sleep 2
adb shell am start -W -n "$PKG/.MainActivity"; sleep 12
connect
nobanner
js "document.getElementById('bpm').innerText"
sshot 07-reopened 1
finish
