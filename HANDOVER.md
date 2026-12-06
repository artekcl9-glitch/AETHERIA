# AETHERIA — estado técnico y traspaso

Documento para quien continúe el proyecto (persona o IA). Describe qué hay,
qué falta y por qué el aspecto visual se queda corto, con un orden de trabajo
razonable.

## Resumen

- Motor: **Rust + macroquad 0.4.16**, shaders GLSL 100 incluidos en el binario.
- Mundo de densidad `256 × 96 × 256`, chunks de 16³, *marching tetrahedra*.
- ~8.300 líneas. `src/main.rs` concentra **5.315 líneas**: juego, UI, fluidos,
  herramientas, árboles, cámara y render.
- Última build visible en pantalla: **BUILD 0.3.0-build**.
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

### 1. Pipeline visual — es lo que más se nota

Ahora mismo **no hay texturas**: se usa una imagen blanca de 1×1 y todo el color
sale de colores por vértice + ruido procedural en el fragment shader. Eso pone
un techo muy bajo a la apariencia.

Falta:

- **UVs reales** en las mallas y un **atlas de texturas** por material
  (madera, piedra, hierba, arena, nieve, arcilla, hojas, cristal, obsidiana).
- **Normal maps / roughness / metalness** o, como mínimo, detalle de alta
  frecuencia por material.
- **Oclusión ambiental**: AO horneado por vértice y/o SSAO. Sin AO los objetos
  parecen pegados y las esquinas no tienen contacto.
- **Sombras**: no hay shadow map direccional. La casa se ve “flotando” porque no
  proyecta sombra.
- **Postproceso**: el tonemap existe, pero no hay bloom, viñeta, gradación de
  color ni antialiasing temporal.
- **Agua creíble**: ahora es un plano translúcido con olas procedurales. Falta
  refracción/reflexión de la escena, profundidad por color, espuma en bordes,
  cáusticas y transparencia ordenada.
- **Vegetación**: hojas opacas de baja poligonización, sin alpha cutout, sin
  viento, sin instancing de hierba/arbustos.
- **LOD y culling**: solo se descartan chunks por distancia; no hay LOD ni
  oclusión. Subir detalle geométrico hoy cuesta FPS.
- **Color y atmósfera**: un único patrón de ruido se aplica a casi todo; falta
  variación por material y escala.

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

- `src/main.rs` es un **monolito** de 5.300 líneas. Cualquier cambio visual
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

## Por qué “se ve igual”

El aspecto está limitado por tres decisiones de base, no por falta de polígonos:

1. **Color por vértice + ruido**, sin texturas ni normales de material.
2. **Sin AO ni sombras**, así que nada “apoya” sobre el terreno.
3. **Geometría de 1 m**, así que la silueta no puede tener detalle fino.

Meter más triángulos en la misma superficie cambia poco porque la información
visual (color, normales, oclusión) sigue siendo de baja frecuencia.

## Dos caminos honestos

### A. Seguir en macroquad

Ventaja: no se tira nada de lo hecho. Trabajo mínimo:

1. UVs + atlas de texturas y muestreo en `terrain.frag`.
2. AO por vértice al generar la malla + SSAO barato.
3. Shadow map direccional (una pasada de profundidad).
4. Refracción del agua con una render target de la escena.
5. Alpha cutout para hojas y hierba instanciada.
6. Bloom + gradación de color.

Límite: GLSL 100 / OpenGL 2.1–3.x. Se puede mejorar mucho, pero no esperar
calidad de motor moderno.

### B. Reescribir el renderer en Bevy/wgpu

Ventaja: PBR real, sombras, SSAO, bloom, niebla volumétrica, LOD, instancing y
postproceso de serie. Coste: reescribir mundo, mallas, fluidos, UI y controles.
Si la prioridad absoluta es la apariencia, este es el camino que da el salto de
verdad; el A se queda a medio camino.

## Orden recomendado si se continúa

1. Partir `main.rs` en módulos antes de tocar gráficos.
2. Guardado/carga (aunque sea un fichero binario simple): sin esto no se puede
   probar nada a largo plazo.
3. UVs + atlas + normales de material en el terreno y en las piezas.
4. AO horneado y sombras.
5. Agua con refracción/reflexión y profundidad.
6. Vegetación con transparencia e instancing.
7. Recién entonces, más contenido (puertas, escaleras, muebles, audio).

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
- `FLAT_WORLD` ya no existe: es `settings.flat_world` (Ajustes → Mundo).
- La build se muestra en HUD, menú e inventario para detectar binarios viejos.
