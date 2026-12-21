FROM debian:trixie-slim AS desktop
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    libatomic1 libcairo2 libvulkan1 mesa-vulkan-drivers libxss1 xvfb xauth xdotool \
    && rm -rf /var/lib/apt/lists/*
RUN ! command -v cc && ! dpkg-query -W -f='${Package}\n' | grep -E -- '-dev$'
WORKDIR /work

FROM desktop AS consumer
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    gcc libc6-dev make && rm -rf /var/lib/apt/lists/*
RUN ! dpkg-query -W -f='${Package}\n' | grep -Ei '^(lib(sdl|cairo|vulkan|x11|wayland|wgpu)|mesa).*dev$'
