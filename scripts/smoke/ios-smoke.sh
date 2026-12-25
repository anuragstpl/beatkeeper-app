#!/usr/bin/env bash
# iOS walkthrough on the iPhone simulator: metronome (play, tap tempo, meter sheet), tuner,
# settings, then reopen. Run by .github/workflows/ios-sim.yml with SMOKE_HEAD=ios-head.sh.
PKG=com.anuragstpl.beatkeeper
source "$(dirname "$0")/ios-head.sh"
W='const w=ms=>new Promise(r=>setTimeout(r,ms));'
shot 01-metronome
connect
js "JSON.stringify({banner: getComputedStyle(document.documentElement).getPropertyValue('--banner'), top: getComputedStyle(document.documentElement).getPropertyValue('--top'), w: innerWidth, h: innerHeight})"
js "(async()=>{$W const f=document.getElementById('faster'); f.click(); f.click(); f.click(); document.getElementById('start').click(); await w(3000); return JSON.stringify({bpm: document.getElementById('bpm').innerText, label: document.getElementById('start-label').innerText})})()"
shot 02-playing
js "(async()=>{$W const t=document.getElementById('tap'); for (let i=0;i<5;i++){ t.click(); await w(500); } await w(400); return document.getElementById('bpm').innerText})()"
shot 03-tap-tempo
js "(async()=>{$W document.getElementById('start').click(); await w(300); document.getElementById('chip-meter').click(); await w(900); return document.getElementById('sheet-title').innerText})()"
shot 04-meter-sheet
js "(async()=>{$W document.getElementById('scrim').click(); await w(600); document.getElementById('tab-tuner').click(); await w(3500); return JSON.stringify({status: document.getElementById('tune-status-text').innerText, mic: document.getElementById('mic-text').innerText, note: document.getElementById('note-name').innerText})})()"
shot 05-tuner
js "(async()=>{$W document.getElementById('open-settings').click(); await w(900); return document.getElementById('sheet-title').innerText})()"
shot 06-settings
js "(async()=>{$W document.getElementById('scrim').click(); await w(500); document.getElementById('tab-metronome').click(); await w(800); return document.getElementById('bpm').innerText})()"
adb shell am force-stop "$PKG"; sleep 2
adb shell am start -W -n "$PKG/.MainActivity"; sleep 12
connect
js "document.getElementById('bpm').innerText"
shot 07-reopened
finish
