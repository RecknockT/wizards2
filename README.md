# Wizards 2 para Discordia

Arena isométrica por turnos para 2 a 4 jugadores. Incluye dos mapas de 11×11, movimiento animado, Fireball, Freeze y un escudo que bloquea el próximo hechizo que acierte.

## Ejecutar el bot

Se necesita un servidor de Discordia con soporte para actividades de terceros, Git y Rust 1.100 o posterior. Compilá y arrancá el bot desde este repositorio:

~~~sh
cargo build --release --locked
cargo run --release --locked -- ws://127.0.0.1:9000
~~~

Usá esa dirección si el bot y el servidor corren en la misma máquina. Si el bot corre en otra máquina, pasale la dirección completa de invitación QUIC (quic://…) del servidor como argumento. También podés configurar la dirección con SERVER_URL.

En el primer arranque el bot crea wizards2.key y muestra su clave pública de instalación. Conservá ese archivo entre reinicios y actualizaciones para mantener la identidad de la app. Podés elegir otra ruta con WIZARDS2_KEY_FILE. El archivo de clave privada no se comparte.

## Instalar en la comunidad

1. Mantené el bot conectado y esperá el mensaje connected to ….
2. Como administrador de la comunidad, abrí **Integraciones → Instalar una app**.
3. Pegá la clave pública que imprime el bot, buscá **Wizards 2** e instalala.
4. Abrí **Actividades**, iniciá **Wizards 2** y pedile a otro jugador que se una a la misma partida.

El bot registra el manifiesto y entrega el HTML al servidor cuando se lo pide. El bot debe quedar en ejecución para arbitrar y sincronizar las partidas. Si lo reiniciás durante una partida, iniciá otra.

## Desarrollo

Ejecutá cargo test --locked para verificar las reglas. Si modificás el HTML, incrementá VERSION en src/main.rs antes de desplegar para que Discordia reciba la nueva versión.

Wizards 2 parte del ejemplo Wizards de [Discordia](https://github.com/ssotomayor/discordia). El SDK se obtiene de una revisión fija de ese repositorio.
