set shell := ["bash", "-euo", "pipefail", "-c"]

run:
    #!/usr/bin/env bash
    set -euo pipefail
    SPAWN_TTY="$(tty)"
    exec kitten panel \
      --edge=none \
      --layer=bottom \
      --margin-top=100 \
      --margin-left=100 \
      --lines=30 \
      --columns=60 \
      -o background_opacity=0.0 \
      sh -c "exec ./target/debug/space-term 2> '$SPAWN_TTY'"