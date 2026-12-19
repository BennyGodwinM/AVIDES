#!/bin/bash
# finish.sh <outdir> <name>: mix narration, encode 4K mp4 plus a 1080p copy for the docs
d=$1; n=$2
python3 "$(dirname "$0")/mix.py" $d $n
ffmpeg -y -loglevel error -i $d/$n.raw.mkv -i $d/$n.vo.wav -c:v libx264 -preset medium -crf 20 -r 30 -pix_fmt yuv420p -c:a aac -b:a 160k -shortest -movflags +faststart $d/$n.mp4
ffmpeg -y -loglevel error -i $d/$n.mp4 -vf scale=1920:1080 -c:v libx264 -preset medium -crf 23 -c:a copy -movflags +faststart $d/$n.1080p.mp4
