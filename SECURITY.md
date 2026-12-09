# Seguridad

## Versiones con soporte

Solo se corrigen fallos en la última versión publicada.

| Versión | Soporte |
| ------- | ------- |
| 0.4.x   | sí      |
| < 0.4   | no      |

## Dónde se guardan los secretos

ipodkit **no incluye ninguna clave ni token** en el código. Cada usuario usa los suyos:

- La API key y el secreto de Last.fm (`ipodkit lastfm-setup`), la sesión de Last.fm
  (`ipodkit lastfm-login`), el Client ID de Spotify y el refresh token de Spotify
  (`ipodkit spotify-login`) se guardan **solo en el Llavero de macOS**, servicio `ipodkit`.
- Nada de eso se escribe en `~/Library/Application Support/ipodkit`, en archivos de
  configuración ni en los registros.
- Para borrarlos: abre *Acceso a Llaveros* y elimina las entradas del servicio `ipodkit`,
  o usa `security delete-generic-password -s ipodkit -a <cuenta>`.

ipodkit **nunca escribe en el iPod**: copia los archivos que necesita a
`~/Library/Application Support/ipodkit/snapshot` y trabaja con la copia.

### Limitaciones conocidas

- Para guardar un secreto en el Llavero, ipodkit usa `/usr/bin/security -i` y le pasa la
  orden por la entrada estándar, no como argumento, así que no aparece en la lista de
  procesos (`ps`). Leerlo usa `security find-generic-password -w`, que lo devuelve por su
  salida estándar a ipodkit.
- El inicio de sesión de Spotify usa un servidor local temporal en
  `http://127.0.0.1:8888/callback` (flujo PKCE, sin secreto de cliente).

## Cómo informar de una vulnerabilidad

**No abras un issue público** para problemas de seguridad.

1. Usa el informe privado de vulnerabilidades de GitHub:
   <https://github.com/tronarite/ipodkit/security/advisories/new>
   (pestaña *Security* → *Report a vulnerability*).
2. Si no puedes usarlo, abre un issue **sin detalles** pidiendo un canal privado de contacto.

Incluye, si puedes: versión de ipodkit, versión de macOS, pasos para reproducirlo e impacto.
No incluyas tus claves, tokens ni datos personales.

Es un proyecto personal mantenido en el tiempo libre: intentaré responder en unos días,
pero no hay plazos garantizados.

## Aviso

Este proyecto se ha escrito en gran parte con ayuda de IA (Claude, de Anthropic) y
**no ha pasado ninguna auditoría de seguridad**. Revisa el código antes de usarlo y
úsalo bajo tu responsabilidad (consulta la [licencia](LICENSE)).
