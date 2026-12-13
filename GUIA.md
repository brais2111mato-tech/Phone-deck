# Phone Deck: guía de instalación

Sigue los pasos en orden. La parte del PC son 5 minutos y la del móvil otros 5. Todo se hace **una sola vez**.

Necesitas:
- Un PC con Windows 10 u 11.
- El móvil Android con **Chrome**.
- El PC y el móvil conectados al **mismo Wi-Fi** de casa (no la red de invitados).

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

1. En la página del PC, abre **«Conectar un móvil»** y pulsa **Emparejar un móvil por Wi-Fi**. Salen **dos códigos QR**.
2. En el móvil, abre la **cámara** y apunta al **QR 1**. Toca el enlace que aparece: se abre en Chrome.

### 2. Instala el certificado (solo esta vez)

Sirve para que la conexión vaya cifrada. Solo vale para tu red de casa, no para internet.

1. Comprueba que el **código** del móvil es el mismo que el del PC. Si no coincide, no sigas.
2. Pulsa **Descargar certificado** (si Chrome pregunta, **Descargar**).
3. Abre **Ajustes** del móvil y escribe **«certificado»** en el buscador de arriba. Entra en **Certificado de CA**.
   - En Xiaomi también está en: Ajustes › Contraseñas y seguridad › Privacidad › Cifrado y credenciales ›
     Instalar un certificado › Certificado de CA.
4. Android avisa de que «la red podría estar supervisada». Es normal: pulsa **Instalar de todos modos**, pon tu PIN
   o patrón y elige **`phone-deck.crt`** en Descargas.

### 3. Abre el panel

1. Vuelve al PC y escanea el **QR 2** con la cámara. Toca el enlace.
2. El panel se abre en Chrome **ya emparejado**. Pon el móvil en **horizontal**.

### 4. Tenerlo como una app

1. En Chrome, menú **⋮ → Añadir a pantalla de inicio → Instalar** (o el botón «Añadir» que sale en el panel).
2. Ya tienes el icono **Phone Deck** en el móvil. Ábrelo siempre desde ahí: va a pantalla completa, en horizontal y
   la pantalla no se apaga mientras está abierto.

### 5. Para que el móvil no lo cierre (Xiaomi)

HyperOS cierra las apps para ahorrar batería. Para que el panel aguante:

1. Mantén pulsado el icono **Phone Deck** → **Información de la app** (ⓘ).
2. **Ahorro de batería → Sin restricciones**.
3. Si el móvil va a estar siempre enchufado al lado del PC, en **Ajustes › Pantalla › Suspender** pon el tiempo más largo.

---

## Parte 3 · Conectar tus cosas (opcional, una sola vez)

Todo esto está en la página del PC, en **«Se configura una sola vez»**. Cada apartado trae sus pasos.

- **Discord** (botones de micro y cascos, con la luz roja cuando estás silenciado): unos 3 minutos. Creas tu propia
  «aplicación» en la web de Discord, pegas dos claves y pulsas **Autorizar**. Se queda guardado para siempre, también
  al actualizar.
- **OBS** (grabar, emitir, cambiar de escena): en OBS, **Herramientas → Ajustes del servidor WebSocket**, activas el
  servidor, copias la contraseña y la pegas.
- **Claude**: no hay que hacer nada. Si tienes Claude Code iniciado en este PC, la tarjeta de uso sale sola.
- **Música**: no hay que hacer nada. Sale lo que suene en Spotify, el navegador, etc.

---

## Uso diario

- **Encender**: enciendes el PC (Phone Deck arranca solo) y abres la app en el móvil.
- **Cambiar el panel**: clic en el icono azul → página del PC. Los cambios salen en el móvil al momento.
  - **Diseño de Inicio**: arrastra las tarjetas, cámbialas de tamaño o quítalas.
  - **Botones del panel**: añade, quita u ordena botones.
  - **Fondo**: elige uno o sube tu foto.
- **Copia de seguridad**: en «Diseño de Inicio», **Descargar** guarda tu diseño y tus botones en un archivo.

## Actualizar a una versión nueva

1. Clic derecho en el icono azul → **Salir**.
2. Descarga el `phone-deck.exe` nuevo y ponlo **en lugar del viejo** (en Documentos › Phone Deck), reemplazándolo.
3. Ábrelo.

No pierdes nada: botones, diseño, Discord, OBS y el móvil emparejado se guardan aparte. La versión sale arriba en la
página del PC, junto a «Phone Deck».

---

## Si algo falla

| Pasa esto | Prueba esto |
|---|---|
| El móvil dice «Sin conexión con el PC» | Mira que el icono azul esté junto al reloj. Mira que los dos estén en el mismo Wi-Fi. |
| Funcionaba y de repente no conecta | Seguramente el router le cambió la IP al PC. Empareja otra vez (solo el **QR 2**; el certificado ya está). Para que no vuelva a pasar, en el router pon una «reserva de IP» para el PC. |
| El móvil no conecta nunca | En Windows: Configuración › Red › tu Wi-Fi → que sea **Red privada**. Si Windows no preguntó por el firewall, sal de Phone Deck y vuelve a abrirlo. |
| Chrome dice «La conexión no es privada» | Falta el certificado o se instaló como «VPN y apps». Repite la Parte 2, paso 2, eligiendo **Certificado de CA**. |
| El botón de Discord sale en gris | Discord tiene que estar abierto en el PC. Si sigue igual, en la página del PC, apartado Discord, mira el aviso. |
| La tarjeta de Claude dice «Abre Claude Code para actualizar» | Abre Claude Code en el PC una vez para que renueve la sesión. Se actualiza en unos minutos. |
| La tarjeta de Claude dice «Inicia sesión en Claude Code» | En el PC, abre Claude Code y entra con tu cuenta (`/login`). |
| La música no sale | Solo sale lo que Windows ve como reproductor (lo que aparece al subir el volumen con las teclas). |
| Doble clic en el .exe y no pasa nada | Ya estaba abierto: se abre la página del PC en el navegador. |

## Quitarlo del todo

1. Clic derecho en el icono azul → desmarca **Iniciar con Windows** → **Salir**.
2. Borra `phone-deck.exe` y la carpeta **`%APPDATA%\PhoneDeck`** (escríbelo en la barra del Explorador).
3. En el móvil: mantén pulsada la app → **Desinstalar**. Para quitar el certificado: Ajustes → busca «credenciales de
   usuario» → **Phone Deck** → **Quitar**.

## Seguridad, en corto

- Phone Deck **nunca sale a internet**: solo acepta conexiones de tu red de casa (o por cable) y de móviles emparejados.
- Las claves de Discord, la contraseña de OBS y la sesión de Claude Code **se quedan en el PC**: nunca se mandan al
  móvil ni salen en la página.
- Lo único que sale a internet: el tiempo (Open-Meteo, solo con la zona aproximada de tu ciudad), el uso de Claude (a Anthropic, con tu propia
  sesión) y Discord (para conectar tu aplicación).
