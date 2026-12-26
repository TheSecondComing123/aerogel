#!/usr/bin/env bash
# Makes what every app gets to send, without a sound: clips.sh <a photo> <folder>
# It is a room that stands still with someone in front of it who sways, as most cameras see it. It ends as it starts.
# clip.mp4 has the number of each picture in ten blocks along its top, and turned around along its bottom.
# Each side talks with another voice: with the same one, echo cancelling takes them for each other.
set -euo pipefail
from=$1 to=$2; mkdir -p "$to"
bit='mod(floor(mod(N,500)/pow(2,floor(X/128))),2)'
ffmpeg -v error -y -loop 1 -r 25 -i "$from" -frames:v 500 -filter_complex "[0]scale=1280:720:force_original_aspect_ratio=increase,crop=1280:720,split[room][b];
[b]crop=420:560,hflip,format=yuva444p,geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='255*lt(pow((X-210)/210,2)+pow((Y-280)/280,2),1)'[who];
[room][who]overlay=x='430+70*sin(2*PI*n/125)+25*sin(2*PI*n/50)':y='120+20*sin(2*PI*n/100)',format=yuv420p,geq=lum='if(lt(Y,56),16+219*$bit,if(gte(Y,664),235-219*$bit,lum(X,Y)))':cb='if(lt(Y,28)+gte(Y,332),128,cb(X,Y))':cr='if(lt(Y,28)+gte(Y,332),128,cr(X,Y))'" -c:v libx264 -crf 12 -g 25 "$to/clip.mp4"
ffmpeg -v error -y -i "$to/clip.mp4" -vf scale=640:360,format=gray -f rawvideo "$to/clip.gray"
words='Let us start with the plan for the weekend. The bus leaves at seven, so everyone should be at the corner by a quarter to. Maria brings the maps, and I have the big blue tent. If it rains we go to the museum first, and walk along the river later. Did anybody ask how long the bridge is closed? I think they said until Thursday, but the sign was hard to read. We should also bring some extra water, a warm jacket, and good shoes for the hill.'
say -v Samantha -o "$to/a.aiff" "$words"
say -v Daniel -o "$to/b.aiff" "$words"
for side in a b; do ffmpeg -v error -y -i "$to/$side.aiff" -ar 48000 -ac 1 "$to/$side.wav"; done
