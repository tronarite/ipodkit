# Cómo contribuir

Gracias por tu interés en iPodKit. Es un proyecto pequeño que se mantiene en el tiempo libre, así que cualquier ayuda cuenta: informar de un error, probarlo con otro modelo de iPod, mejorar la documentación o enviar código.

Antes de empezar, lee [docs/AI.md](docs/AI.md): casi todo el código lo ha escrito una IA, y eso influye en cómo conviene revisarlo.

## Informar de errores

Abre un [issue](https://github.com/tronarite/ipodkit/issues/new/choose) con la plantilla de error e incluye:

- la versión de iPodKit, la de macOS y el modelo de tu Mac;
- el modelo y la generación de tu iPod;
- qué hiciste, qué esperabas y qué pasó;
- la salida de `ipodkit status`;
- si viene al caso, las líneas relevantes de `~/Library/Application Support/ipodkit/agent.log` o `ui-run.log`.

> [!IMPORTANT]
> **Quita tus datos personales antes de pegar nada.** Los registros contienen títulos de canciones, artistas, nombres de playlists y rutas con tu nombre de usuario (`/Users/tu-usuario/…`). Sustitúyelos por algo genérico. Nunca pegues tu API key, tu secreto o tu sesión de Last.fm, ni tu Client ID o tokens de Spotify.

Los problemas de seguridad no van en un issue público: sigue las instrucciones de [SECURITY.md](SECURITY.md).

### Probarlo con otros iPods

Solo se ha probado con un iPod nano de 5.ª generación. Si tienes otro modelo, nos ayuda mucho saber si funciona. Usa los modos de simulación, que no envían ni cambian nada:

```sh
ipodkit status
ipodkit scrobble --dry-run
```

Y cuéntanos el resultado en un issue, aunque todo vaya bien.

## Proponer cambios

Para cambios grandes o de comportamiento, abre antes un issue para comentarlo. Para erratas y arreglos pequeños, envía directamente el pull request.

## Entorno de desarrollo

Necesitas macOS 13 o posterior, las herramientas de línea de comandos de Xcode y Rust 1.82 o posterior (por ejemplo, `rustup` de Homebrew).

```sh
cargo build                 # compilar
cargo test                  # tests (los del emparejamiento están en src/matcher.rs)
cargo clippy -- -D warnings # avisos de estilo y posibles fallos
cargo fmt                   # formato (ver rustfmt.toml)
./bundle.sh                 # empaquetar e instalar la app para probarla de verdad
```

La integración continua compila y pasa los tests en macOS arm64 en cada push y pull request.

Algunas cosas solo se prueban de verdad desde `iPodKit.app` (notificaciones con icono, permisos de macOS), así que usa `./bundle.sh` para eso. Recuerda que, tras cada `./bundle.sh`, macOS vuelve a pedir el permiso de Volúmenes extraíbles porque la firma *ad hoc* cambia.

### Probar sin tocar tus datos

- **`--dry-run`** (o `-n`) en `scrobble`, `sync`, `top` e `import` muestra lo que se haría sin enviar nada a Last.fm ni cambiar tus playlists. Como mucho, puede abrir Música oculta un momento. En `sync`, sí consulta en Spotify o iTunes los álbumes que haga falta y guarda la respuesta en `album_totals.json`.
- **`IPODKIT_DATA=/ruta/a/otra/carpeta`** hace que iPodKit use otro directorio de datos en lugar de `~/Library/Application Support/ipodkit`. Ojo: Música, el iPod y el Llavero siguen siendo los reales.
- **`IPODKIT_DEMO=1`** abre la ventana en modo demostración. Lee los datos del directorio de `IPODKIT_DATA`, muestra todas las conexiones como activas y no lanza ninguna actualización: no toca Música, ni el iPod, ni el Llavero. Sirve para hacer capturas de pantalla sin datos reales. Rellena ese directorio con datos inventados (`config.json`, `recent.json`, etc.; el formato está en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#ficheros-de-datos)):

  ```sh
  IPODKIT_DEMO=1 IPODKIT_DATA=/tmp/ipodkit-demo ~/Applications/iPodKit.app/Contents/MacOS/ipodkit ui
  ```

## Normas del proyecto

Estas normas protegen los datos de quien usa la app. Un pull request que no las cumpla no se puede aceptar:

1. **Nunca escribir en el iPod.** Todo se lee de la copia en `snapshot/`.
2. **Nunca borrar canciones de la biblioteca de Música** ni tocar playlists que no haya creado iPodKit. Las playlists se identifican por su identificador persistente, no por el nombre.
3. **Nunca sobrescribir datos del usuario**, como una letra que ya existe.
4. **Ninguna escucha se puede perder.** Se guarda primero en la cola y luego se marca como leída.
5. **Los secretos, solo en el Llavero.** Nada de claves ni tokens en el código, en `config.json` ni en los registros. Cada usuario usa sus propias claves de API.
6. **Nada de datos personales en el repositorio**: ni en el código, ni en los tests, ni en las capturas, ni en los mensajes de commit. Usa nombres inventados en los tests y rutas como `/Users/tu-usuario/…` en los ejemplos.
7. **Sin telemetría** y sin servicios externos nuevos sin hablarlo antes. Si añades uno, documenta en el README qué datos se le envían.
8. **Nada residente.** El trabajo lo hace un proceso que empieza y termina; la ventana solo vive mientras está abierta.

## Estilo

- **Textos de la interfaz, mensajes de error, comentarios y documentación en español**, en un tono claro y cercano. Usa las comillas latinas («») para los nombres de la interfaz.
- Los mensajes de error tienen que decir qué hacer, no solo qué ha fallado (por ejemplo: «la sesión de Last.fm ha caducado: vuelve a conectar Last.fm»).
- Pocas dependencias: antes de añadir una crate, mira si se puede hacer con lo que ya hay o con un framework del sistema.
- Formato con `cargo fmt` (líneas de hasta 120 caracteres, ver `rustfmt.toml`).
- Si el cambio se nota para el usuario, añádelo a `CHANGELOG.md`, en la sección «Sin publicar».

## Contribuciones hechas con IA

Son bienvenidas. Este proyecto se ha hecho así. Solo te pedimos:

- que lo digas en el pull request;
- que entiendas el código que envías y lo hayas probado tú, a ser posible con un iPod de verdad;
- que mantengas la línea `Co-Authored-By:` que añada tu herramienta en los commits, para que quede constancia.

## Licencia

Al contribuir, aceptas que tu aportación se publique con la [licencia MIT](LICENSE) del proyecto.

## Capturas de pantalla

Las capturas de `docs/screenshots/` se generan con datos inventados, nunca con los tuyos:

```bash
IPODKIT_DEMO=1 IPODKIT_DATA=/ruta/a/datos-de-ejemplo IPODKIT_APPEARANCE=light \
  IPODKIT_SNAPSHOT="$PWD/docs/screenshots/ventana.png" ~/Applications/iPodKit.app/Contents/MacOS/ipodkit
```

`IPODKIT_SNAPSHOT` hace que la ventana se dibuje a resolución Retina en un PNG y se cierre sola. Usa `IPODKIT_APPEARANCE=dark` y `ventana-oscuro.png` para la versión oscura.
