# Instalación y configuración

Esta guía explica paso a paso cómo compilar, instalar, configurar y desinstalar iPodKit. Si solo quieres la versión corta, mira el [README](../README.md#instalación-rápida).

- [1. Lo que necesitas](#1-lo-que-necesitas)
- [2. Compilar e instalar](#2-compilar-e-instalar)
- [3. Primer arranque y permisos](#3-primer-arranque-y-permisos)
- [4. Last.fm](#4-lastfm)
- [5. Spotify (opcional)](#5-spotify-opcional)
- [6. Playlists y Singles](#6-playlists-y-singles)
- [7. Comprobar que todo funciona](#7-comprobar-que-todo-funciona)
- [8. Actualizar a una versión nueva](#8-actualizar-a-una-versión-nueva)
- [Desinstalar](#desinstalar)

## 1. Lo que necesitas

- Un Mac con Apple Silicon y macOS 13 o posterior.
- Un iPod nano de 5.ª generación (es el único modelo probado) que sincronizas con Finder.
- La app Música con tus canciones como archivos locales.
- [Homebrew](https://brew.sh).
- Las herramientas de línea de comandos de Xcode (`xcode-select --install`).
- Una cuenta de Last.fm.
- Opcional: una cuenta de Spotify. Para conectar la Web API hace falta Premium (ver [Spotify](#5-spotify-opcional)).

## 2. Compilar e instalar

Instala Rust con Homebrew. iPodKit necesita Rust 1.82 o posterior:

```sh
brew install rustup
rustup default stable          # si aún no tienes una toolchain
```

Clona el repositorio y ejecuta el script de empaquetado:

```sh
git clone https://github.com/tronarite/ipodkit.git
cd ipodkit
./bundle.sh
```

`bundle.sh` hace esto:

1. Añade el `rustup` de Homebrew al `PATH` y compila con `cargo build --release`.
2. Genera el icono a partir de `assets/icon_1024.png`. Si esa imagen no existe, la dibuja primero con `assets/make_icon.swift`.
3. Monta `iPodKit.app` con su `Info.plist` y la firma. Por defecto usa una firma *ad hoc* (`codesign --sign -`), que no necesita cuenta de desarrollador de Apple. Con la variable `IPODKIT_SIGN` puedes firmarla con un certificado (ver [abajo](#firmar-con-un-certificado-opcional)).
4. Sustituye `~/Applications/iPodKit.app` por la nueva versión y la registra en Launch Services (necesario para que las notificaciones lleven su icono cuando la app está firmada con un certificado).
5. Crea el enlace `~/.local/bin/ipodkit`, que apunta al ejecutable de dentro de la app.
6. Ejecuta `ipodkit install`, que registra el agente de launchd `com.ipodkit.agent`.

### Firmar con un certificado (opcional)

Por defecto, la app lleva una firma *ad hoc*. Con esa firma, macOS no deja a iPodKit enviar notificaciones nativas («Notifications are not allowed for this application»). iPodKit las envía entonces mediante `osascript`: llegan igual, pero sin el icono de la app.

Para tener notificaciones con el icono, firma la app con un certificado de firma de código:

1. Abre **Xcode → Ajustes → Cuentas** y añade tu Apple ID. Con una cuenta gratuita basta: Xcode crea un certificado «Apple Development».
2. Busca el nombre exacto del certificado:

   ```sh
   security find-identity -v -p codesigning
   ```

3. Compila con ese nombre en `IPODKIT_SIGN`:

   ```sh
   IPODKIT_SIGN="Apple Development: Tu Nombre (XXXXXXXXXX)" ./bundle.sh
   ```

Así las notificaciones deberían llevar el icono, aunque esta vía todavía no se ha probado. Puedes comprobarlo con `ipodkit notify-test`. Si la pruebas, cuéntanos en un issue si funciona.

### El `PATH`

Si `~/.local/bin` no está en tu `PATH`, añádelo:

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

### El agente de launchd

`ipodkit install` crea `~/Library/LaunchAgents/com.ipodkit.agent.plist`. El agente ejecuta `ipodkit auto`:

- cada vez que se monta un disco;
- cada 6 horas;
- al iniciar sesión.

Se ejecuta con prioridad baja de CPU y disco, y su salida va a `~/Library/Application Support/ipodkit/agent.log`. Si el disco montado no es el iPod, termina en milisegundos. Si lleva 10 días o más sin ver el iPod, envía el aviso de los 14 días (como mucho una vez al día).

Para quitar solo el agente: `ipodkit uninstall`. Para volver a ponerlo: `ipodkit install`.

## 3. Primer arranque y permisos

Conecta el iPod y abre `~/Applications/iPodKit.app`. La primera vez, macOS te pide tres permisos:

1. **Notificaciones.** iPodKit las pide al abrir la ventana. Con la firma *ad hoc* por defecto, macOS suele rechazarlas sin preguntar, y los avisos llegan igualmente pero sin el icono de la app (ver [Firmar con un certificado](#firmar-con-un-certificado-opcional)). Con un certificado, macOS debería preguntarte; si dices que no, iPodKit funciona igual, solo que sin avisos.
2. **Volúmenes extraíbles.** Aparece cuando iPodKit intenta leer el iPod: «iPodKit quiere acceder a archivos de un volumen extraíble». Pulsa «Permitir». Sin este permiso no se pueden leer las escuchas.
3. **Automatización de Música.** Aparece la primera vez que iPodKit crea o actualiza una playlist: «iPodKit quiere controlar Música». Pulsa «Permitir».

Puedes revisarlos y cambiarlos en **Ajustes del Sistema → Privacidad y seguridad** (apartados «Archivos y carpetas» y «Automatización») y en **Ajustes del Sistema → Notificaciones**.

> [!NOTE]
> Cada vez que recompilas, la firma *ad hoc* cambia y macOS vuelve a pedir el permiso de Volúmenes extraíbles. Abre la app con el iPod conectado para contestar el aviso. Si nadie lo contesta, el agente se rinde a los 90 segundos para no quedarse colgado.

## 4. Last.fm

iPodKit no incluye claves de API. Cada persona usa las suyas.

### 4.1. Crea tu cuenta de API

1. Inicia sesión en Last.fm y entra en [last.fm/api/account/create](https://www.last.fm/api/account/create).
2. Rellena el nombre y la descripción de la aplicación con lo que quieras. El callback puede quedar vacío.
3. Copia la **API key** y el **Shared secret** (dos cadenas de 32 caracteres).

### 4.2. Guarda las claves

Desde la ventana, pulsa **«Conectar»** junto a Last.fm. Si faltan las claves, aparece un diálogo para pegarlas; el botón «Abrir Last.fm» lleva a la página de creación.

O desde la terminal:

```sh
ipodkit lastfm-setup <API_KEY> <SECRET>
```

Las dos se guardan en el Llavero (servicio `ipodkit`, cuentas `lastfm_api_key` y `lastfm_secret`). Si usas la terminal, ten en cuenta que el secreto se queda en el historial de la shell. Si prefieres evitarlo, usa el diálogo de la ventana.

### 4.3. Conecta tu cuenta

Después de guardar las claves, la ventana sigue sola. Desde la terminal:

```sh
ipodkit lastfm-login
```

Se abre Last.fm en el navegador. Pulsa «Permitir acceso». iPodKit espera unos minutos a que lo hagas y guarda la sesión en el Llavero (cuenta `lastfm_session`). Solo hace falta una vez, salvo que revoques el acceso o la sesión caduque (error 9).

## 5. Spotify (opcional)

### Sin cuenta de desarrollador

Pega en la ventana enlaces de playlists **públicas** (`https://open.spotify.com/playlist/…`) o usa `ipodkit add <url>`. iPodKit lee la página pública de inserción de Spotify. Esta vía tiene dos límites:

- solo ve las **100 primeras canciones** de cada playlist;
- no ve las playlists privadas.

### Con la Web API

Desde febrero de 2026, Spotify exige **Premium** para usar apps en modo desarrollo.

1. Entra en el [panel de desarrollador de Spotify](https://developer.spotify.com/dashboard) y crea una app (con el nombre y la descripción que quieras).
2. En **Redirect URIs** añade exactamente:

   ```text
   http://127.0.0.1:8888/callback
   ```

3. Marca **Web API**, guarda y copia el **Client ID**.
4. En la ventana, pulsa **«Conectar…»** junto a Spotify y pega el Client ID. Desde la terminal:

   ```sh
   ipodkit spotify-login <CLIENT_ID>
   ```

5. Acepta el acceso en la página de Spotify que se abre.

El inicio de sesión usa OAuth con PKCE: no necesitas el secreto de cliente. Mientras dura, iPodKit escucha en `127.0.0.1:8888` para recibir la respuesta, así que ese puerto tiene que estar libre.

Permisos que se piden y para qué:

| Permiso | Para qué |
|---|---|
| `playlist-read-private`, `playlist-read-collaborative` | Leer tus playlists privadas y colaborativas. |
| `user-top-read`, `user-read-recently-played` | «En bucle»: tus más escuchadas y tus escuchas recientes. |
| `user-library-modify` | «También «Me gusta» en Spotify». |

En el Llavero se guardan el Client ID, el refresh token y los permisos concedidos (cuentas `spotify_client_id`, `spotify_refresh` y `spotify_scope`).

Si conectaste con una versión que pedía menos permisos, la ventana muestra «falta un permiso» y el botón **«Reconectar»**. Al reconectar se reutiliza el Client ID guardado, y `ipodkit spotify-login` sin argumentos hace lo mismo.

## 6. Playlists y Singles

- **Playlists de Spotify**: con la Web API conectada, la ventana muestra todas tus playlists sin marcar. Marca las que quieras en el iPod. Las playlists pegadas a mano aparecen ya marcadas.
- **Playlists automáticas**: «En bucle», «Redescubre», «Recién añadidas» y «Sin escuchar» vienen activadas. Desactiva las que no quieras.
> [!WARNING]
> **Crea la carpeta de Singles o desactiva «Singles» en la ventana.** «Singles» viene activada; si su carpeta no existe, iPodKit lo avisa («Singles: falta la carpeta») y sigue con las playlists de Spotify, las automáticas y las letras. Basta con crearla vacía: `mkdir -p ~/Music/Singles`.

- **Singles**: crea la carpeta `~/Music/Singles` (o la que indiques en `singles_dir` dentro de `config.json`) y mete ahí archivos de audio (`mp3`, `m4a`, `aac`, `wav`, `aif`, `aiff` o `m4b`). iPodKit los añade a Música y a la playlist «Singles». Si borras un archivo de la carpeta, sale de la playlist. Los archivos ocultos y los modificados hace menos de un minuto se ignoran hasta la siguiente actualización.
- **Letras**: vienen activadas. Se buscan para las canciones de todas las playlists anteriores.

Para cambiar la carpeta de Singles, cierra la ventana y edita `~/Library/Application Support/ipodkit/config.json`:

```json
"singles_dir": "/Users/tu-usuario/Music/Singles"
```

## 7. Comprobar que todo funciona

```sh
ipodkit status
```

Muestra si el iPod está conectado y se puede leer, si Last.fm tiene claves y sesión, si Spotify está conectado y con permiso de escuchas, cuántas escuchas hay en cola, si el agente está instalado y el resultado de la última actualización.

Para ver qué se enviaría sin enviar nada:

```sh
ipodkit scrobble --dry-run
ipodkit sync --dry-run
```

Para probar las notificaciones:

```sh
ipodkit notify-test
```

Si algo falla, revisa `~/Library/Application Support/ipodkit/agent.log` (lo que hace el agente) y `ui-run.log` (la última actualización lanzada desde la ventana).

## 8. Actualizar a una versión nueva

```sh
cd ipodkit
git pull
./bundle.sh
```

`bundle.sh` sustituye la app entera en vez de sobrescribir el ejecutable. Sobrescribirlo en su sitio hace que macOS lo mate por no coincidir con la firma que tiene en caché. Después, abre la app con el iPod conectado para volver a dar el permiso de Volúmenes extraíbles. Tu configuración y tus datos se conservan.

## Desinstalar

1. Quita el agente de launchd:

   ```sh
   ipodkit uninstall
   ```

2. Borra la app y el enlace del comando:

   ```sh
   rm -rf ~/Applications/iPodKit.app
   rm -f ~/.local/bin/ipodkit
   ```

3. Borra los datos (configuración, registro de envíos, cola, copias del iPod y portadas):

   ```sh
   rm -rf ~/Library/Application\ Support/ipodkit
   ```

4. Borra los secretos del Llavero (servicio `ipodkit`). Si alguna cuenta no existe, `security` da un error que puedes ignorar:

   ```sh
   for a in lastfm_api_key lastfm_secret lastfm_session spotify_client_id spotify_refresh spotify_scope; do
     security delete-generic-password -s ipodkit -a "$a"
   done
   ```

   También puedes hacerlo desde **Acceso a Llaveros**: busca `ipodkit` y borra las entradas.

5. Opcional:
   - Revoca el acceso de iPodKit en la configuración de tu cuenta de Last.fm y de Spotify.
   - Borra la app de desarrollador de Spotify y la cuenta de API de Last.fm si ya no las vas a usar.
   - Las playlists que creó iPodKit siguen en Música. Bórralas a mano si quieres; las canciones no se tocan.
