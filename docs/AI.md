# Hecho con IA

iPodKit se ha hecho con inteligencia artificial. Este documento explica cómo, qué implica y qué conviene que tengas en cuenta antes de usarlo.

## Quién ha escrito qué

- **El código** (todo lo que hay en `src/`), **el script de empaquetado** (`bundle.sh`), **el script que dibuja el icono** (`assets/make_icon.swift`), **la documentación** (este archivo, el README y el resto de `docs/`) y los ficheros de apoyo del repositorio los ha escrito **Claude**, el modelo de IA de [Anthropic](https://www.anthropic.com), a través de [Claude Code](https://claude.com/claude-code).
- **El dueño del repositorio** ha dirigido el trabajo: decidió qué tenía que hacer la app, revisó los resultados, pidió cambios y lo probó en su propio Mac con su propio iPod, su biblioteca de Música y sus cuentas de Last.fm y Spotify.

No es un proyecto escrito a mano con alguna sugerencia de IA: la mayor parte del texto y del código sale del modelo, y una persona lo ha guiado y comprobado.

## Qué implica

Conviene que lo sepas antes de confiarle tus datos:

- **Puede tener errores o suposiciones equivocadas.** Los modelos de lenguaje escriben código que parece correcto y casi siempre lo es, pero pueden equivocarse en detalles, sobre todo con formatos poco documentados como la base de datos del iPod.
- **Nadie lo ha auditado de forma independiente.** Ninguna persona ajena al proyecto ha revisado el código en busca de fallos o problemas de seguridad.
- **Solo se ha probado en una configuración:** un iPod nano de 5.ª generación y un Mac con Apple Silicon, con una biblioteca y unas cuentas concretas. Con otro modelo de iPod, otra versión de macOS u otra forma de organizar la música, puede comportarse de otra manera.
- **Revísalo antes de usarlo con tus datos.** El código es corto (unas 5.000 líneas de Rust) y está comentado en español. Las opciones `--dry-run` te dejan ver qué haría sin hacerlo.

## Qué está pensado para no hacer daño

El diseño limita lo que puede salir mal. Según el código, iPodKit:

- **nunca escribe en el iPod**: copia sus ficheros a tu Mac y trabaja con la copia;
- **nunca borra canciones de tu biblioteca de Música**;
- **solo modifica las playlists que gestiona**: las que crea a partir de Spotify, las automáticas («En bucle», «Redescubre», «Recién añadidas», «Sin escuchar») y la de Singles. Si ya tienes una playlist con el nombre de una de Spotify, crea otra llamada «Nombre (Spotify)». La excepción es Singles: si ya existe una playlist normal con ese nombre, la usa y saca de ella lo que no sea un single;
- **solo cambia etiquetas si activas «Agrupar los Singles»** (álbum, artista del álbum y números de pista y disco de los singles), y guarda las originales para devolverlas;
- **solo escribe letras en canciones que no tienen**, y nunca sobrescribe una que ya exista;
- **solo quita «Me encanta» en Last.fm a las canciones que marcó él**, y nunca deshace los «Me gusta» de Spotify;
- **guarda tus claves y sesiones solo en el Llavero de macOS**.

Aun así, haz copia de seguridad de tu biblioteca de Música, como harías con cualquier programa que la modifique.

## Responsabilidad

El dueño del repositorio es el responsable de lo que se publica aquí: decidió publicarlo, lo mantiene y responde a los issues. La IA es una herramienta. El software se ofrece «tal cual», sin garantías, según la [licencia MIT](../LICENSE).

## Licencia y código generado por IA

El proyecto se publica con licencia MIT. Ten en cuenta que **la situación legal del código generado por IA todavía no está clara en algunos países**, por ejemplo en cuanto a si puede tener derechos de autor y quién sería su titular. Si eso te importa para tu caso (por ejemplo, para reutilizar partes en un proyecto comercial), consúltalo con alguien que sepa de propiedad intelectual en tu país.

## Cómo se ve en el historial

Los commits hechos con Claude Code llevan la línea final:

```text
Co-Authored-By: Claude <noreply@anthropic.com>
```

con el nombre del modelo concreto que se usó. Así puedes ver en `git log` qué cambios se hicieron con IA.

## Contribuir

Las contribuciones son bienvenidas, estén hechas a mano o con ayuda de IA. Si usas una IA, dilo en el pull request y revisa y prueba el resultado tú mismo antes de enviarlo. Más detalles en [CONTRIBUTING.md](../CONTRIBUTING.md).

Si encuentras un error, sobre todo uno que pueda afectar a tus datos, [abre un issue](https://github.com/tronarite/ipodkit/issues). Si es un problema de seguridad, sigue las instrucciones de [SECURITY.md](../SECURITY.md) en lugar de abrir un issue público.
