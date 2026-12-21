FROM debian:trixie-slim AS builder
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    gcc g++ clang make libc6-dev libcairo2 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Makefile ./
COPY bootstrap/ bootstrap/
COPY compiler/ compiler/
COPY driver/ driver/
COPY std/ std/
COPY libraries/ libraries/
COPY tests/sources/ tests/sources/
RUN make driver
COPY target/graphics-linux-x86_64/ target/graphics-linux-x86_64/
RUN sh bootstrap/install.sh install target/self-host/hl /toolchain/bin/hl target/tools target/graphics-linux-x86_64
RUN /toolchain/bin/hl prepare-std && readelf -l /toolchain/lib/hilen/hl | grep -F '/lib64/ld-linux-x86-64.so.2'
RUN mkdir /release && tar -czf /release/hilen-linux-x86_64.tar.gz -C /toolchain bin lib

FROM scratch AS release
COPY --from=builder /release/ /
