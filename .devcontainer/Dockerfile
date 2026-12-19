# The base Debian release must ship an FFmpeg inside the range hindsight-io supports (ADR 0003).
FROM mcr.microsoft.com/devcontainers/rust:2-trixie

# GTK 4.18 and libadwaita 1.7 (trixie) satisfy the app's minimums, GTK 4.16 and libadwaita 1.6.
# PipeWire: development files for the capture backend, and the daemon with its session manager for its tests.
# Keep the native libraries in sync with .github/actions/setup.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        pkg-config clang libclang-dev \
        libavcodec-dev libavformat-dev libavutil-dev libswresample-dev \
        libgtk-4-dev libadwaita-1-dev gettext mutter \
        libpipewire-0.3-dev pipewire pipewire-bin wireplumber \
        python3 python3-venv python3-pip \
    && rm -rf /var/lib/apt/lists/*

# Debian marks the system Python as externally managed (PEP 668), which refuses a bare `pip install`.
# A venv on PATH avoids that.
ENV VIRTUAL_ENV=/opt/venv
ENV PATH=$VIRTUAL_ENV/bin:$PATH
RUN python3 -m venv $VIRTUAL_ENV && chown -R vscode:vscode $VIRTUAL_ENV
