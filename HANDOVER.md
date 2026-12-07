# AETHERIA — estado técnico y traspaso

Documento para quien continúe el proyecto (persona o IA). Describe qué hay,
qué falta y por qué el aspecto visual se queda corto, con un orden de trabajo
razonable.

## Resumen

- Motor: **Rust + macroquad 0.4.16**, shaders GLSL 100 incluidos en el binario.
- Mundo de densidad `256 × 96 × 256`, chunks de 16³, *marching tetrahedra*.
- ~9.400 líneas. `src/main.rs` concentra **5.794 líneas**: juego, UI, fluidos,
  herramientas, árboles, cámara y render.
- Módulos nuevos del pipeline visual: `src/atlas.rs`, `src/grass.rs`,
  `shaders/grass.vert`, `shadow.vert/.frag`, `shadow_pass.vert/.frag`,
  `vignette.vert/.frag`.
- Última build visible en pantalla: **BUILD 0.4.0-visual**.
- `cargo test --release`: 7 pruebas. Compila sin warnings.

## Lo que ya funciona

- Terreno suave por campo de densidad, mundo natural con colinas, costas,
  cuevas y mar; modo plano opcional en Ajustes → Mundo.
- Chunks con mallado incremental y descarga por distancia.
- Cámara 1ª/3ª persona, avatar, colisiones, vuelo, sprint, natación.
- Edición esférica de materia y fluidos (agua y lava) con simulación de altura.
- Agua + lava → piedra/obsidiana; cascadas y salpicaduras.
- Árboles de malla talables y plantables.
- Construcción: Pincel, **Bloque de 1 m**, **Tejado en cuña**, Pared, Piso.
- Retirada de piezas con clic izquierdo (devuelve materia).
- Inventario de 10 materias (infinitas), rueda de 6 herramientas, menú de
  ajustes con pestañas, HUD y pantalla de inventario.

## Lo que falta

### 1. Pipeline visual — primera pasada entregada (build 0.4.0-visual)

Ya implementado:

- **Atlas de materiales procedural** 4×4 (512²) en `src/atlas.rs`: tierra,
  hierba, piedra, arena, nieve, arcilla, corteza, hojas, cristal, obsidiana y
  tablones. Se muestrea con **triplanar** en `terrain.frag` y se atenúa a
  distancia para evitar aliasing. No hay archivos de textura.
- **AO horneado** por vértice (5 sondas de densidad) en `mesher.rs`, guardado en
  el alfa del color.
- **Shadow map direccional** 2048². La profundidad se empaqueta en RGBA8 para
  poder muestrearla como textura normal (más portable que un depth attachment);
  el terreno aplica PCF 3×3.
- **Hierba** con viento: matas de doble cara alrededor del jugador
  (`src/grass.rs` + `shaders/grass.vert`), reconstruidas al moverse.
- **Sombras de contacto** suaves bajo árboles y piezas (`shadow.vert/.frag`).
- **Viñeta cinematográfica** (`vignette.vert/.frag`).
- **Interruptores en Ajustes → Gráficos** para sombras, hierba y viñeta.

Lo que aún falta para un salto grande:

- **Normal maps / roughness / metalness**: el atlas es albedo/multiplicador, no
  un material PBR. Sin normales el detalle sigue siendo plano.
- **SSAO o AO de pantalla**: el AO actual es de baja frecuencia y no cubre
  objetos ni contacto fino.
- **Postproceso real**: bloom, gradación de color, AA temporal, profundidad de
  campo. Solo hay viñeta.
- **Sombras mejores**: el mapa actual es blocky y de cobertura fija (144 m).
  Faltan cascadas (CSM), estabilidad al mover la cámara y filtrado más suave.
- **Texturas con mipmaps**: no se generan; por eso el detalle se apaga a
  distancia en vez de usar mipmaps.
- **Agua creíble**: sigue siendo un plano translúcido con olas procedurales.
  Faltan refracción/reflexión de la escena, profundidad por color, espuma en
  bordes, cáusticas y transparencia ordenada.
- **Vegetación**: hojas opacas de baja poligonización, sin alpha cutout, sin
  instancing, sin sombras de hojas. La hierba es un parche local, no un sistema
  global.
- **LOD y culling**: solo se descartan chunks por distancia; no hay LOD ni
  oclusión. El shadow map duplica los draw calls del terreno.

### 2. Geometría y materiales

- La rejilla de densidad es de **1 m**. Subdividir triángulos (lo que se hizo)
  suaviza la iluminación, pero **no añade detalle de forma**. Para detalle real
  hay que bajar la resolución del campo, usar *dual contouring* / *surface nets*
  o superponer mallas de detalle.
- Las **piezas construidas** son cajas AABB con una cuña. No hay biseles,
  molduras, vigas, tablones individuales, puertas, ventanas, escaleras ni
  muebles como objetos.
- Las **normales entre chunks** pueden no coincidir del todo; conviene revisar
  costuras.
- Los **árboles** son mallas aparte, no forman parte del campo de densidad: no
  se pueden excavar ni integrar con el terreno.

### 3. Jugabilidad

- **No hay guardado/carga**. Al cerrar se pierde todo.
- **No hay menú de inicio** ni pantalla de pausa real.
- **No hay audio** (ni efectos ni música).
- No hay crafteo, durabilidad, inventario limitado ni economía: todo es `inf`.
- No hay puertas, ventanas, escaleras, antorchas, cofres ni decoración.
- No hay **deshacer/rehacer**, simetría, copiar/pegar ni planos.
- No hay mobs, combate, hambre, clima ni ciclos de juego.
- No hay tutorial ni reasignación de teclas.

### 4. Mundo y contenido

- Mundo **finito** de 256×96×256; se acaba pronto.
- Un solo tipo de generación; faltan biomas diferenciados, ríos, lagos, cuevas
  conectadas, ruinas, aldeas y estructuras.
- La simulación de fluidos es **local por cubeta** (rejilla 96×96 alrededor del
  punto); no es un fluido global del mundo.
- No hay persistencia de ediciones ni de piezas.

### 5. Deuda técnica

- `src/main.rs` es un **monolito** de 5.794 líneas. Cualquier cambio visual
  obliga a tocar render, UI y juego a la vez. Primer paso recomendado: separar
  en módulos (`render/`, `game/`, `build/`, `ui/`, `audio/`).
- El **mallado corre en el hilo principal**; solo la generación inicial usa un
  hilo. Con más detalle esto será el cuello de botella.
- No hay ECS ni sistema de escenas.
- No hay CI, pruebas visuales ni benchmarking.
- Acoplamiento frágil: `structures` y `world.build_boxes` se mantienen en
  paralelo por índice; si se añade otra fuente de colliders hay que revisarlo.
- El render usa un presupuesto alto de draw calls
  (`gl_set_drawcall_buffer_capacity(65_000, 700_000)`).
- El **shadow map duplica los draw calls** del terreno y la hierba se
  reconstruye en CPU; en software (llvmpipe) eso baja a ~10–16 FPS. En GPU es
  mucho más barato, y ambos se pueden apagar en Gráficos.
- El atlas se genera en CPU al arrancar y **no tiene mipmaps**; el detalle se
  apaga por distancia en el shader.
- La profundidad del shadow map se empaqueta en RGBA8: funciona, pero es un
  parche de portabilidad; lo ideal sería un depth texture sampler o CSM.

## Por qué sigue sin ser fotorrealista

La primera pasada visual ya está, pero el techo ahora está en otros sitios:

1. **Materiales solo de albedo**: no hay normal maps ni roughness; la luz no
   reacciona a micro-relieve.
2. **AO y sombras de baja frecuencia**: el AO es por vértice y las sombras son
   un único mapa de 2048² para 128 m, con bordes blocky.
3. **Geometría de 1 m**: la silueta no puede tener detalle fino; la hierba y las
   hojas son geometría simple, no cards con alpha.
4. **Agua y vegetación siguen siendo baratas**: agua sin refracción/reflexión
   real de la escena; hojas opacas sin transparencia.

Meter más triángulos sin normales, mipmaps y postproceso cambia poco.

## Dos caminos honestos

### A. Seguir en macroquad

Ventaja: no se tira nada de lo hecho. Estado:

1. ~~Atlas de texturas + triplanar~~ (hecho).
2. ~~AO por vértice~~ (hecho); falta SSAO de pantalla.
3. ~~Shadow map direccional~~ (hecho); falta CSM/estabilidad.
4. Refracción del agua con una render target de la escena (pendiente).
5. Alpha cutout para hojas y hierba instanciada (pendiente).
6. Bloom + gradación de color (pendiente; solo hay viñeta).
7. Normal maps y mipmaps para el atlas (pendiente).

Límite: GLSL 100 / OpenGL 2.1–3.x. Se puede mejorar mucho, pero no esperar
calidad de motor moderno.

### B. Reescribir el renderer en Bevy/wgpu

Ventaja: PBR real, sombras, SSAO, bloom, niebla volumétrica, LOD, instancing y
postproceso de serie. Coste: reescribir mundo, mallas, fluidos, UI y controles.
Si la prioridad absoluta es la apariencia, este es el camino que da el salto de
verdad; el A se queda a medio camino.

## Orden recomendado si se continúa

1. Partir `main.rs` en módulos antes de tocar más gráficos.
2. Guardado/carga (aunque sea un fichero binario simple): sin esto no se puede
   probar nada a largo plazo.
3. Normal maps + mipmaps para el atlas; SSAO de pantalla.
4. Sombras por cascadas (CSM) y filtrado más suave.
5. Agua con refracción/reflexión y profundidad usando un render target opaco.
6. Vegetación con alpha cutout e instancing; hojas con cards.
7. Bloom + gradación de color y AA.
8. Recién entonces, más contenido (puertas, escaleras, muebles, audio).

## Compilar y probar

```bash
cd voxel-realms
nix-shell -p gcc --run 'cargo build --release'
nix-shell -p gcc --run 'cargo test --release'
./run.sh
```

Capturas automáticas (Xvfb + llvmpipe):

```bash
AETHERIA_SCREENSHOT=/tmp/shot.png AETHERIA_FRAMES=30 ./target/release/voxel-realms
AETHERIA_HOUSE=1 AETHERIA_CAM="x,y,z,yaw,pitch" AETHERIA_SCREENSHOT=/tmp/casa.png ./target/release/voxel-realms
AETHERIA_WHEEL=1 AETHERIA_INV=1 AETHERIA_MENU=1 AETHERIA_TIME=h
```

## Variables y detalles útiles

- `AETHERIA_CAM="x,y,z,yaw,pitch"` mueve la cámara y activa vuelo.
- `AETHERIA_HOUSE=1` construye una casa de prueba cerca del spawn.
- `AETHERIA_FLOOD=1` inunda una zona para probar el agua.
- `AETHERIA_TREETEST=1` planta un árbol de prueba.
- `AETHERIA_BUILD=1` coloca pared, piso y tejado de prueba.
- `AETHERIA_FLAT=1` fuerza el mundo plano para capturas de construcción.
- `AETHERIA_NOSHADOW=1` desactiva las sombras desde el arranque.
- `AETHERIA_SHADOWVIEW=1` dibuja el shadow map empaquetado en una esquina.
- `AETHERIA_SHADOWDEBUG=1` pinta el factor de sombra; `=2` la proyección;
  `=3` la profundidad desempaquetada.
- `AETHERIA_ATLAS_PNG=ruta.png` exporta el atlas generado para inspeccionarlo.
- `FLAT_WORLD` ya no existe: es `settings.flat_world` (Ajustes → Mundo).
- La build se muestra en HUD, menú e inventario para detectar binarios viejos.
