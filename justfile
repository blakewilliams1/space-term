set shell := ["bash", "-euo", "pipefail", "-c"]

run:
    #!/usr/bin/env bash
    set -euo pipefail
    SPAWN_TTY="$(tty)"
    exec kitten panel \
      --edge=none \
      --layer=bottom \
      --margin-top=50 \
      --margin-left=50 \
      --lines=25 \
      --columns=60 \
      -o font_size=8.5 \
      -o background_opacity=0.0 \
      sh -c "exec ./target/debug/space-term 2> '$SPAWN_TTY'"