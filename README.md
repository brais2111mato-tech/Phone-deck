# Phone Deck

Panel de escritorio para un móvil Android viejo puesto en horizontal junto al PC. Basado en la idea de
[PhoneBox](https://github.com/ersinkoc/phonebox) (MIT), con un agente nuevo escrito en Rust.

## Estructura

- `agente/` — programa del PC (Rust). Un solo ejecutable, icono en la bandeja, sirve todo en `http://127.0.0.1:8765`.
- `entregas/` — ejecutables y capturas listos para probar.

## Probarlo en Windows (fase 0)

1. Descarga `entregas/phone-deck.exe` (en GitHub: abre el archivo y pulsa el botón de descarga).
2. Ábrelo. Windows avisará porque no está firmado: **Más información → Ejecutar de todas formas**.
3. Busca el icono azul junto al reloj (puede estar en la flechita **^**). Clic izquierdo: abre la página de estado.
   Clic derecho: menú con **Iniciar con Windows** y **Salir**.
4. En el Administrador de tareas (Ctrl + Mayús + Esc) busca «phone-deck» y apunta su memoria y CPU.

## Compilar

```sh
cd agente
cargo build --release                                  # Linux (para pruebas)
cargo build --release --target x86_64-pc-windows-gnu  # Windows (.exe), necesita mingw-w64
```

## Protocolo con el panel (WebSocket `/ws`)

- Al conectar: `{"t":"todo","d":{...estado completo...}}`
- Después, solo cuando algo cambia: `{"t":"cambio","d":{...solo las claves que cambiaron...}}`
- Claves: `cpu`, `ram`, `gpu`, `red`, `disco`, `unidades`, `agente`.
- Sin clientes conectados el agente no mide nada.

## Mediciones (fase 0, Linux, 4 núcleos)

| Situación | RAM | CPU |
|---|---|---|
| Reposo, sin clientes | 3,1 MB | 0,000 % |
| Con 1 cliente recibiendo datos cada segundo | 3,3 MB | 0,07 % de un núcleo (0,02 % del PC) |
| Reposo de nuevo | 3,2 MB | 0,000 % |

En 60 s el cliente recibió 46 mensajes (3,8 KB en total): los segundos en los que no cambia nada no se envía nada.
