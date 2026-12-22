The sources of GEN-LARP's stock engine that Beer RR's port changes, byte for
byte. The shader and pipeline caches are keyed by the bytes of the engine's
sources. Beer RR adds variants of five programs and leaves every other
translation as it was, so the caches are keyed by these files instead of the
changed ones, and nothing has to be translated again. The raw variants have a
key of their own (`shader_cache.rs`, `Variant::RrRaw`).

Checked by preparing every program with this engine over a cache the stock
sources had filled: all are found again, and none is translated anew. The
translated programs themselves have not been compared byte by byte.
