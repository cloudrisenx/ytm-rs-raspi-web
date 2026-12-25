# Builds the kiosk for a 32-bit Raspberry Pi OS (Debian trixie). From the repository's root:
#   docker build -t aeri-kiosk-armhf raspi/kiosk
#   docker run --rm -v "$PWD:/src" -w /src/raspi/kiosk aeri-kiosk-armhf
FROM rust:1-trixie
RUN dpkg --add-architecture armhf && apt-get update && apt-get install -y --no-install-recommends \
  crossbuild-essential-armhf pkg-config \
  libinput-dev:armhf libudev-dev:armhf libxkbcommon-dev:armhf libfontconfig-dev:armhf libgbm-dev:armhf \
  && rm -rf /var/lib/apt/lists/*
RUN rustup target add armv7-unknown-linux-gnueabihf
ENV CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS="-C target-cpu=cortex-a7" \
    CC_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-gcc \
    PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR=/usr/lib/arm-linux-gnueabihf/pkgconfig:/usr/share/pkgconfig
CMD ["cargo", "build", "--release", "--locked", "--target", "armv7-unknown-linux-gnueabihf"]
