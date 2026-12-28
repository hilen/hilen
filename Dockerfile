FROM gcc:15.3.0 AS bootstrap
WORKDIR /src/seed
COPY bootstrap/compiler/ ./
RUN cc -std=c23 -pthread -ffunction-sections -fdata-sections -Wl,--gc-sections program.c std/*.c -lm -latomic -o hl

WORKDIR /src
COPY bootstrap/graphics.mk bootstrap/graphics.mk
COPY compiler/ compiler/
COPY driver/ driver/
COPY std/ std/
RUN seed/hl build driver /out

FROM gcc:15.3.0
RUN apt-get update && apt-get install -y --no-install-recommends clang && rm -rf /var/lib/apt/lists/*
COPY --from=bootstrap /out/program /usr/local/bin/hl
RUN hl prepare-std
WORKDIR /work
