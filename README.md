# Phone Deck

Panel de escritorio para un móvil Android viejo puesto en horizontal junto al PC. Basado en la idea de
[PhoneBox](https://github.com/ersinkoc/phonebox) (MIT), con un agente nuevo escrito en Rust.

**¿Quieres instalarlo?** Sigue la [guía de instalación](GUIA.md) paso a paso (Windows y Android).

## Estructura

- `agente/` — programa del PC (Rust). Un solo ejecutable, icono en la bandeja, sirve todo en `http://127.0.0.1:8765`.
- `entregas/` — ejecutables y capturas listos para probar.

## Probarlo en Windows (fase 0)

1. Descarga `entregas/phone-deck.exe` (en GitHub: abre el archivo y pulsa el botón de descarga).
2. Ábrelo. Windows avisará porque no está firmado: **Más información → Ejecutar de todas formas**.
3. Busca el icono azul junto al reloj (puede estar en la flechita **^**). Clic izquierdo: abre la página de estado.
   Clic derecho: menú con **Iniciar con Windows** y **Salir**.
4. En el Administrador de tareas (Ctrl + Mayús + Esc) busca «phone-deck» y apunta su memoria y CPU.

## Conectar el móvil por Wi-Fi (conexión principal)

1. Abre `phone-deck.exe` en el PC. La primera vez Windows pregunta si permites que use la red: marca **Redes privadas** y **Permitir**.
2. Clic en el icono → **Emparejar un móvil por Wi-Fi**. Salen dos códigos QR.
3. Con la cámara del móvil, escanea el **QR 1** y sigue los pasos para instalar el certificado del PC (una sola vez).
   Comprueba que el código de comprobación del móvil coincide con el del PC.
4. Escanea el **QR 2**: el panel se abre en Chrome, ya emparejado.
5. En Chrome, menú ⋮ → **Añadir a pantalla de inicio**, para abrirlo como una app a pantalla completa.

El móvil y el PC tienen que estar en el mismo Wi-Fi (no en la red de invitados). Conviene que el router le dé al PC
siempre la misma IP («reserva de IP» / «IP fija» en el router): si la IP del PC cambia, hay que volver a escanear el QR 2.

### Cómo va cifrado

- El PC crea una vez su propia autoridad de certificados, **limitada a direcciones privadas** (192.168.x, 10.x,
  172.16-31.x): aunque alguien robara su clave, no serviría para ninguna web de internet.
- Con ella firma en cada arranque un certificado para sus IPs de casa. Chrome lo acepta como una web segura (TLS 1.3).
- El panel está en `https://<IP del PC>:8767`. La «puerta de instalación» (`http://<IP>:8768`, solo el certificado) está
  cerrada salvo los 10 minutos siguientes a pulsar «Emparejar un móvil por Wi-Fi».
- Las dos rechazan conexiones que no vengan de una red privada. Nada queda expuesto a internet.

## Conectar por cable USB (opcional, apartado)

Necesita la **depuración USB** del móvil (no disponible si Family Link lo bloquea). Está desactivado: se activa en la
página del PC con «Usar también el cable USB».

### Probar el panel en el móvil por cable

**En el móvil (Xiaomi / HyperOS), una sola vez:**
1. Ajustes → **Sobre el teléfono** → toca 7 veces **Versión de HyperOS** hasta que diga que ya eres desarrollador.
2. Ajustes → **Ajustes adicionales** → **Opciones de desarrollador** → activa **Depuración USB** (acepta los avisos).
3. Ten **Chrome** instalado (el panel se abre en Chrome).

**En el PC:**
1. Abre `phone-deck.exe` (si ya estaba abierto, ciérralo antes con clic derecho en el icono → Salir).
2. Clic en el icono → en la sección **Móvil**, pulsa **Descargar adb (Google)** la primera vez.
3. Enchufa el móvil con el cable. En el móvil sale «¿Permitir depuración por USB?»: marca **Permitir siempre desde este ordenador** y acepta.
4. El panel se abre solo en el móvil, ya emparejado. Pon el móvil en horizontal.
5. Para tenerlo como una app: en Chrome, menú ⋮ → **Añadir a pantalla de inicio** (o el botón «Añadir» que sale en el panel).

Si el móvil no aparece en la página del PC, prueba otro cable (algunos solo cargan) o, en la notificación de USB del
móvil, elige **Transferencia de archivos**.

## Cómo funciona la conexión

- El agente vigila los móviles conectados pidiéndole al servidor de adb que le avise (`host:track-devices`), sin preguntar cada X segundos.
- Al enchufar: `adb reverse tcp:8765 tcp:8766`. En el móvil, `http://localhost:8765` llega a la **puerta del móvil**
  (127.0.0.1:8766 en el PC), separada de la página del PC (127.0.0.1:8765).
- La puerta del móvil solo sirve el panel. Los datos solo se dan a un móvil emparejado: una clave aleatoria en una
  cookie `HttpOnly` de Chrome (otras apps del móvil no pueden leerla). En el PC solo se guarda su huella SHA-256.
- Emparejar: el PC abre en el móvil un enlace con un código de un solo uso (2 minutos), o escribes en el móvil un
  código de 6 cifras que pides en la página del PC (5 minutos, máximo 5 intentos).
- El panel se reconecta solo; si el PC no responde al abrirlo, sale una página «Sin conexión» que vuelve sola al panel.

## Compilar

```sh
cd agente
cargo build --release                                  # Linux (para pruebas)
cargo build --release --target x86_64-pc-windows-gnu  # Windows (.exe), necesita mingw-w64
```

## Aspecto del panel (fase 2)

- Diseño tipo "cristal líquido": cada tarjeta enseña el fondo desenfocado que tiene detrás, con canto de luz y sombra.
  El desenfoque se hace **una sola vez** al cargar el fondo (no con `backdrop-filter` en cada fotograma), así que no gasta batería.
- El texto pasa a oscuro con fondos claros, y los colores de las gráficas y del anillo de la RAM salen del propio fondo.
- 6 fondos incluidos (Aurora, Atardecer, Océano, Bosque, Grafito, Pastel), hechos para este proyecto. Se eligen en la página
  del PC («Aspecto del panel») y el móvil cambia al momento.
- Reloj grande con la fecha y **el tiempo**: lo pide el móvil a [Open-Meteo](https://open-meteo.com) (gratis, sin cuentas) cada
  10-15 minutos, con la posición redondeada a 1-2 km. La ciudad se elige en el PC; sin ciudad, el móvil usa su ubicación.
- **Temperaturas** (si el equipo las da, sin permisos de administrador):
  - CPU/equipo: contador de Windows "Thermal Zone Information". En algunos equipos no existe o da un valor fijo: entonces no sale.
  - Gráfica NVIDIA: `nvml.dll` del propio driver, **solo mientras la gráfica ya está trabajando** (preguntarle con la gráfica
    dormida la despertaría y gastaría batería en un portátil).
- Fuente: [Inter](https://rsms.me/inter/) (licencia SIL OFL 1.1, ver `agente/web/fuentes/OFL.txt`), metida en el programa.

## Música y páginas (fase 3)

- El panel tiene **páginas que se pasan deslizando el dedo** (puntitos abajo): «Inicio» (reloj, música, CPU/GPU/RAM) y
  «Sistema» (gráficas). Recuerda en qué página lo dejaste.
- **Tarjeta de música**: carátula grande con el fondo de la tarjeta hecho de la propia carátula desenfocada, título, artista,
  app que suena, barra de la canción que se puede arrastrar, aleatorio, anterior, play/pausa, siguiente, repetir y volumen.
- Sale de los **controles multimedia de Windows** (los que aparecen al subir el volumen con el teclado): vale para Spotify,
  el navegador, el reproductor de Windows… sin cuentas. Cada botón solo se enciende si el reproductor lo permite (Spotify,
  por ejemplo, no deja cambiar aleatorio/repetir por aquí).
- El volumen es el **de la app que suena** (como en el mezclador de volumen de Windows): mover la barra con Spotify
  sonando solo cambia Spotify. Si no se encuentra el sonido de esa app, se usa el volumen general.
- La barra de la canción avanza sola en el móvil; para ir exacta, el panel calcula la diferencia de hora entre el móvil y el PC.
- Todo lo de la música va en un hilo aparte del agente, para que preguntarle a Windows nunca retrase los datos.
- En la página del PC también se elige el **color** (el del fondo o uno fijo) y el **cristal** (transparente, normal, esmerilado).
- Para probar en Linux: `PHONE_DECK_MUSICA_FALSA=1` pone un reproductor de mentira.

## Botones tipo Stream Deck (fase 4, parte 1)

- Página de botones en el móvil (entre «Inicio» y «Sistema»). Caben tantos como dé la pantalla (con 3 filas, 6 por fila en
  un móvil normal; con 2 filas, más grandes). Si hay más, se crean más páginas solas. Los huecos libres se ven como teclas vacías.
- Cada botón: icono de color grande (biblioteca de ~50 iconos propios en `agente/web/iconos.js`), nombre, se hunde al
  tocarlo, vibra, y destella al hacerse (o tiembla en rojo con el motivo si algo falla).
- Acciones: abrir programa/archivo/carpeta (o `ms-settings:`), abrir web, atajo de teclado, tecla multimedia, captura
  (recorte o pantalla completa), bloquear el PC, ejecutar una orden de cmd sin ventana.
- Se editan en la página del PC («Botones del panel»): nombre, icono, color, qué hace, «Probar en el PC», arrastrar para
  ordenar, borrar. Se guarda solo y el móvil cambia al momento.
- **Seguridad:** el móvil solo manda «he pulsado el botón X». Qué hace cada botón se guarda en el PC y solo se cambia desde
  la página del PC; al móvil ni siquiera le llega (solo nombre, icono y color).

## Discord y OBS (fase 4, parte 2)

Dos tipos de botón nuevos con **estado real**: el móvil los enciende según lo que pasa en el PC.

- **Discord** (micro y cascos): se ponen en rojo y con el dibujo tachado cuando están silenciados, también si lo
  cambias desde el propio Discord. El agente habla con la app de Discord del PC por su conexión local (RPC:
  `\\.\pipe\discord-ipc-0` en Windows, socket en Linux). Hace falta una «aplicación» propia gratuita en
  discord.com/developers (Client ID + Client Secret, y `http://localhost` en *Redirects*); los pasos están en la página
  del PC. El permiso se da una vez en Discord y la llave se guarda en el PC (se renueva sola). Lo único que sale a
  internet es el canje de esa llave con `discord.com/api/oauth2/token`. Nota: Discord deshace el silencio si el agente
  se cierra (lo hace así con todas las apps).
- **OBS** (grabar, emitir, pausar y escenas): obs-websocket 5 (viene dentro de OBS 28+), solo en `127.0.0.1:4455`,
  con contraseña. Grabar y Directo laten en rojo mientras están activos; la escena puesta lleva un anillo blanco.
- En la página del PC: tarjetas «Discord» y «OBS» con el estado, los pasos y «Añadir botones al panel».
- Los secretos (Client Secret, contraseña de OBS, llave de Discord) se quedan en `config.json` del PC: la página solo
  sabe si están puestos y al móvil solo llega `luz` (`discord:micro`, `obs:grabar`, `obs:escena:Nombre`…).
- Claves nuevas del protocolo: `discord` {estado, micro, cascos, mensaje} y `obs` {estado, grabando, pausado,
  emitiendo, escena, escenas}.

## Widget de Claude y plugins (fase 5)

- **Tarjetas de Inicio a elegir**: las tres pequeñas de la derecha se eligen en la página del PC (Aspecto del panel →
  Tarjetas de Inicio): CPU, GPU, RAM, uso de Claude o un plugin. De serie: CPU, GPU y Claude.
- **Uso de Claude**: % gastado del límite de 5 horas (barra naranja desde el 75 %, roja desde el 90 %), cuenta atrás
  hasta que se renueva y % de la semana. Se lee con la sesión del **Claude Code del PC** (`%USERPROFILE%\.claude\.credentials.json`,
  o `CLAUDE_CONFIG_DIR`): nada que configurar. Phone Deck solo lee esa llave (no la renueva) y pregunta a
  `api.anthropic.com/api/oauth/usage` cada 5 minutos mientras alguien mira el panel; al móvil solo llegan los porcentajes.
  Si la sesión ha caducado, la tarjeta pide abrir Claude Code un momento. Es la misma consulta que hace Claude Code en
  `/usage`; no es una API pública documentada, así que podría cambiar.
- **Plugins**: carpetas en `%APPDATA%\PhoneDeck\plugins\<nombre>\plugin.json` con `nombre`, `icono`, `comando` y `cada`
  (segundos, mínimo 5). El agente ejecuta el comando sin ventana (máx. 10 s) solo mientras miras el panel; si escribe JSON
  `{"valor","detalle","barra"}` se usan esos campos, si no la primera línea. Hay un `LEEME.txt` con un ejemplo. El móvil no
  puede añadir ni cambiar plugins.
- Claves nuevas del protocolo: `claude` {estado, plan, sesion{uso, renueva}, semana{uso, renueva}} y `plugins` {id: {nombre,
  icono, valor, detalle, barra, error}}; `apariencia.minis` (las tres tarjetas).

## Editor visual (fase 6)

En la página del PC, tarjeta **«Diseño de Inicio»**:

- La primera página del móvil se dibuja en una cuadrícula de 24×6 sobre tu fondo. **Arrastra** una tarjeta para moverla y tira de su **esquina** para cambiar su tamaño. Con **×** la quitas, y vuelve con su botón «+» de debajo. Si una tarjeta pisa a otra se pone roja y vuelve a su sitio.
- Tamaños mínimos: reloj 4×2, música 9×4, tarjetas pequeñas 4×2.
- **Página Sistema**: se puede quitar si no la usas.
- **Volver al diseño de serie** lo deja como venía.
- **Tu foto de fondo**: en «Fondo», «+ Subir tu foto». Se reduce sola (máx. 2400 px, JPG) y se guarda en `%APPDATA%\PhoneDeck\fondos`.
- **Copia de tu diseño**: «Descargar» guarda un `.json` con el aspecto y los botones (sin claves, contraseñas ni móviles emparejados); «Cargar» lo restaura. La foto propia no viaja en el archivo.

## Versión 1.0 (fase final)

- El `.exe` lleva su icono y su versión (se ven en el Explorador); la versión sale también arriba en la página del PC.
- «Iniciar con Windows» se arregla solo si mueves el `.exe` o lo cambias por uno nuevo: basta con abrirlo una vez.
- Guía para instalar y usar: [GUIA.md](GUIA.md).

## Fases 7–9: app fija, 3 pestañas y botones fáciles

- **App del móvil fija** (`docs/`, GitHub Pages): una PWA que busca el PC en las IP guardadas (`https://IP:8767/api/hola`,
  con CORS solo para ese origen) y abre el panel dentro de un iframe (`?l=1#t=clave`). Si no lo encuentra, pide el
  **número del PC**: la IP privada en cifras (`192.168.a.b` → 5 cifras, `172.16–31.x.y` → 7, `10.x.y.z` → 8),
  seguido del código de emparejamiento de 6 cifras al emparejar. Chrome pide el permiso de «red local».
- **Fuera de casa**: «Permitir en cualquier red» crea la regla del firewall (TCP 8767/8768, solo subred local) con
  permisos de administrador. El certificado vale para cualquier IP privada.
- **Panel**: 3 pestañas (Inicio · Botones · PC), batería del móvil, sin disco.
- **Botones**: galería con webs, apps instaladas (`Get-StartApps`, acción `app` → `shell:AppsFolder\<id>`), música,
  Discord, OBS y PC. Página del PC rediseñada por pestañas.
- Las notificaciones del móvil no se pueden leer desde una web, y las de Windows piden una app firmada: descartado.

## Versión 1.2: mezclador, salida de sonido y actualizaciones

- **Mezclador** (`mezcla.rs`, `mezcla_windows.rs`): sesiones de sonido de WASAPI agrupadas por programa, volumen y
  silencio (`ISimpleAudioVolume`), medidor (`IAudioMeterInformation`, ~10 veces/s solo mientras el panel avisa con
  `{"t":"ver"}`), icono del .exe a PNG 64×64 (servido solo a móviles emparejados) y salida por defecto
  (`IPolicyConfig`). Claves: `mezcla`, `niveles`, `salidas`.
- **Botón `salida`**: pasa a la siguiente salida de su lista (vacía: todas); el móvil enseña la actual.
- **Vibración**: `navigator.vibrate` en la app fija (Chrome no deja vibrar dentro de un iframe de otro origen).
- **Actualizaciones** (`actualizar.rs`): `entregas/version.json` (`version`, `sha256`, `notas`) +
  `entregas/phone-deck.exe` en `raw.githubusercontent.com`. Nunca a una versión más vieja. Al publicar una versión hay
  que subir el .exe **y** regenerar `version.json` con su SHA-256.

## Protocolo con el panel (WebSocket `/ws`)

- Al conectar: `{"t":"todo","d":{...estado completo...}}`
- Después, solo cuando algo cambia: `{"t":"cambio","d":{...solo las claves que cambiaron...}}`
- Claves: `cpu`, `ram`, `gpu`, `temp`, `red`, `disco`, `unidades`, `agente`, `usb`, `wifi`, `apariencia`, `musica`, `volumen`, `botones`.
- El panel manda `{"t":"tecla","id":"…"}` al pulsar un botón y recibe `{"t":"tecla","id","ok","error"}`.
- El panel manda órdenes de música: `{"t":"musica","a":"alternar"|"siguiente"|"anterior"|"posicion"|"aleatorio"|"repetir"|"volumen"|"silencio",...}`.
- Sin clientes conectados el agente no mide nada.

## Mediciones

En Windows (fase 0, con la lectura de GPU antigua): 24,7 MB según la propia página. Fase 1 en Linux con adb vigilando:
3,7 MB en reposo y 3,8 MB / 0,03 % de CPU con un panel conectado. Con el Wi-Fi cifrado (sin cable): 5,3 MB en reposo.
Fase 2 (con los fondos y la fuente dentro del programa): 6,2-6,5 MB con el panel conectado, 0,0 % de CPU; el .exe pesa 4,3 MB.
El panel del móvil va a 60 fotogramas por segundo y un cambio de fondo llega al móvil en ~50 ms.
Fase 3 (con música): 6,6-6,8 MB con el panel conectado, 0,0 % de CPU; el .exe pesa 4,4 MB.

### Fase 0 (Linux, 4 núcleos)

| Situación | RAM | CPU |
|---|---|---|
| Reposo, sin clientes | 3,1 MB | 0,000 % |
| Con 1 cliente recibiendo datos cada segundo | 3,3 MB | 0,07 % de un núcleo (0,02 % del PC) |
| Reposo de nuevo | 3,2 MB | 0,000 % |

En 60 s el cliente recibió 46 mensajes (3,8 KB en total): los segundos en los que no cambia nada no se envía nada.

## Créditos

Iconos de los botones: [Phosphor Icons](https://phosphoricons.com) (licencia MIT, © 2023 Phosphor Icons).
