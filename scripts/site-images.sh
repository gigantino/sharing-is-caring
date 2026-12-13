#!/bin/sh
# Regenerate the site artwork with librsvg, ImageMagick and Adwaita Sans.
set -eu
cd "$(dirname "$0")/../assets"

rsvg-convert --width 512 --page-width 512 --page-height 512 --top 81 icon.svg -o icon.png
rsvg-convert -o social.png <<SVG
<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630" viewBox="0 0 1200 630">
  <pattern id="dots" width="28" height="28" patternUnits="userSpaceOnUse">
    <circle cx="14" cy="14" r="1.7" fill="#dce0f4"/>
  </pattern>
  <rect width="1200" height="630" fill="#f4f5ff"/>
  <rect width="1200" height="630" fill="url(#dots)"/>
  <svg x="449" y="74" width="302" height="206">$(cat icon.svg)</svg>
  <g font-family="Adwaita Sans, sans-serif" text-anchor="middle">
    <text x="600" y="385" font-size="106" font-weight="900" letter-spacing="-3.5" fill="#222248">Sharing is Caring</text>
    <text x="600" y="464" font-size="40" font-weight="500" fill="#56577b">Link previews for Discord, Slack and Telegram</text>
    <text x="600" y="551" font-size="32" font-weight="700" fill="#5146de">sharing.sh</text>
  </g>
</svg>
SVG

# Pack the Discord footer artwork into a single-channel mask for Rust and WebAssembly.
rsvg-convert ../scripts/footer.svg | magick png:- -alpha extract -depth 8 gray:../src/render/footer.alpha
