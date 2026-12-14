<div align="center">

<img src="assets/icon_1024.png" alt="Icono de iPodKit: un iPod nano sobre un fondo degradado" width="128">

# iPodKit

**Tus escuchas del iPod a Last.fm y tus playlists de Spotify al iPod, sin dejar nada en marcha.**

[![macOS 13+](https://img.shields.io/badge/macOS-13%2B-000000?logo=apple&logoColor=white)](#requisitos)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-B7410E?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-2F80ED)](LICENSE)
[![Hecho con Claude Code](https://img.shields.io/badge/Hecho_con-Claude_Code-D97757?logo=claude&logoColor=white)](https://claude.com/claude-code)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/ventana-oscuro.png">
    <img src="docs/screenshots/ventana.png" alt="Ventana de iPodKit: a la izquierda, las conexiones con iPod, Last.fm y Spotify y la lista de últimas escuchas enviadas; a la derecha, los interruptores de las playlists automáticas y la lista de playlists de Spotify con sus portadas" width="880">
  </picture>
  <br><sub>Capturas con datos de ejemplo inventados (modo demostración).</sub>
</p>

> [!NOTE]
> **Hecho con IA.** El código y la documentación de este proyecto los ha escrito Claude (el modelo de Anthropic) con Claude Code. El dueño del repositorio lo ha dirigido y probado en su propio Mac y su propio iPod. Léelo antes de confiarle tus datos: [docs/AI.md](docs/AI.md).

## English summary

iPodKit is a small native macOS app (Rust + AppKit, Apple Silicon, macOS 13+) for people who still use an iPod nano. When you plug the iPod in, a launchd agent reads a *copy* of its play log (it never writes to the iPod) and scrobbles your plays to Last.fm, queueing them if you're offline. It also turns 4–5★ ratings into Last.fm "loves", mirrors chosen Spotify playlists into Apple Music using only songs you already own, builds a few automatic playlists fills in missing lyrics from LRCLIB and keeps a «Singles» playlist of songs you own without their album (checking track counts against Spotify or the iTunes catalogue). Nothing stays running in the background. You bring your own Last.fm API key (and, optionally, your own Spotify developer app). The UI and docs are Spanish-only, and it has only been tested on an iPod nano 5G. It was written by Claude via Claude Code: see [docs/AI.md](docs/AI.md).

## Índice

- [Qué hace](#qué-hace)
- [Requisitos](#requisitos)
- [Instalación rápida](#instalación-rápida)
- [Configuración](#configuración)
- [Uso](#uso)
- [Cómo funciona](#cómo-funciona)
- [Privacidad](#privacidad)
- [Limitaciones conocidas](#limitaciones-conocidas)
- [Preguntas frecuentes y problemas](#preguntas-frecuentes-y-problemas)
- [Desinstalar](#desinstalar)
- [Hecho con IA](#hecho-con-ia)
- [Aviso legal](#aviso-legal)
- [Licencia](#licencia)
- [Créditos](#créditos)

## Qué hace

iPodKit es una app nativa para macOS escrita en Rust (AppKit a través de [objc2](https://github.com/madsmtm/objc2)). No deja ningún proceso residente: un agente de launchd ejecuta `ipodkit auto` cada vez que se monta un disco y, además, cada 6 horas. Si el disco no es un iPod, termina en milisegundos.

1. **Scrobble a Last.fm.** Lee lo que has escuchado en el iPod y lo envía a Last.fm. Trabaja sobre una copia de `Play Counts`, `iTunesCDB`, `Library.itdb` y `Dynamic.itdb`: **nunca escribe en el iPod**. Si no hay conexión, las escuchas se quedan en cola y se envían la próxima vez. Last.fm no admite escuchas de hace más de 14 días.
2. **Aviso de los 14 días.** Si llevas 10 días o más sin conectar el iPod, recibes una notificación (como mucho una al día) y la ventana muestra un aviso, para que no pierdas escuchas.
3. **«Me encanta».** Las canciones que valores con 4 o 5 estrellas en el iPod se marcan como «Me encanta» en Last.fm. Si luego las bajas a 1–3 estrellas, se desmarcan (solo las que marcó iPodKit). Si quieres, también se guardan en «Me gusta» de Spotify.
4. **Playlists de Spotify en Música.** Marca playlists de Spotify e iPodKit crea en la app Música una playlist equivalente con **solo las canciones que ya tienes**. No descarga nada. Funciona con playlists públicas sin cuenta de desarrollador, o con la Web API de Spotify si la conectas.
5. **Playlists automáticas.**
   - **«En bucle»**: las 30 canciones que más escuchas últimamente. Cruza tus más escuchadas de Spotify (unas 4 semanas), tus últimas escuchas allí y lo que has puesto en el iPod.
   - **«Redescubre»**: hasta 30 canciones que has puesto al menos 2 veces y llevas al menos 30 días sin poner.
   - **«Recién añadidas»**: las 50 últimas canciones que han entrado en tu biblioteca.
   - **«Sin escuchar»**: hasta 50 canciones que nunca has puesto, empezando por las más nuevas.
   - **«Singles»**: las canciones que están sin su álbum. Un álbum está si tienes tres o más canciones suyas y son más de la mitad de sus pistas (según los números de pista), o dos que sean el disco entero. Cuando llega el resto, salen de la playlist y, si las tenías agrupadas, recuperan su álbum.

   Para no mezclarlas, en Música las playlists automáticas van en la carpeta **«iPodKit»** y las de Spotify en la carpeta **«Spotify»**. Las que ya existían se mueven solas en la siguiente actualización. Tus otras playlists no se tocan.
6. **Letras.** Busca en [LRCLIB](https://lrclib.net) (gratis y sin clave) la letra de las canciones de esas playlists que no la tienen y la guarda en Música. **Nunca sobrescribe una letra que ya exista.** Las que no encuentra se vuelven a buscar pasados 30 días.
7. **Notificaciones**: escuchas enviadas, cambios en las playlists, errores y el aviso de los 14 días. Se envían con UserNotifications y el icono de la app si macOS lo permite. Con la firma *ad hoc* que se usa por defecto, macOS no lo permite, y entonces se envían sin icono (ver [las preguntas frecuentes](#preguntas-frecuentes-y-problemas)).

Después, sincroniza el iPod desde Finder como siempre: las playlists y las letras llegan al iPod en esa sincronización. Si en Finder eliges qué playlists sincronizar, marca las carpetas «iPodKit» y «Spotify» y entrarán todas sus listas, también las nuevas.

## Requisitos

- **Un Mac con Apple Silicon** y **macOS 13 Ventura o posterior**. Solo se ha probado en arm64.
- **Un iPod nano de 5.ª generación.** Es el único modelo probado. El código necesita que el iPod tenga `Library.itdb`, la base de datos SQLite que usan los nano de 5.ª generación en adelante. Con otros modelos puede no funcionar.
- **La app Música** con tus canciones como archivos locales, y el iPod sincronizado desde Finder.
- **Una cuenta de API de Last.fm propia** (gratuita): [last.fm/api/account/create](https://www.last.fm/api/account/create). iPodKit no trae claves: usa tu API key y tu secreto.
- **Opcional: una app de desarrollador de Spotify propia**, para playlists privadas, «En bucle» con datos de Spotify y «Me gusta». Desde febrero de 2026, Spotify exige **Premium** para las apps en modo desarrollo.
- **Para compilar:** Homebrew, `rustup` instalado con Homebrew (Rust 1.82 o posterior) y las herramientas de línea de comandos de Xcode.

## Instalación rápida

### Con el instalador (sin compilar nada)

1. Descarga **`iPodKit-0.6.0.dmg`** de la [última versión](https://github.com/tronarite/ipodkit/releases/latest).
2. Ábrelo y arrastra **iPodKit** a **Aplicaciones**.
3. La primera vez, haz **clic derecho en iPodKit › Abrir › Abrir**. La app no está firmada con un certificado de Apple, así que con doble clic macOS la bloquea. Si aun así no te deja abrirla, ve a **Ajustes del Sistema › Privacidad y seguridad**, baja hasta el aviso sobre iPodKit y pulsa **«Abrir igualmente»**. También puedes quitar la marca de cuarentena con `xattr -dr com.apple.quarantine /Applications/iPodKit.app`.
4. Al abrirse, iPodKit se apunta él solo para arrancar cada vez que conectes el iPod. Sigue en [Configuración](#configuración) para conectar Last.fm y Spotify.

Requiere un Mac con Apple Silicon (M1 o posterior).

### Compilando desde el código

```sh
brew install rustup
rustup default stable          # si aún no tienes una toolchain de Rust
git clone https://github.com/tronarite/ipodkit.git
cd ipodkit
./bundle.sh
```

`bundle.sh` hace todo esto:

- compila en modo release;
- empaqueta la app y la firma con una firma *ad hoc*;
- la instala en `~/Applications/iPodKit.app`;
- crea el enlace `~/.local/bin/ipodkit`;
- registra el agente de launchd.

Para usar el comando `ipodkit` en la terminal, `~/.local/bin` tiene que estar en tu `PATH`.

Luego:

1. Conecta el iPod y abre **iPodKit.app**. Acepta los avisos de permisos de macOS (ver [Permisos de macOS](#permisos-de-macos)).
2. En **Conexiones**, pulsa **«Conectar»** junto a Last.fm. Si aún no has guardado tu API key y tu secreto, la ventana te los pide. Después se abre Last.fm en el navegador: pulsa «Permitir acceso».
3. Opcional: pulsa **«Conectar…»** junto a Spotify y sigue las instrucciones.

La guía completa, con la configuración de Last.fm y Spotify paso a paso, está en [docs/INSTALL.md](docs/INSTALL.md).

## Configuración

### Last.fm

1. Crea una cuenta de API en [last.fm/api/account/create](https://www.last.fm/api/account/create). Obtendrás una **API key** y un **secreto compartido** («Shared secret»).
2. Guárdalos en el Llavero. Puedes hacerlo desde la ventana (al pulsar «Conectar», te los pide si faltan) o desde la terminal:

   ```sh
   ipodkit lastfm-setup <API_KEY> <SECRET>
   ```

3. Conecta tu cuenta con «Conectar» en la ventana o con `ipodkit lastfm-login`. Se abre Last.fm en el navegador: pulsa «Permitir acceso». Solo hace falta una vez.

### Spotify (opcional)

Sin configurar nada, puedes pegar enlaces de **playlists públicas**. iPodKit las lee de la página pública de inserción de Spotify, que solo devuelve las **100 primeras canciones**.

Para hacer más, conecta la Web API. La necesitas para:

- playlists privadas o de más de 100 canciones;
- ver todas tus playlists en la ventana;
- que «En bucle» use tus escuchas de Spotify;
- «Me gusta».

Pasos:

1. En el [panel de desarrollador de Spotify](https://developer.spotify.com/dashboard), crea una app (con el nombre y la descripción que quieras).
2. En **Redirect URIs** añade exactamente `http://127.0.0.1:8888/callback` y marca **Web API**.
3. Copia el **Client ID** y pégalo en la ventana («Conectar…» junto a Spotify), o ejecuta `ipodkit spotify-login <CLIENT_ID>`.

iPodKit pide estos permisos: `playlist-read-private`, `playlist-read-collaborative`, `user-top-read`, `user-read-recently-played` y `user-library-modify`. No usa secreto de cliente: el inicio de sesión es OAuth con PKCE. Si conectaste con una versión anterior y falta algún permiso, la ventana muestra «Reconectar». Al reconectar se reutiliza el Client ID guardado.

### Permisos de macOS

La primera vez, macOS te pide tres permisos:

| Permiso | Para qué | Cuándo |
|---|---|---|
| **Volúmenes extraíbles** | Leer el registro de escuchas del iPod. | La primera vez que se lee el iPod. |
| **Automatización → Música** | Crear y actualizar playlists y guardar letras en Música. | La primera vez que se actualizan las playlists. |
| **Notificaciones** | Avisos con el icono de iPodKit. Con la firma *ad hoc* por defecto, macOS suele rechazarlos sin preguntar y los avisos llegan sin icono. | Al abrir la ventana. |

Puedes revisarlos en **Ajustes del Sistema → Privacidad y seguridad** y en **Ajustes del Sistema → Notificaciones**. La primera vez, abre la app con el iPod conectado para contestar los avisos con calma: el agente no puede esperar indefinidamente a que respondas.

### Opciones de `config.json`

La ventana cubre casi todo. Algunas opciones solo se cambian a mano en `~/Library/Application Support/ipodkit/config.json`. Edítalo con la ventana cerrada.

| Clave | Por defecto | Qué es |
|---|---|---|
| `singles_playlist` | `Singles` | Nombre de esa playlist en Música. |
| `singles_group` | `false` | Pone los singles en un único álbum (ver abajo). |
| `singles_catalog` | `true` | Consulta en Spotify o iTunes cuántas pistas tiene un álbum si Música no lo sabe. El total que pongas en Música manda. |
| `top_playlist` | `En bucle` | Nombre de la playlist «En bucle». |
| `top_size` | `30` | Número de canciones de «En bucle». |
| `top_days` | `30` | Días de escuchas del iPod que cuentan para «En bucle». |

Los interruptores de la ventana se guardan en `top_enabled`, `redisc_enabled`, `recent_enabled`, `unplayed_enabled`, `singles_enabled`, `singles_group`, `lyrics_enabled`, `love_enabled` y `love_spotify`.

**Agrupar los Singles** (desactivado por defecto) cambia en Música el álbum y el artista del álbum de los singles al nombre de la playlist, y borra su número de pista y de disco. Música escribe esos cambios en los archivos. Las etiquetas originales se guardan y se recuperan cuando vuelve su álbum o al desactivarlo; a Last.fm y a LRCLIB se les sigue enviando el álbum original.

## Uso

### La ventana

Abre **iPodKit.app**. Al abrirse actualiza todo una vez y, mientras está abierta, detecta al momento cuándo conectas o expulsas el iPod. Al cerrarla, la app se cierra del todo.

- **Conexiones**: el estado del iPod, Last.fm y Spotify, con los botones «Conectar», «Conectar…» o «Reconectar». Debajo están el interruptor de **«Me encanta»**, la casilla **«También «Me gusta» en Spotify»** y el aviso de los 14 días cuando toca.
- **Últimas escuchas**: lo último que se ha enviado a Last.fm, lo que está en cola y lo que no se envió (y por qué).
- **Playlists automáticas**: los interruptores de «En bucle», «Redescubre», «Recién añadidas», «Sin escuchar», «Singles» y «Letras». Si desactivas una, su playlist se borra de Música en la siguiente actualización. Las canciones se quedan.
- **Playlists de Spotify**: marca las que quieras en el iPod. Puedes pegar varios enlaces a la vez. Si desmarcas una, la playlist sale de Música y las canciones se quedan.
- **«Actualizar ahora»** (⌘R): lo hace todo en el momento, con o sin iPod.

Si Música está cerrada, iPodKit la abre oculta y la vuelve a cerrar al terminar.

### Automático

Con el agente instalado no tienes que abrir nada. Al conectar el iPod:

1. se leen las escuchas y se envían a Last.fm;
2. se pasan las valoraciones a «Me encanta»;
3. se actualizan las playlists y las letras en Música;
4. recibes una notificación con el resumen, si ha habido cambios.

Después, sincroniza el iPod desde Finder para llevarte las playlists y las letras.

### Línea de comandos

```text
ipodkit ui                          abre la ventana (también al abrir iPodKit.app)
ipodkit status                      estado: iPod, Last.fm, Spotify, cola pendiente
ipodkit run                         todo: scrobble + playlists + Singles
ipodkit sync [--dry-run]            solo playlists marcadas y Singles
ipodkit add <url>…                  añade playlists de Spotify a la lista (marcadas)
ipodkit remove <url|id>             las quita de la lista (y de Música al sincronizar)
ipodkit list                        playlists de Spotify configuradas
ipodkit top [--dry-run]             solo «En bucle»: lo que más escuchas (Spotify + iPod)
ipodkit lyrics [--all]              añade letras (playlists del iPod; --all: toda la biblioteca)
ipodkit love                        valoraciones de 4–5 ★ del iPod → «Me encanta» en Last.fm
ipodkit scrobble [--dry-run]        envía a Last.fm lo escuchado en el iPod
ipodkit lastfm-setup <KEY> <SECRET> guarda tu API key y tu secreto de Last.fm en el Llavero
ipodkit lastfm-login                conecta tu cuenta de Last.fm (una vez)
ipodkit spotify-login <CLIENT_ID>   opcional: Web API (privadas; pide Premium)
ipodkit install | uninstall         agente: todo automático al conectar el iPod
```

Otros comandos útiles:

```text
ipodkit import <url>… | --all     como add, y además actualiza Música en el momento
ipodkit playlists                   lista las playlists de tu cuenta de Spotify (con Web API)
ipodkit notify-test [texto]         envía una notificación de prueba
```

`--dry-run` (o `-n`) muestra lo que haría sin enviar nada a Last.fm ni cambiar tus playlists. Como mucho, puede abrir Música oculta un momento.

> [!TIP]
> Si escribes el secreto en la terminal con `lastfm-setup`, se queda en el historial de la shell. Si prefieres evitarlo, usa el diálogo de la ventana.

## Cómo funciona

- **El iPod solo se lee.** Al conectarlo, sus ficheros de base de datos se copian a `~/Library/Application Support/ipodkit/snapshot/` y se trabaja con la copia.
- **El iPod no guarda cada escucha.** Solo guarda cuántas veces has puesto cada canción y cuándo fue la última. Si una canción se escuchó varias veces, las escuchas anteriores se colocan hacia atrás en el tiempo según su duración.
- **Nada se envía dos veces.** Un registro local recuerda lo que ya se ha enviado, también después de sincronizar con Finder.
- **Música se controla con JavaScript for Automation** (`osascript`). Las canciones de Spotify se emparejan con las de tu biblioteca por título (normalizado), artista y duración.
- **Las claves y las sesiones solo se guardan en el Llavero de macOS**, en el servicio `ipodkit`. Los ficheros JSON del directorio de datos no contienen secretos.

Los detalles (módulos, flujo del agente, ficheros de datos y decisiones de diseño) están en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Privacidad

iPodKit no tiene servidor propio ni telemetría. Solo habla con estos servicios, y solo para lo que necesita:

| Servicio | Qué se envía | Cuándo |
|---|---|---|
| **Last.fm** (`ws.audioscrobbler.com`) | Artista, título, álbum, hora y duración de cada escucha. Artista y título de las canciones que se marcan o desmarcan como «Me encanta». | Al enviar escuchas y valoraciones. |
| **Spotify** (`open.spotify.com`, `api.spotify.com`, `accounts.spotify.com`) | El identificador de las playlists que añades. Con la Web API conectada, también se leen tus playlists, tus más escuchadas y tus escuchas recientes. Si activas «Me gusta», se busca cada canción por título y artista y se pide guardarla. | Al actualizar las playlists, «En bucle» y «Me gusta». |
| **Servidor de imágenes de Spotify** | Se descargan las portadas de tus playlists, que se guardan en pequeño en `covers/`. | Al actualizar la lista de playlists. |
| **LRCLIB** (`lrclib.net`) | Artista, título, álbum y duración de las canciones sin letra. | Al buscar letras. |
| **Spotify** y, si no lo encuentra o no está conectado, **iTunes** (`itunes.apple.com`) | Artista y nombre de los álbumes de los que tienes varias canciones y cuyas etiquetas no dicen cuántas pistas tienen. Se desactiva con `singles_catalog`. | Al actualizar los Singles; cada álbum, una vez. |

Nada más sale de tu Mac: tu biblioteca, tus valoraciones y tus ficheros se quedan en local. Durante el inicio de sesión de Spotify, iPodKit abre un pequeño servidor en `127.0.0.1:8888` para recibir la respuesta de Spotify. Solo se puede acceder a él desde tu Mac y se cierra al terminar.

La API key, el secreto y las sesiones se guardan **solo en el Llavero**. El directorio de datos (`~/Library/Application Support/ipodkit/`) sí contiene títulos de canciones y tu historial reciente: tenlo en cuenta si compartes registros al informar de un error.

## Limitaciones conocidas

- **Solo se ha probado con un iPod nano de 5.ª generación**, en un único Mac con Apple Silicon.
- **El iPod solo guarda cuántas veces has puesto cada canción y la hora de la última vez.** Las horas de las escuchas anteriores son una estimación: se colocan hacia atrás según la duración de la canción.
- **Sincronizar con Finder pone a cero los contadores del iPod.** Si Finder sincroniza antes de que iPodKit lea el iPod, solo se puede recuperar la última escucha de cada canción. Conecta el iPod y deja que iPodKit termine antes de sincronizar.
- **Last.fm no admite escuchas de hace más de 14 días.** Conecta el iPod al menos cada dos semanas.
- **Last.fm no admite canciones de menos de 30 segundos**, así que esas no se envían.
- **«En bucle» usa Spotify y no Last.fm.** Los métodos de lectura de Last.fm (`user.getTopTracks` y similares) devuelven el error 33 si el dueño de la API key no tiene Last.fm Pro. Sin Spotify conectado, «En bucle» se hace solo con las escuchas del iPod.
- **La vía pública de Spotify solo devuelve las 100 primeras canciones** de cada playlist y no ve las privadas.
- **El emparejamiento con tu biblioteca es aproximado** (por título, artista y duración). Puede fallar con versiones, remezclas o metadatos muy distintos.
- **La interfaz solo está en español.**

## Preguntas frecuentes y problemas

<details>
<summary><b>macOS me vuelve a pedir permiso para leer el iPod después de recompilar.</b></summary>

Es normal. La app se firma *ad hoc* y cada compilación tiene una firma distinta, así que macOS la trata como una app nueva. Abre iPodKit.app con el iPod conectado y pulsa «Permitir». Si un aviso de permiso se queda sin responder, el agente se rinde a los 90 segundos y la ventana te indica que pulses «Permitir» y luego «Actualizar ahora».
</details>

<details>
<summary><b>Las notificaciones salen sin el icono de iPodKit.</b></summary>

Con la firma *ad hoc* que usa `bundle.sh` por defecto, macOS rechaza las notificaciones nativas («Notifications are not allowed for this application»). En ese caso iPodKit las envía mediante `osascript`, que funciona igual pero sin el icono de la app.

Para tener el icono, la app tiene que estar firmada con un certificado de firma de código. Basta un Apple ID gratuito: añádelo en **Xcode → Ajustes → Cuentas** para obtener un certificado «Apple Development» y compila así:

```sh
IPODKIT_SIGN="Apple Development: Tu Nombre (XXXXXXXXXX)" ./bundle.sh
```

Con eso las notificaciones deberían salir con el icono, aunque esta vía todavía no se ha probado. Para comprobarlo, ejecuta `ipodkit notify-test`.
</details>

<details>
<summary><b>No pasa nada al conectar el iPod.</b></summary>

Comprueba el estado con `ipodkit status` y revisa `~/Library/Application Support/ipodkit/agent.log`. Las causas más habituales son:

- el agente no está instalado (instálalo con `ipodkit install`);
- falta el permiso de Volúmenes extraíbles;
- el iPod está enchufado pero no montado como disco.
</details>

<details>
<summary><b>Last.fm devuelve el error 9.</b></summary>

La sesión de Last.fm ha caducado o se ha revocado. Vuelve a conectar con «Conectar» en la ventana o con `ipodkit lastfm-login`. Mientras tanto, las escuchas siguen en cola.
</details>

<details>
<summary><b>¿Por qué «En bucle» no usa mi historial de Last.fm?</b></summary>

Porque leer el historial con la API de Last.fm (`user.getTopTracks` y similares) devuelve el error 33 si el dueño de la API key no tiene Last.fm Pro. Por eso iPodKit usa Spotify y las escuchas del iPod.
</details>

<details>
<summary><b>Spotify no me deja conectar la Web API.</b></summary>

Desde febrero de 2026, Spotify exige una cuenta **Premium** para usar apps en modo desarrollo. Sin Premium puedes seguir usando playlists públicas (las 100 primeras canciones de cada una).

Si el error es «puerto 8888 ocupado», cierra lo que esté usando ese puerto y vuelve a intentarlo. Comprueba también que la Redirect URI de tu app sea exactamente `http://127.0.0.1:8888/callback`.
</details>

<details>
<summary><b>La ventana dice «Solo iPod: reconecta Spotify».</b></summary>

Conectaste Spotify antes de que iPodKit pidiera permiso para leer tus escuchas. Pulsa «Reconectar» (reutiliza el Client ID guardado) o ejecuta `ipodkit spotify-login`.
</details>

<details>
<summary><b>Las letras van lentas o aparece «LRCLIB pide ir más despacio (429)».</b></summary>

LRCLIB limita el número de peticiones por minuto. iPodKit va despacio a propósito: si LRCLIB le pide parar, espera y lo vuelve a intentar. Cada actualización procesa unas pocas decenas de canciones, y lo que quede pendiente se busca en la siguiente. Si tienes prisa, `ipodkit lyrics` procesa más canciones de una vez.
</details>

<details>
<summary><b>Aparece el error «el registro de escuchas no cuadra con la base de datos».</b></summary>

El fichero de escuchas del iPod no corresponde a su base de datos actual. Sincroniza el iPod con Finder y vuelve a conectarlo.
</details>

<details>
<summary><b>No encuentra el comando <code>ipodkit</code>.</b></summary>

`bundle.sh` lo instala en `~/.local/bin`. Añade esa carpeta a tu `PATH`, por ejemplo con `export PATH="$HOME/.local/bin:$PATH"` en `~/.zshrc`.
</details>

<details>
<summary><b>¿Puede borrar mis canciones o estropear mis playlists?</b></summary>

No borra canciones de la biblioteca ni escribe en el iPod. Solo modifica las playlists que gestiona: las que crea a partir de Spotify, las automáticas y la de «Singles». Además, solo guarda letras en canciones que no tienen. La única etiqueta que cambia es la del álbum de los Singles, y solo si activas «Agrupar los Singles en un solo álbum».

Si ya tienes una playlist con el mismo nombre que una de Spotify, iPodKit no la toca y crea otra llamada «Nombre (Spotify)». La excepción es «Singles»: si ya existe una playlist normal con ese nombre, iPodKit la usa y la deja solo con las canciones que están sin su álbum (las demás salen de la playlist, no de la biblioteca).

Con `--dry-run` puedes ver qué haría antes de que lo haga.
</details>

## Desinstalar

```sh
ipodkit uninstall                         # quita el agente de launchd
rm -rf ~/Applications/iPodKit.app
rm -f ~/.local/bin/ipodkit
rm -rf ~/Library/Application\ Support/ipodkit
```

Después, borra las entradas del Llavero (servicio `ipodkit`). Tienes los pasos completos en [docs/INSTALL.md](docs/INSTALL.md#desinstalar). Las playlists que creó iPodKit siguen en Música: bórralas a mano si quieres.

## Hecho con IA

> [!IMPORTANT]
> **Este proyecto lo ha escrito una IA.** El código, la documentación, el script del icono y este README los ha escrito Claude, el modelo de Anthropic, con [Claude Code](https://claude.com/claude-code). El dueño del repositorio lo ha dirigido y probado en su propio Mac y su propio iPod.
>
> Por eso puede tener errores o suposiciones equivocadas. Nadie lo ha auditado de forma independiente y solo se ha probado en una configuración. Revísalo antes de confiarle tus datos.
>
> Todos los detalles: **[docs/AI.md](docs/AI.md)**.

## Aviso legal

iPodKit es un proyecto independiente. No está afiliado a Apple, Spotify ni Last.fm, ni cuenta con su patrocinio o respaldo. iPod, iPod nano, Apple Music, Finder y macOS son marcas de Apple Inc. Spotify es una marca de Spotify AB. Last.fm es una marca de Last.fm Ltd. Las demás marcas pertenecen a sus respectivos dueños y se mencionan solo para describir el proyecto.

Al usar las API de Last.fm y Spotify aceptas sus condiciones de uso. Las usas con tus propias claves y bajo tu responsabilidad.

## Licencia

[MIT](LICENSE).

## Créditos

- [LRCLIB](https://lrclib.net): base de datos de letras abierta y gratuita.
- [objc2](https://github.com/madsmtm/objc2): enlaces de Rust con AppKit, Foundation y UserNotifications.
- [API de Last.fm](https://www.last.fm/api) y [Web API de Spotify](https://developer.spotify.com/documentation/web-api).
- Las bibliotecas de Rust [ureq](https://github.com/algesten/ureq), [serde_json](https://github.com/serde-rs/json), [rusqlite](https://github.com/rusqlite/rusqlite) y [flate2](https://github.com/rust-lang/flate2-rs), entre otras (ver `Cargo.toml`).

¿Quieres contribuir? Lee [CONTRIBUTING.md](CONTRIBUTING.md).
