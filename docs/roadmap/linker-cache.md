# Linking with a library search path

The [standalone driver](../../standalone/main.hl) sends the library flags to
`cc` on each build. The [build cache](../../standalone/cache.hl) records
`LIBRARY_PATH` with the compiler flags. A change to that path changes the
cache key. A failed link must leave the previous executable intact.
