## Qué cambia

<!-- Describe el cambio y por qué. Si cierra un issue: «Cierra #123». -->

## Cómo lo has probado

<!-- Modelo de iPod, versión de macOS, comandos ejecutados (`ipodkit status`, `--dry-run`…). -->

## Comprobaciones

- [ ] `cargo build --release` compila sin avisos nuevos.
- [ ] `cargo test --release` pasa.
- [ ] Nada escribe en el iPod (solo se lee de la copia en `snapshot`).
- [ ] No hay claves, tokens, rutas personales (`/Users/…`) ni datos de mi biblioteca en el código, los tests o las capturas.
- [ ] Los textos nuevos de la interfaz y la documentación están en español.
- [ ] He actualizado `CHANGELOG.md` (sección «Sin publicar») si el cambio se nota para el usuario.
