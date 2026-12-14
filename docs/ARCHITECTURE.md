# Arquitectura

Este documento explica cómo está hecho iPodKit por dentro: los módulos, el flujo de una actualización, los ficheros de datos y las decisiones de diseño. Para instalarlo y usarlo, mira el [README](../README.md) y la [guía de instalación](INSTALL.md).

- [Visión general](#visión-general)
- [Módulos](#módulos)
- [Procesos: quién ejecuta qué](#procesos-quién-ejecuta-qué)
- [Flujo de una actualización](#flujo-de-una-actualización)
- [Lectura del iPod](#lectura-del-ipod)
- [Scrobble](#scrobble)
- [«Me encanta»](#me-encanta)
- [Música, Spotify y el emparejamiento](#música-spotify-y-el-emparejamiento)
- [Playlists automáticas](#playlists-automáticas)
- [Letras](#letras)
- [Ficheros de datos](#ficheros-de-datos)
- [Secretos](#secretos)
- [Servicios externos](#servicios-externos)
- [Decisiones de diseño](#decisiones-de-diseño)

## Visión general

iPodKit es **un solo ejecutable** (`ipodkit`) escrito en Rust. Hace de tres cosas a la vez:

- **App de ventana**: si se abre sin argumentos desde `iPodKit.app`, o con `ipodkit ui`, muestra una ventana AppKit hecha con [objc2](https://github.com/madsmtm/objc2).
- **Herramienta de línea de comandos**: `ipodkit status`, `ipodkit sync`, etc.
- **Agente**: launchd ejecuta `ipodkit auto` en cada montaje de disco, cada 6 horas y al iniciar sesión.

No hay ningún proceso residente. Cada ejecución hace su trabajo y termina.

```text
                    ┌──────────────────────────────┐
  montaje de disco  │ launchd: com.ipodkit.agent   │
  cada 6 h ────────▶│   ipodkit auto               │──┐
                    └──────────────────────────────┘  │
                    ┌──────────────────────────────┐  │   ┌─────────────────────────┐
  iPodKit.app ─────▶│ ventana (ui.rs)              │  ├──▶│ run_all (main.rs)        │
                    │   lanza `ipodkit run` hijo   │──┘   │  1. scrobble  (iPod)     │
                    └──────────────────────────────┘      │  2. love      (iPod)     │
                                                          │  3. sync      (Música)   │
                                                          └─────────────────────────┘
```

## Módulos

| Fichero | Qué hace |
|---|---|
| `src/main.rs` | Punto de entrada: interpreta los comandos y orquesta `run_all`. También instala y desinstala el agente de launchd. |
| `src/ui.rs` | La ventana (AppKit). Las tareas lentas las hace un proceso hijo, así que la ventana nunca se bloquea. |
| `src/ipod.rs` | Localiza el iPod (tabla de montajes e IOKit), copia sus ficheros y lee escuchas y valoraciones. Nunca escribe en el iPod. |
| `src/scrobble.rs` | Calcula las escuchas nuevas, la cola, el historial para la ventana y el aviso de los 14 días. |
| `src/lastfm.rs` | API de Last.fm: firma de peticiones, inicio de sesión, `track.scrobble`, `track.love` y `track.unlove`. |
| `src/love.rs` | Pasa las valoraciones del iPod a «Me encanta» en Last.fm y, opcionalmente, a «Me gusta» en Spotify. |
| `src/spotify.rs` | Lectura de playlists (página pública de inserción o Web API), OAuth con PKCE, «En bucle» y «Me gusta». |
| `src/matcher.rs` | Empareja canciones de Spotify (o del iPod) con canciones de la biblioteca de Música. Tiene tests. |
| `src/music.rs` | Controla la app Música con JavaScript for Automation mediante `osascript`. |
| `src/sync.rs` | Mantiene Música al día: playlists de Spotify, Singles, «En bucle», las otras playlists automáticas y las letras. |
| `src/lyrics.rs` | Busca letras en LRCLIB. |
| `src/catalog.rs` | Pregunta a Spotify o iTunes cuántas pistas tiene un álbum (como mucho 40 por ejecución). |
| `src/covers.rs` | Descarga las portadas de las playlists de Spotify, reducidas a 96 px, para la ventana. |
| `src/config.rs` | Lee y escribe `config.json`. |
| `src/util.rs` | Utilidades: directorio de datos, JSON atómico, Llavero, HTTP, notificaciones, candado, vigilante de tiempo. |
| `bundle.sh` | Compila, monta `iPodKit.app`, la firma *ad hoc*, la instala y registra el agente. |
| `assets/make_icon.swift` | Dibuja el icono (`assets/icon_1024.png`) con AppKit. |
| `dmg.sh` | Crea el instalador `iPodKit-<versión>.dmg` (fondo Retina, icono de volumen y disposición en Finder) y su `.sha256`. |
| `assets/make_dmg_bg.swift` | Dibuja el fondo `@1x` y `@2x` de la ventana del instalador con AppKit. |

## Procesos: quién ejecuta qué

### El agente (`ipodkit auto`)

`ipodkit install` escribe `~/Library/LaunchAgents/com.ipodkit.agent.plist` con:

- `StartOnMount`: se ejecuta cada vez que se monta un disco, sea o no el iPod;
- `StartInterval` de 21 600 s: también cada 6 horas;
- `RunAtLoad`: también al cargarse, es decir, al iniciar sesión;
- `Nice` y `LowPriorityIO`, para molestar lo menos posible;
- `AssociatedBundleIdentifiers` = `com.ipodkit.app`, para que macOS asocie el agente a la app en sus ajustes;
- la salida a `agent.log`.

La ruta del ejecutable se guarda resuelta, sin enlaces simbólicos. Así los permisos de macOS (Volúmenes extraíbles, Automatización) son los de `iPodKit.app`.

`auto` funciona así:

1. Busca un volumen local (HFS o FAT, en `/Volumes`) que contenga `iPod_Control/iTunes/iTunesCDB` o `iTunesDB`. No toca unidades de red.
2. Si no lo encuentra pero hay un iPod en el bus USB (IOKit, fabricante Apple con identificador de producto de iPod), espera hasta 20 segundos a que se monte. Hay que leerlo antes de que Finder sincronice.
3. Si no hay iPod, comprueba el aviso de los 14 días y termina.
4. Si hay iPod, ejecuta `run_all`.

### La ventana

La ventana no hace trabajo lento en su propio proceso. Para actualizar, conectar Last.fm o conectar Spotify, lanza el mismo ejecutable como proceso hijo (`ipodkit run`, `lastfm-login` o `spotify-login`) con la salida en `ui-run.log`. Cada medio segundo comprueba:

- si el hijo ha terminado;
- si `config.json` ha cambiado (lo escriben el agente o el hijo);
- si `progress.txt` tiene un paso nuevo («Leyendo las escuchas del iPod…»);
- si han llegado portadas nuevas;
- el estado del iPod: cada 2 segundos por IOKit y, además, con las notificaciones de montaje y expulsión de `NSWorkspace`.

Al cerrar la ventana, la app termina (`applicationShouldTerminateAfterLastWindowClosed`).

### Exclusión mutua

`util::lock()` toma un `flock` sobre el fichero `lock` del directorio de datos. Si el agente ya está trabajando (por ejemplo, porque acabas de conectar el iPod), la ventana espera a que lo suelte y entonces se refresca. Varios montajes seguidos tampoco procesan lo mismo dos veces.

### Vigilante de tiempo

`util::watchdog()` y `util::deadline()` matan el proceso si se pasa de plazo: 90 segundos para leer el iPod y enviar las escuchas, y 15 minutos para todo lo demás. Un aviso de permiso sin contestar o un disco colgado no pueden dejar el agente bloqueado. Si el plazo vence mientras se leía el iPod, la ventana explica que probablemente macOS está esperando que pulses «Permitir».

## Flujo de una actualización

`run_all` (en `main.rs`) hace siempre lo mismo y en este orden:

1. **Scrobble.** Va primero porque es lo urgente: Finder vacía el registro de escuchas al sincronizar. Con iPod, `scrobble::run`; sin iPod, `scrobble::flush`, que solo vacía la cola.
2. **«Me encanta»** (solo con iPod).
3. **Música** (`sync::run`):
   1. Si Spotify está conectado, trae tu lista de playlists y descarga las portadas.
   2. Abre Música oculta si hace falta y lee la biblioteca.
   3. Singles.
   4. Playlists de Spotify marcadas (y borra las desmarcadas).
   5. «En bucle».
   6. «Redescubre», «Recién añadidas» y «Sin escuchar».
   7. Letras (hasta 60 canciones por actualización).
   8. Cierra Música si la abrió iPodKit.
4. **Notificación** con el resumen, si hubo cambios. Solo la envía el agente; desde la ventana el resumen se ve en la propia ventana.

Un fallo en un paso no impide los siguientes. Por ejemplo, si Spotify no responde, «En bucle» se hace solo con el iPod y el resto sigue.

## Lectura del iPod

`ipod::snapshot` copia a `snapshot/`:

- `Play Counts`, primero, porque es lo que Finder vacía;
- `iTunesCDB` (o `iTunesDB` si no existe la versión comprimida);
- `iTunes Library.itlp/Library.itdb`, con los metadatos;
- `iTunes Library.itlp/Dynamic.itdb` y sus ficheros `-wal` y `-shm`, con escuchas y valoraciones.

La «generación» de la base de datos es el MD5 de `iTunesCDB`/`iTunesDB`. Si cambia, Finder ha sincronizado desde la última lectura.

Las escuchas salen de dos fuentes, que se combinan quedándose con el máximo, porque según el momento el iPod (o Finder) deja los datos en una, en la otra o en las dos:

- **`Play Counts`** (formato clásico): la entrada *k* corresponde a la canción *k* (`mhit`) de la iTunesDB, que se descomprime con zlib si es `iTunesCDB`. Contiene el número de escuchas y la última hora de reproducción en **hora local**, contada desde 1904.
- **`Dynamic.itdb`** (SQLite, nano de 5.ª generación en adelante): tabla `item_stats`, con `play_count_recent`, `play_count_user` y `date_played` (UTC, desde 2001).

Los metadatos (título, artista, álbum y duración) salen de `Library.itdb`. Si el campo de artista contiene varios separados por `/`, se usa el artista del álbum o el primero, salvo que alguna parte sea muy corta: así no se rompen nombres de grupo que llevan barra.

Las valoraciones (0–100, 20 por estrella) salen de `Dynamic.itdb` y de `Play Counts`. Las de `Play Counts` tienen prioridad, porque son las que acabas de poner en el iPod.

## Scrobble

`scrobble::run`:

1. Lee las escuchas del snapshot.
2. Las compara con `ledger.json`, que guarda el `[contador, última hora]` visto de cada canción en la generación actual. Si la generación ha cambiado, el ledger se reinicia.
3. Para cada canción con escuchas nuevas, crea *n* scrobbles. La hora del último es la real; las anteriores se colocan hacia atrás restando la duración de la canción, con un máximo de 20 por canción.
4. Descarta lo que ya consta en `sent.json` (la última hora enviada por canción, que sobrevive a las sincronizaciones), lo de más de 14 días, lo que tiene fecha en el futuro y las canciones de menos de 30 segundos.
5. **Recuperación tras Finder**: si Finder sincronizó antes de que iPodKit leyera, los contadores ya están a cero. Pero si la hora de la última escucha es posterior a la lectura anterior, hubo al menos una escucha, y se recupera esa.
6. Guarda **primero** la cola (`pending.json`) y **después** el ledger. Así nunca se pierde una escucha, aunque el proceso muera entre medias.
7. Envía la cola a Last.fm en lotes de 50 (`track.scrobble`). Lo aceptado se apunta en `plays.json` y en `recent.json`. Lo que Last.fm ignora se apunta con su motivo. Si hay un error de red o de sesión, la cola se conserva y se reintenta la próxima vez.

**Aviso de los 14 días**: `days_since_read()` mira `last_read` en `ledger.json`. Desde 10 días, `stale_warning()` devuelve el texto que muestran la ventana y `ipodkit status`. El agente, cuando se ejecuta sin iPod, lo notifica como mucho una vez cada 20 horas (`stale_warned.json`).

## «Me encanta»

`love::run` compara las valoraciones del iPod con `loved.json`:

- **4–5 estrellas** y aún no marcada: `track.love` en Last.fm. Si está activado «Me gusta», además busca la canción en Spotify (por título y artista, quedándose con la de duración más parecida) y la guarda. Si no la encuentra, se apunta igualmente para no buscarla cada vez.
- **1–3 estrellas** y marcada por iPodKit: `track.unlove`. Los «Me gusta» de Spotify no se deshacen nunca.

Las claves de `loved.json` son artista y título normalizados.

## Música, Spotify y el emparejamiento

### Música

`music.rs` ejecuta pequeños scripts JXA con `/usr/bin/osascript -l JavaScript`. Los argumentos viajan como JSON en `argv`, nunca interpolados en el código. Hay funciones para:

- leer la biblioteca: identificador persistente, título, artista, duración, ubicación, número de reproducciones, última reproducción y fecha de alta;
- listar playlists normales (no inteligentes);
- crear o rellenar una playlist por su identificador persistente;
- borrar una playlist (las canciones se quedan en la biblioteca);
- leer canciones sin letra y escribir letras.

Si Música no estaba abierta, se abre oculta (`open -gja Music`) y se cierra al terminar.

### Spotify

- **Vía pública**: descarga `https://open.spotify.com/embed/playlist/<id>` y lee el JSON `__NEXT_DATA__`. Solo funciona con playlists públicas y devuelve como mucho 100 canciones.
- **Web API**: OAuth *Authorization Code* con PKCE. Un `TcpListener` temporal en `127.0.0.1:8888` recibe la respuesta y comprueba el parámetro `state`. El refresh token se guarda en el Llavero y se renueva en cada uso. Si la Web API falla con una playlist, se intenta la vía pública.

Al sincronizar, cada playlist marcada se lee, se empareja con la biblioteca y se vuelca en una playlist de Música cuyo identificador persistente se guarda en `config.json` (`music_pid`). Si ya existe una playlist tuya con el mismo nombre que no creó iPodKit, la nueva se llama «Nombre (Spotify)». Si la lista de canciones no ha cambiado, no se toca.

### Emparejamiento (`matcher.rs`)

1. **Título normalizado**: en minúsculas, sin acentos, sin lo que va entre paréntesis o corchetes, sin «- Remastered…» ni nada detrás de « - », sin «feat.», y solo con letras y números.
2. Entre las canciones de la biblioteca con el mismo título normalizado, se eligen las que tienen **algún artista en común** y, de esas, la de **duración más parecida**.
3. Si ningún artista coincide, solo se acepta una canción cuya duración difiera **2 segundos o menos**.

Los tests de `matcher.rs` cubren estos casos con nombres inventados.

## Playlists automáticas

Todas se rellenan con `fill_auto`, que guarda su estado (identificador persistente, canciones y nombre) en un JSON propio y solo toca Música si algo ha cambiado. Si desactivas una, su playlist se borra de Música y su JSON desaparece.

| Playlist | Estado | Criterio |
|---|---|---|
| «En bucle» | `top.json` | Puntuación: tus 50 más escuchadas de Spotify (`short_term`), con 100 puntos para la n.º 1 y 2 menos por puesto; 6 puntos por cada una de tus 50 últimas escuchas en Spotify; 6 puntos por cada escucha del iPod en los últimos `top_days` días. Se queda con las `top_size` primeras (30) que tengas en Música. |
| «Redescubre» | `auto_redisc.json` | Reproducidas al menos 2 veces según Música, la última hace más de 30 días, que no estén en «En bucle» ni se hayan escuchado en el iPod en los últimos 90 días. Primero las más escuchadas. Hasta 30. |
| «Recién añadidas» | `auto_recent.json` | Las 50 de fecha de alta más reciente. |
| «Sin escuchar» | `auto_unplayed.json` | Con 0 reproducciones en Música y sin escuchas recientes en el iPod, de la más nueva a la más antigua. Hasta 50. |
| «Singles» | (ninguno) | Las canciones que están sin su álbum. Ver abajo. |

Las escuchas del iPod tardan en aparecer en Música, porque solo llegan al sincronizar con Finder. Por eso las listas usan también `plays.json`: las escuchas enviadas a Last.fm en los últimos 90 días.

**Singles** agrupa la biblioteca por nombre de álbum, sin distinguir acentos, signos ni «(Remastered…)» (dos artistas que chocan en el mismo número de pista se cuentan aparte, y los discos de un álbum doble suman sus pistas). Los «- Single» son siempre singles. Si ninguna etiqueta dice el total de pistas, se pregunta a Spotify o a iTunes (`catalog.rs`, con caché en `album_totals.json`). El álbum está si hay tres o más títulos distintos y son más de la mitad del mayor número de pista (o total de pistas) que se conozca, o dos que sean el disco entero. El resto de canciones son singles. Las ya agrupadas cuentan con su álbum y número originales (`singles_tags.json`). La playlist es un reflejo de esa regla, y las canciones que dejan de cumplirla recuperan su álbum. Con la biblioteca vacía no se toca nada.

## Letras

`lyrics::run`:

1. Pide a Música las canciones sin letra y se queda con las de las playlists que gestiona iPodKit. Con `ipodkit lyrics --all`, se queda con toda la biblioteca.
2. Salta las que ya se buscaron sin éxito hace menos de 30 días (`lyrics_tried.json`).
3. Busca cada una en LRCLIB:
   1. primero, `GET /api/get` con artista, título, álbum y duración;
   2. si no hay coincidencia exacta, `GET /api/search` por artista y título, aceptando solo resultados con una duración de ±3 segundos.
4. Usa la letra sin sincronizar (`plainLyrics`). Las canciones instrumentales cuentan como «sin letra».
5. Espera al menos 250 ms entre peticiones. Ante un 429 espera 5 y luego 15 segundos antes de rendirse. Tras 3 errores de red, lo deja para la próxima vez.
6. Escribe las letras en Música en grupos de 25. Una canción que ya tiene letra no se toca nunca, porque ni siquiera entra en la lista.

Límites por ejecución: 60 en cada actualización, 200 con `ipodkit lyrics` y 500 con `--all`.

## Ficheros de datos

Todo está en `~/Library/Application Support/ipodkit/` y no hay secretos. Los JSON se escriben de forma atómica: primero a `.tmp` y luego se renombra.

| Fichero | Contenido |
|---|---|
| `config.json` | Configuración (playlists de Spotify marcadas, interruptores, Singles, «En bucle») y el estado que muestra la ventana (último envío, último resultado, último error). |
| `ledger.json` | Generación de la base de datos del iPod, `[contador, última hora]` por canción y hora de la última lectura (`last_read`). |
| `sent.json` | Última hora de escucha enviada por canción. Sobrevive a las sincronizaciones con Finder y evita duplicados. |
| `pending.json` | Cola de escuchas aún no enviadas. |
| `recent.json` | Las últimas 40 escuchas con su estado (enviada, ignorada, corta o antigua) para la ventana. |
| `plays.json` | Escuchas del iPod enviadas a Last.fm en los últimos 90 días (para las playlists automáticas). |
| `top.json` | Estado de «En bucle». |
| `auto_redisc.json`, `auto_recent.json`, `auto_unplayed.json` | Estado de «Redescubre», «Recién añadidas» y «Sin escuchar». |
| `lyrics_tried.json` | Canciones sin letra en LRCLIB y cuándo se buscaron. |
| `album_totals.json` | Pistas de cada álbum según Spotify o iTunes; los no encontrados se reintentan al mes. |
| `loved.json` | Canciones marcadas por iPodKit en Last.fm y en Spotify. |
| `singles_tags.json` | Etiquetas originales de los Singles agrupados en un álbum. |
| `stale_warned.json` | Cuándo se notificó por última vez el aviso de los 14 días. |
| `covers/` | Portadas de las playlists de Spotify (JPEG de 96 px). |
| `snapshot/` | Copia de los ficheros del iPod de la última lectura. |
| `agent.log` | Salida del agente de launchd. |
| `ui-run.log` | Salida de la última tarea lanzada desde la ventana. |
| `progress.txt` | Paso en curso de una actualización (para la ventana). Se borra al terminar. |
| `lock` | Fichero del candado. |

La variable de entorno `IPODKIT_DATA` permite usar otro directorio de datos. Con `IPODKIT_DEMO=1`, la ventana entra en modo demostración: lee datos de ejemplo, finge que todo está conectado y no toca ni Música ni el iPod ni el Llavero (ver [CONTRIBUTING.md](../CONTRIBUTING.md)).

## Secretos

Se guardan en el Llavero de macOS con `/usr/bin/security`, en el servicio `ipodkit`:

| Cuenta | Contenido |
|---|---|
| `lastfm_api_key`, `lastfm_secret` | Tu API key y tu secreto de Last.fm (`ipodkit lastfm-setup`). |
| `lastfm_session` | La sesión de Last.fm (`ipodkit lastfm-login`). |
| `spotify_client_id` | El Client ID de tu app de Spotify. |
| `spotify_refresh` | El refresh token de Spotify. |
| `spotify_scope` | Los permisos concedidos por Spotify (para saber si hay que reconectar). |

Para guardar, el valor se pasa por la entrada estándar de `security -i` y no como argumento, así que no aparece en la lista de procesos. Más detalles en [SECURITY.md](../SECURITY.md).

## Servicios externos

| Servicio | Endpoints | Datos enviados |
|---|---|---|
| Last.fm | `https://ws.audioscrobbler.com/2.0/` (`auth.getToken`, `auth.getSession`, `track.scrobble`, `track.love`, `track.unlove`) | Artista, título, álbum, hora y duración de las escuchas; artista y título para «Me encanta». Peticiones firmadas con MD5 según la API de Last.fm. |
| Spotify | `open.spotify.com/embed/playlist/…`, `accounts.spotify.com`, `api.spotify.com/v1/…` (`me/playlists`, `playlists/{id}`, `me/top/tracks`, `me/player/recently-played`, `search`, `me/tracks`) | Identificadores de playlists. Con «Me gusta», título y artista para buscar la canción. |
| Servidor de imágenes de Spotify | URLs de las portadas que devuelve Spotify | Solo la descarga de la imagen. |
| LRCLIB | `https://lrclib.net/api/get`, `/api/search` | Artista, título, álbum y duración. |
| iTunes | `https://itunes.apple.com/search` | Artista, álbum y país de la tienda. |

Todas las peticiones HTTP usan `ureq` con el TLS del sistema (`native-tls`), un tiempo de espera de 30 segundos y el agente de usuario `ipodkit/<versión> (+https://github.com/tronarite/ipodkit)`. No hay telemetría.

## Decisiones de diseño

- **Nada residente.** launchd ya sabe cuándo se monta un disco. Un proceso que vive milisegundos gasta menos que uno que vigila todo el día.
- **Solo lectura sobre el iPod.** Se copia y se trabaja con la copia. Un fallo de iPodKit no puede dañar la base de datos del iPod.
- **Primero la cola, luego el ledger.** En el peor caso se repite un envío (y `sent.json` lo evita), pero nunca se pierde una escucha.
- **La ventana lanza procesos hijos.** AppKit exige el hilo principal, y Música, la red o un aviso de permiso pueden tardar. Con un hijo, la ventana sigue respondiendo y el trabajo es el mismo que hace el agente.
- **JXA mediante `osascript` en vez de ScriptingBridge.** Es más simple, sin enlazar más frameworks, y los fallos de Música quedan aislados en un proceso aparte.
- **El Llavero mediante `security`.** No hace falta enlazar Security.framework y los secretos no tocan el disco.
- **Pocas dependencias y un binario pequeño.** Se compila con `opt-level = "z"`, LTO, `panic = "abort"` y sin símbolos, y solo usa frameworks del sistema.
- **No pisar lo del usuario.** Las playlists se identifican por su identificador persistente, nunca por el nombre (salvo Singles). Si hay un choque de nombres, se crea «Nombre (Spotify)». Las letras solo se escriben donde no hay.
