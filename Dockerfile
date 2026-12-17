FROM gcc:15.3.0 AS bootstrap
WORKDIR /src/seed
COPY bootstrap/compiler.tar.gz /tmp/compiler.tar.gz
RUN tar -xzf /tmp/compiler.tar.gz
RUN cc -std=c23 -pthread -ffunction-sections -fdata-sections -Wl,--gc-sections program.c std/*.c -lm -latomic -o hl

WORKDIR /src
COPY compiler/ compiler/
COPY standalone/ standalone/
COPY std/ std/
RUN seed/hl standalone /out

FROM gcc:15.3.0
COPY --from=bootstrap /out/program /usr/local/bin/hl
RUN hl prepare-std
WORKDIR /work
