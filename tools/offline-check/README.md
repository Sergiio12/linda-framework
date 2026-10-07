# Comprobación offline de la CLI

`run.sh` compila el módulo `config` de `crates/linda-cli` y ejecuta sus tests
contra `linda_core_shim.rs`, un sustituto mínimo de `linda_core` con su propio
lector de TOML. Solo necesita un `rustc` con la biblioteca estándar: no usa
cargo ni descarga nada.

```sh
RUSTC=/ruta/a/rustc OUT=/tmp/linda-offline-check tools/offline-check/run.sh
```

Si el `rustc` trae bibliotecas compartidas (los paquetes `@rustbin` de npm, por
ejemplo), exporta antes su directorio `lib` en `LD_LIBRARY_PATH`.

Es la red de seguridad para entornos sin crates.io, no la comprobación de
verdad: en un checkout normal, `cargo test -p linda-cli` compila el módulo
contra el `linda_core` real y es lo que hay que mirar. El shim mantiene la forma
de los pocos elementos que `config.rs` usa (un `Environment` con historial y
fuentes, su builder, el enmascarado y el literal JSON), así que un cambio de API
en el core se nota aquí, pero su lectura de TOML es propia y deliberadamente
pequeña.
