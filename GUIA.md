# Phone Deck: guía de instalación

Sigue los pasos en orden. La parte del PC son 5 minutos y la del móvil otros 5. Todo se hace **una sola vez**.

Necesitas:
- Un PC con Windows 10 u 11.
- El móvil Android con **Chrome**.
- El PC y el móvil conectados a la **misma red** (el Wi-Fi de casa, o el punto de acceso del móvil).

---

## Parte 1 · En el PC (Windows)

### 1. Descarga el programa

1. Entra en el proyecto en GitHub, abre la carpeta **`entregas`** y pulsa en **`phone-deck.exe`**.
2. Pulsa el botón de descarga (la flecha ↓ de la derecha).
3. Si Chrome o Edge dice que «no se descarga habitualmente», pulsa **⋯ → Conservar → Conservar de todas formas**.

### 2. Ponlo en su sitio

1. Abre **Documentos** y crea una carpeta llamada **`Phone Deck`**.
2. Mueve ahí el `phone-deck.exe` que bajaste (desde Descargas).

> Así no lo borras sin querer al limpiar Descargas. Si algún día lo mueves, no pasa nada: ábrelo una vez desde su
> nuevo sitio y el arranque con Windows se arregla solo.

### 3. Ábrelo la primera vez

1. Haz doble clic en `phone-deck.exe`.
2. Windows avisa porque el programa no está firmado: pulsa **Más información → Ejecutar de todas formas**.
3. Si pregunta si permites que use la red, marca **Redes privadas** y pulsa **Permitir**.
   (Sin esto el móvil no podrá conectarse.)
4. No se abre ninguna ventana: aparece un **icono azul junto al reloj** (si no lo ves, está en la flechita **^**).

### 4. Que arranque solo con el PC

1. **Clic derecho** en el icono azul.
2. Marca **Iniciar con Windows**.

Desde ahora estará siempre listo al encender el PC. Gasta muy poco (unos 15 MB de memoria) y, mientras el móvil no
está conectado, casi no hace nada.

### 5. La página del PC

**Clic izquierdo** en el icono azul: se abre la página de Phone Deck en tu navegador. Ahí se cambia todo: botones,
fondo, diseño, Discord, OBS… Déjala abierta para la Parte 2.

---

## Parte 2 · En el móvil (Android)

### 1. Empareja el móvil

1. Abre la página del PC: sale directamente **Conectar el móvil**, con el QR ya puesto (se renueva solo).
2. **Solo la primera vez en un móvil nuevo**: abre «¿Es un móvil nuevo? Primero el certificado», escanea ese QR y sigue
   el paso 2. Si ese móvil ya tiene el certificado, sáltatelo.
3. Escanea el QR grande: se abre la app **Phone Deck** en Chrome **ya emparejada**. Pon el móvil en horizontal.
4. La primera vez Chrome pregunta si la página puede **buscar dispositivos en tu red local**: pulsa **Permitir**
   (es como encuentra tu PC).

### 2. Instala el certificado (solo la primera vez)

Sirve para que la conexión vaya cifrada. Solo vale para redes privadas (casa, el punto de acceso del móvil…), nunca
para internet.

1. Comprueba que el **código de comprobación** del móvil es el mismo que el del PC. Si no coincide, no sigas.
2. Pulsa **Descargar certificado** (si Chrome pregunta, **Descargar**).
3. Abre **Ajustes** del móvil y escribe **«certificado»** en el buscador de arriba. Entra en **Certificado de CA**.
   - En Xiaomi también está en: Ajustes › Contraseñas y seguridad › Privacidad › Cifrado y credenciales ›
     Instalar un certificado › Certificado de CA.
4. Android avisa de que «la red podría estar supervisada». Es normal: pulsa **Instalar de todos modos**, pon tu PIN
   o patrón y elige **`phone-deck.crt`** en Descargas.

### 3. Tenerlo como una app

1. Con el panel abierto (tras escanear el QR), en Chrome pulsa **⋮ → Añadir a pantalla de inicio → Instalar**.
2. Ya tienes el icono **Phone Deck**. Ábrelo siempre desde ahí: va a pantalla completa, en horizontal, enseña la
   batería del móvil y la pantalla no se apaga mientras está abierto.
3. Si lo usas en Chrome sin instalar, al salir y volver basta con **tocar en cualquier sitio** para que vuelva a
   pantalla completa.

### 4. En otra red (otro Wi-Fi, viaje, datos del móvil)

El panel se abre en la dirección de tu PC en esa red. **Si el router le da otra dirección al PC, no hace falta hacer
nada**: el móvil sale en «Sin conexión», busca tu PC en la red de casa y entra solo en unos segundos (solo con tu PC:
lo comprueba). Solo si cambias de casa o de router y no lo encuentra, abre la página del PC y vuelve
a escanear el QR.

- **Con los datos del móvil**: activa el **punto de acceso** del móvil, conecta el portátil a él y escanea el QR.
- La primera vez en una red que no es la de casa, Windows suele bloquear el panel. En la página del PC, pestaña
  **Móvil**, pulsa **Permitir en cualquier red** y acepta la ventana de Windows. Solo hace falta una vez.

### 5. Para que el móvil no lo cierre (Xiaomi)

HyperOS cierra las apps para ahorrar batería. Para que el panel aguante:

1. Mantén pulsado el icono **Phone Deck** → **Información de la app** (ⓘ).
2. **Ahorro de batería → Sin restricciones**.
3. Si el móvil va a estar siempre enchufado al lado del PC, en **Ajustes › Pantalla › Suspender** pon el tiempo más largo.

---

## Parte 3 · Conectar tus cosas (opcional, una sola vez)

Todo esto está en la página del PC, sección **«Discord, OBS y más»** del menú de la izquierda (tecla 5). Cada apartado trae sus pasos.

- **Discord** (botones de micro y cascos, con la luz roja cuando estás silenciado): unos 3 minutos. Creas tu propia
  «aplicación» en la web de Discord, pegas dos claves y pulsas **Autorizar**. Se queda guardado para siempre, también
  al actualizar.
- **OBS** (grabar, emitir, cambiar de escena): en OBS, **Herramientas → Ajustes del servidor WebSocket**, activas el
  servidor, copias la contraseña y la pegas.
- **Música**: no hay que hacer nada. Sale lo que suene en Spotify, el navegador, etc.

---

## Uso diario

- **Encender**: enciendes el PC (Phone Deck arranca solo) y abres la app en el móvil.
- **El móvil tiene 3 pestañas**: **Inicio** (hora y tiempo, CPU, RAM, la música y 6 botones que eliges tú),
  **Botones** (tus botones, tus carpetas y el mezclador de volumen) y **PC** (procesador, gráfica, memoria y red, con su gráfica).
- **Mezclador de volumen** (pestaña Botones): una barra por cada app que suena. Arrastra arriba o abajo para cambiar su
  volumen; toca su icono para silenciarla. Lo blanco fuerte que se mueve dentro es el sonido que está saliendo ahora. Arriba
  a la derecha está la salida de sonido (altavoces, cascos…): tócala para elegir otra.
- **Botón «Cambiar salida»**: en «Añadir botón → Música y volumen → Salida». En la página del PC eliges entre qué
  salidas cambia y les pones el nombre y el dibujo que quieras; el botón del móvil enseña la que suena.
- **Botones**: salen seguidos en el orden de la página del PC; el panel elige solo cuántos caben por fila.
- **Carpetas**: una carpeta lleva una pestañita encima y un número con los botones que tiene dentro. Tócala y se abren sus
  botones; el primero, **Atrás**, te devuelve. Se crean en la página del PC con **Nueva carpeta**, y para meter un botón lo
  arrastras encima de la carpeta (o eliges la carpeta en «Va en»).
- **Vibración**: cada toque vibra suave, como el teclado. Se cambia en la página del PC → Pantalla de Inicio.
- **Animaciones** (al estilo iPhone): al abrir el panel las tarjetas llegan todas a la vez, como al desbloquear el iPhone; los botones se hunden al tocar y vuelven con un muelle suave; la canción nueva entra con un fundido, como en Apple Music. Casi no gastan batería. Si prefieres sin ellas, quita «Animaciones suaves» en la página del PC (también se quitan solas si en el móvil tienes activado «Quitar animaciones»).
- **Cambiar el panel**: clic en el icono azul → página del PC. Los cambios salen en el móvil al momento.
  - **Botones**: pulsa **Añadir botón** y elige: webs (YouTube, Twitch, WhatsApp, Maps…), tus apps instaladas (con su icono de verdad)
    (Minecraft, Spotify, Steam…), juegos (guardar clip con NVIDIA o con la Game Bar de Windows), ventanas (cambiar de ventana,
    escritorio, portapapeles…), navegador (pestaña nueva, recargar…), PC (suspender, apagar en 1 minuto y cancelarlo,
    Bluetooth, Wi-Fi…), música y volumen, Discord, OBS… Arrástralos para ordenarlos; salen en ese orden en el móvil.
    **Nueva carpeta** crea una carpeta (por ejemplo «OBS»): clic en ella para verla por dentro, **Atrás** para salir.
    En **Añadir botón → Carpetas listas** tienes carpetas ya llenas, como las páginas de una Stream Deck: OBS, Discord,
    Clips (NVIDIA), Música, Ventanas, Navegador y PC. Un clic cada una, o «Añadir todas las que me faltan».
  - **Pantalla de Inicio**: la música y 6 huecos iguales, como una Stream Deck. Clic en la música para ponerla a la
    izquierda, en medio o a la derecha. Clic en un
    hueco para elegir qué lleva (hora, CPU, RAM, gráfica o 2 de tus botones) o arrástralo encima de otro para
    cambiarlos de sitio. Debajo, en **Botones de Inicio**, eliges qué botón (o carpeta) va en cada sitio.
  - **Fondo y colores**: elige un fondo (Grafito, que es el de serie, o Bosque) o sube tu foto. La página del PC lleva el mismo fondo que el móvil.
- **Copia de seguridad**: pestaña **Móvil → Guardar copia** guarda tus botones, tu Inicio y tu aspecto en un archivo.

## Actualizar a una versión nueva

Desde la versión 1.2, Phone Deck mira solo si hay versión nueva (una vez al arrancar y cada 6 horas):

1. Cuando la haya, la página del PC lo dice arriba y en el menú del icono azul sale **★ Actualizar a la versión…**
2. Pulsa **Actualizar ahora**. Se descarga de GitHub, se comprueba que llega entera y sin cambios, y se abre sola.

No pierdes nada: botones, diseño, Discord, OBS y el móvil emparejado se guardan aparte. Para mirar a mano: página del
PC → pestaña **Móvil** → abajo, **Buscar actualizaciones**.

> Desde la 1.1 o anteriores hay que hacerlo a mano una vez: clic derecho en el icono azul → **Salir**, descarga el
> `phone-deck.exe` nuevo, ponlo **en lugar del viejo** y ábrelo.

---

## Si algo falla

| Pasa esto | Prueba esto |
|---|---|
| El móvil no conecta con el PC | Espera unos segundos en «Sin conexión»: si el PC cambió de dirección, lo busca y entra solo. Si sigue sin encontrarlo (otra casa u otro router), abre la página del PC y escanea el QR que sale nada más entrar. |
| Escribo el número y no conecta | Mira que el icono azul esté junto al reloj y que los dos estén en la misma red. En la página del PC, pestaña Móvil, pulsa **Permitir en cualquier red**. |
| La app dice «Chrome no deja buscar tu PC» | Toca el candado o ⓘ junto a la dirección → Permisos → **Red local** → Permitir. |
| La app dice «Hay que emparejar» | Ese móvil se olvidó en el PC. Abre la página del PC y escanea el QR grande. |
| Chrome dice «La conexión no es privada» | Falta el certificado o se instaló como «VPN y apps». Repite la Parte 2, paso 2, eligiendo **Certificado de CA**. |
| El botón de Discord sale en gris | Discord tiene que estar abierto en el PC. Si sigue igual, en la página del PC, apartado Discord, mira el aviso. |
| El mezclador no sale | Solo aparece cuando el PC tiene sonido. Mira también que esté marcado en la página del PC → Pantalla de Inicio. |
| No vibra | En Ajustes del móvil → Sonido y vibración, mira que esté activada la vibración al tocar. Y en la página del PC, que no esté en «Sin vibración». |
| La música no sale | Solo sale lo que Windows ve como reproductor (lo que aparece al subir el volumen con las teclas). |
| Doble clic en el .exe y no pasa nada | Ya estaba abierto: se abre la página del PC en el navegador. |

## Quitarlo del todo

1. Clic derecho en el icono azul → desmarca **Iniciar con Windows** → **Salir**.
2. Borra `phone-deck.exe` y la carpeta **`%APPDATA%\PhoneDeck`** (escríbelo en la barra del Explorador).
3. En el móvil: mantén pulsada la app → **Desinstalar**. Para quitar el certificado: Ajustes → busca «credenciales de
   usuario» → **Phone Deck** → **Quitar**.

## Seguridad, en corto

- Phone Deck **nunca sale a internet**: solo acepta conexiones de tu red privada (o por cable) y de móviles emparejados.
- El panel se carga directamente desde tu PC por tu red; no pasa por GitHub ni por internet.
- El volumen, la salida de sonido y los iconos de tus apps solo los ven los móviles emparejados.
- Las actualizaciones solo se bajan de tu proyecto de GitHub y se comprueban antes de instalarse. Por eso tu cuenta de
  GitHub es importante: ponle la **verificación en dos pasos** (GitHub → Settings → Password and authentication).
- Las claves de Discord y la contraseña de OBS **se quedan en el PC**: nunca se mandan al
  móvil ni salen en la página.
- Lo único que sale a internet: el tiempo (Open-Meteo, solo con la zona aproximada de tu ciudad) y Discord (para conectar tu aplicación).

### Trackpad

El botón **Trackpad** convierte el móvil en un trackpad para mover el ratón del PC:

- un dedo mueve el puntero (despacio es preciso, rápido cruza la pantalla);
- un toque es un clic; un toque con dos dedos, clic derecho;
- dos dedos arriba y abajo desplazan la página;
- toca dos veces y arrastra para mover ventanas o seleccionar.

El trackpad se pone en vertical (el panel vuelve a horizontal al salir). Para salir, pulsa **PC** arriba a la izquierda.
