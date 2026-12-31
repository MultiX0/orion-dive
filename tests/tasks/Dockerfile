# A small Linux desktop on a virtual screen, for building and for the task set.
FROM debian:trixie-slim
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends ca-certificates curl build-essential pkg-config nasm cmake git \
 libx11-dev libxtst-dev libxrandr-dev libasound2-dev libdbus-1-dev libxkbcommon-dev \
 xvfb x11-xserver-utils libglib2.0-bin openbox xterm mousepad thunar epiphany-browser python3-gi gir1.2-gtk-3.0 at-spi2-core dbus-x11 xdotool wmctrl x11-utils xdg-utils procps fonts-dejavu-core fonts-noto-core imagemagick openssh-client >/dev/null
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal -c clippy -c rustfmt
ENV PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/build CARGO_INCREMENTAL=0
