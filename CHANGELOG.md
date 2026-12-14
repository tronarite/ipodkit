# Registro de cambios

Todos los cambios relevantes de este proyecto se documentan en este archivo.

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/)
y el proyecto usa [versionado semántico](https://semver.org/lang/es/).

## [Sin publicar]

## [0.6.0] - 2026-12-14

### Cambiado

- **Singles sin carpeta**: son las canciones que están sin su álbum en Música. Cuando vuelve el álbum, salen de la playlist y recuperan su etiqueta. La playlist «Singles» refleja solo esa regla: lo que se añada a mano sale en la siguiente actualización. Si un álbum no dice cuántas pistas tiene, se consulta en Spotify o en el catálogo de iTunes.

### Añadido

- Opción **«Agrupar los Singles en un solo álbum»**: en el iPod dejan de salir como álbumes de una canción. Se puede deshacer, y Last.fm sigue recibiendo el álbum original.

## [0.5.0] - 2026-12-09

### Añadido

- Instalador `iPodKit-0.5.0.dmg` en las versiones de GitHub. Al abrirse, la app instala sola el agente que la arranca al conectar el iPod.

### Cambiado

- Las playlists van en carpetas de Música: «iPodKit» para las automáticas y «Spotify» para las de Spotify. Las que ya existían se mueven solas.
- Dependencias: md-5 0.11, sha2 0.11 y rusqlite 0.43.

## [0.4.0] - 2026-12-09

### Añadido

- Playlist automática **«En bucle»**: las canciones que más escuchas últimamente,
  cruzando Spotify (más escuchadas y escuchas recientes) con las escuchas del iPod,
  solo con lo que ya tienes en Música.
- Playlist automática **«Redescubre»**: canciones que ponías bastante y llevas al menos un mes sin poner.
- Playlist automática **«Recién añadidas»**: lo último que ha entrado en tu biblioteca.
- Playlist automática **«Sin escuchar»**: lo que tienes y nunca has puesto, empezando por lo más nuevo.
- **Letras** desde [LRCLIB](https://lrclib.net) para las canciones de tus playlists que no
  tienen. Nunca se sobrescribe una letra existente.
- Las **valoraciones del iPod** se envían como «Me encanta» a Last.fm y, de forma opcional,
  como «Me gusta» a Spotify.
- **Aviso de los 14 días**: Last.fm ignora escuchas más antiguas, así que un agente de
  launchd revisa cada 6 h y avisa si hace demasiado que no conectas el iPod.
- **Notificaciones nativas** de macOS con el icono de la app.
- Comando `ipodkit lastfm-setup` para guardar tu propia API key y secreto de Last.fm en el Llavero.

### Cambiado

- Ventana **rediseñada en dos columnas**.

## 0.3.0

Versión anterior a la publicación del repositorio (sin fecha ni etiqueta).

### Añadido

- **Scrobbler iPod → Last.fm**: lee el registro de escuchas del iPod y las envía a Last.fm,
  sin escribir nunca en el iPod.
- **Playlists de Spotify a Música**: crea y mantiene en la app Música las playlists de Spotify
  que marques, con las canciones que ya tienes.
- Playlist **«Singles»** sincronizada con una carpeta local.
- **Ventana nativa** (AppKit) para gestionar playlists y opciones.
- **Agente de launchd** que se ejecuta al montar el iPod.

[Sin publicar]: https://github.com/tronarite/ipodkit/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/tronarite/ipodkit/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/tronarite/ipodkit/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/tronarite/ipodkit/releases/tag/v0.4.0
