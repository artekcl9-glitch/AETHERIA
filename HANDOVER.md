# AETHERIA — estado técnico y traspaso

Documento para quien continúe el proyecto (persona o IA). Describe qué hay,
qué falta y por qué el aspecto visual se queda corto, con un orden de trabajo
razonable.

## Resumen

- Motor: **Rust + macroquad 0.4.16**, shaders GLSL 100 incluidos en el binario.
- Mundo de densidad `256 × 96 × 256`, chunks de 16³, *marching tetrahedra*.
- ~12.500 líneas. `src/main.rs` concentra **7.786 líneas**: juego, UI, fluidos,
  herramientas, árboles, cámara y render.
- Módulos nuevos del pipeline visual: `src/atlas.rs`, `src/grass.rs`,
  `shaders/grass.vert`, `shadow.vert/.frag`, `shadow_pass.vert/.frag`,
  `vignette.vert/.frag`, `post.vert`, `bloom_bright.frag`,
  `bloom_blur.frag`, `composite.frag`.
- Última build visible en pantalla: **BUILD 0.9.0-pruebas**.
- `cargo test --release`: 16 pruebas. Compila sin warnings.

## Lo que ya funciona

- Terreno suave por campo de densidad, mundo natural con colinas, costas,
  cuevas y mar; modo plano opcional en Ajustes → Mundo.
- Biomas (llanura, bosque, desierto, nieve, montaña, playa), ríos/canales,
  picos nevados, ruinas de piedra, rocas de cristal y vetas subterráneas.
- Generación determinista; las ruinas/rocas se hornean en densidad y se pueden
  excavar. El modo plano no genera ríos ni ruinas.
- Chunks con mallado incremental y descarga por distancia.
- Cámara 1ª/3ª persona, avatar, colisiones, vuelo, sprint, natación.
- Edición esférica de materia y fluidos (agua y lava) con simulación de altura.
- Agua + lava → piedra/obsidiana; cascadas, salpicaduras y vapor.
- Lava vertida en mar/ríos se solidifica al instante; el agua de cubeta se
  fusiona con el agua natural; el contacto local limpia fluidos/partículas y
  seca las columnas que la piedra atraviesa.
- Árboles de malla talables y plantables.
- Construcción: Pincel, **Bloque de 1 m**, **Losa de media altura**,
  **Escalera de 4 peldaños**, **Tejado en cuña**, Pared y Piso.
- Piezas de caja con **bisel de ~2 cm** en aristas y esquinas.
- Colisionadores derivados por pieza; cuñas y escaleras usan 4 AABB
  escalonados, así que se pueden subir.
- Apuntar y colocar sobre piezas construidas (pisos, paredes, bloques): el raycast de construcción devuelve punto, normal e índice de la pieza.
- Retirada con clic izquierdo, devolución de materia y **deshacer** con `Z`.
- Inventario de 10 materias (infinitas), rueda de 8 herramientas, menú de
  ajustes con pestañas, HUD y pantalla de inventario.

## Lo que falta

### 1. Pipeline visual — primera pasada entregada (build 0.4, ampliada en 0.5)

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
- **Postproceso**: ya hay bloom, FXAA y gradación; faltan AA temporal, DOF,
  motion blur y oclusión de pantalla (SSAO).
- **Sombras mejores**: el mapa actual es blocky y de cobertura fija (144 m).
  Faltan cascadas (CSM), estabilidad al mover la cámara y filtrado más suave.
- **Texturas**: el atlas ya empaqueta un mip prefiltrada; faltaría un mipmap
  completo por niveles y compresión.
- **Agua creíble**: ya tiene refracción screen-space, olas, espuma y
  transparencia. Faltan reflexión real, profundidad por color, cáusticas y
  ordenación estricta de transparencias.
- **Vegetación**: ya hay cards con alpha cutout y sombras recortadas; falta
  instancing real y un sistema de hierba global.
- **LOD y culling**: solo se descartan chunks por distancia; no hay LOD ni
  oclusión. El shadow map duplica los draw calls del terreno.

### 2. Geometría y construcción — primera pasada entregada (build 0.5.0)

Ya implementado:

- **Cajas biseladas**: `push_box` genera 6 caras interiores, 12 chaflanes de
  arista y 8 triángulos de esquina (~2 cm). Los bloques apilados muestran una
  ranura y atrapan luz en los bordes.
- **Losa**: caja de 1×0.5×1 alineada a 0.25 m en vertical.
- **Escalera**: `PieceShape::Stairs`, malla de 4 peldaños con peldaños,
  contrahuellas y laterales.
- **Cuña de tejado**: `PieceShape::Wedge`, prisma triangular orientable con `R`.
- **Colisión transitables**: `colliders_for` convierte cajas en 1 AABB y
  cuñas/escaleras en 4 AABB escalonados; el step-up del jugador sube los
  0.25 m de cada peldaño.
- **Colliders derivados**: `rebuild_colliders` reconstruye la lista desde
  `structures`; ya no hay índices paralelos frágiles.
- **Deshacer**: pila LIFO de `Placed`/`Removed` con `Z`.
- **Targeting de construcción**: `raycast_built_structures` recorre los colisionadores de cada pieza; `placement_hit` la elige si está delante del terreno. En caras superiores/inferiores la Y se toma exacta y solo X/Z se alinean a la rejilla, así se apila sin hundirse.

Lo que aún falta:

- La rejilla de densidad sigue siendo de **1 m**. Subdividir triángulos no
  añade detalle de forma; para eso hace falta bajar la resolución del campo,
  *dual contouring* / *surface nets* o mallas de detalle superpuestas.
- **Puertas, ventanas, vigas, postes, barandillas, muebles** y adornos como
  objetos reales. Ahora solo hay cajas, losas, escaleras y cuñas.
- **Ángulos libres**: las piezas solo giran en pasos de 90°; no hay rampas a
  30°/45° arbitrarios ni tejados con pendiente configurable.
- **Copiar/pegar, simetría, planos y rehacer**. Solo hay deshacer.
- La colisión de la cuña es una aproximación de 4 escalones; visualmente es
  lisa, pero el jugador nota los peldaños.
- Las **normales entre chunks** pueden no coincidir del todo; conviene revisar
  costuras.
- Los **árboles** siguen siendo mallas aparte, no forman parte del campo de
  densidad: no se pueden excavar ni integrar con el terreno.
- No hay **integridad estructural** ni piezas que se caigan; no hace falta para
  el estilo actual, pero limita casas muy voladas.

### 3. Jugabilidad — primera pasada entregada (build 0.6.0-juego)

Ya implementado:

- **Menú de inicio** 2D con NUEVA PARTIDA / CONTINUAR PARTIDA / SALIR,
  teclas `N`/`C`/`Esc`. CONTINUAR solo aparece si existe `savegame.aeth`.
- **Guardado/carga binario** (`src/save.rs`, versión 1): ajustes, jugador,
  inventario, estructuras, árboles (talados/plantados), registro de ediciones
  y máscara de agua. El mundo se regenera de forma determinista y se reproducen
  las ediciones; no se guardan los 25 MB del campo de densidad.
- **Pausa**: `Tab`/`Esc` congela el tiempo y abre ajustes. Pestaña JUEGO con
  GUARDAR, CARGAR y SALIR AL MENÚ. `Ctrl+S` guarda rápido. Salir al menú guarda.
- **Deshacer** (`Z`) de construcción.
- Guardado atómico (`.tmp` + rename), tests de round-trip y corrupción.

Lo que aún falta:

- **Audio**: no hay efectos ni música. macroquad puede cargar WAV/OGG; faltaría
  generar/meter assets y disparar sonidos en pasos, golpes, colocación, agua.
- **Crafteo, durabilidad e inventario limitado**: las materias siguen siendo
  `inf`; las cubetas ya tienen carga finita. Falta el resto de la economía.
- **Puertas, ventanas, antorchas, cofres, vigas y muebles** como objetos
  jugables (hoy solo hay piezas geométricas).
- **Rehacer, simetría, copiar/pegar y planos**; solo hay deshacer.
- **Mobs, combate, hambre, clima y ciclos de juego**.
- **Tutorial y reasignación de teclas**.
- **Estado transitorio de partículas**: los fluidos locales se guardan desde
  v2, pero las salpicaduras/vapor partículas no; al cargar se regeneran.

### 4. Mundo y contenido — primera pasada entregada (build 0.7.0-mundo)

Ya implementado:

- **Biomas** (`Biome`): océano, playa, llanura, bosque, desierto, nieve y
  montaña. Se clasifican por altura + temperatura + humedad y se cachean en
  `biomes: Vec<Biome>` por columna (65.536).
- **Superficies por bioma**: arena/arcilla en desierto y costa, nieve/piedra en
  altura, hierba en llanura/bosque, con tinte de hierba distinto.
- **Ríos y canales**: `terrain_height` se modula con un ruido con *domain warp*;
  el cauce se rebaja a `sea - 1.35` y la máscara de agua del mar lo llena.
- **Picos nevados** con línea de nieve a `sea + 18 ± 4`.
- **Ruinas**: casas y torres de piedra con puertas, ventanas, techos agujereados
  y escombros, horneadas en densidad (10–12) y excavables. `ruin_mask` evita
  árboles dentro.
- **Rocas y afloramientos**: piedra y cristal repartidos por el terreno.
- **Vetas subterráneas**: cristal y obsidiana en la piedra profunda según
  `fbm3`, visibles al abrir cuevas.
- **Partidas compatibles**: árboles emparejados por posición+semilla y agua
  sobrescrita solo en columnas editadas; los cambios de generación no rompen
  las piezas/ediciones guardadas.
- **Fluidos 0.7.1**: `fluid_surface` vierte en la superficie del agua natural;
  la lava en mar/río solidifica al instante (`lava_solidify`); el agua de cubeta
  se fusiona (`merge_natural`); el contacto local retira fluidos/partículas,
  emite vapor y seca las columnas que la piedra atraviesa. Piedra en contactos
  someros, obsidiana solo si la lava es profunda (evita el brillo cian del
  obsidiano en la superficie).
- **Cubeta finita 0.7.2**: `water_charges`/`lava_charges` (8/4) limitan los
  vertidos; `FluidSim::add_fluid(target, total_volume)` reparte 1,2 m³ de agua
  o 0,9 m³ de lava entre las celdas. El save v3 guarda cargas, el toggle de bloom y los `FluidSim`
  (ox/oz/depth/floor); los saves v1 cargan con valores por defecto y sin
  fluidos locales.
- **Fix 0.7.3 (agua invisible)**: con 1,2 m³ por vertido la profundidad por
  celda queda por debajo de `min_depth`; el `step` antiguo hacía `continue`
  antes de `ensure_floor`, así que `floor` seguía a `NaN` y los vértices de la
  malla eran `NaN`. Ahora `step` calcula el suelo de toda celda con agua > 4 mm
  y la alineación de carga también lo hace antes de remallar. Los charcos/lava
  se ven desde el primer vertido.
- **Física 0.7.4**: `add_fluid` dividía el volumen solo por el número de celdas,
  no por `cells * SIM_CELL²`; el charco era ~16 veces más fino de lo debido.
  Ahora el volumen es real y el agua llena/visible. El aplanado global solo se
  activa si la superficie varía < 8 cm; las paredes laterales bajan hasta el
  suelo vecino y `flow_drops` emite cortinas/gotas en desniveles > 45 cm. La
  recarga usa `take_volume(1,2 m³)` y solo desde un `FluidSim` local; el mar no
  recarga. El chorro del vertido son dos cintas cruzadas + gotas (1,1 s).
- **Visual 0.8.0**: hierba y copas de árbol son cards con alpha cutout (tiles
  12/13 del atlas); `grass.rs` codifica la altura de la card en `normal.w` para
  el viento y `foliage` es un material double-sided. El atlas empaqueta color +
  mip en 1024×512 y `terrain.frag` deriva normales del relieve por diferencias
  finitas, con fade por distancia. La escena 3D va a `scene_target`; luego
  bright pass + blur separable a 1/4 + FXAA/grading en `composite.frag`.
  `settings.bloom` controla el postproceso y se guarda en el save v3. El shadow
  pass hace alpha test para que las sombras de hojas tengan huecos. Antes del
  agua se copia la escena opaca a `refract_target`; `water.frag` la muestrea
  con un offset por normal para refractar sin feedback.

Lo que aún falta:

- El mundo sigue siendo **finito** (256×96×256). Ampliarlo exige reducir la
  memoria del campo (u8 / sparse / streaming) o aceptar más RAM.
- Los **lagos por encima del nivel del mar** necesitan niveles de agua por
  columna; hoy los ríos/lagos usan el nivel del mar.
- **Aldeas, caminos, mazmorras y más tipos de ruina**. Hay 4 ruinas por mundo,
  no una red de asentamientos.
- **Flora específica**: cactus, flores, arbustos, cultivos, raíces.
- Los **árboles** siguen siendo mallas aparte, no densidad: no se pueden
  excavar ni integrar con cuevas.
- **Física de fluidos global**: los ríos son agua estática del mar; los cubos
  siguen siendo simulaciones locales 96×96.
- **Clima, estaciones y mobs por bioma**.
- **Más minerales y crafteo**: solo hay cristal/obsidiana como vetas.

### 5. Deuda técnica

- `src/main.rs` es un **monolito** de 6.889 líneas. Cualquier cambio visual
  obliga a tocar render, UI y juego a la vez. Primer paso recomendado: separar
  en módulos (`render/`, `game/`, `build/`, `ui/`, `audio/`).
- El **mallado corre en el hilo principal**; solo la generación inicial usa un
  hilo. Con más detalle esto será el cuello de botella.
- No hay ECS ni sistema de escenas.
- No hay CI, pruebas visuales ni benchmarking.
- `world.build_boxes` se reconstruye desde `structures`; si se añade otra fuente de colliders (mobs, puertas dinámicas) hay que integrarla en `rebuild_colliders`.
- El render usa un presupuesto alto de draw calls
  (`gl_set_drawcall_buffer_capacity(65_000, 700_000)`).
- El **shadow map duplica los draw calls** del terreno y la hierba se
  reconstruye en CPU; en software (llvmpipe) eso baja a ~10–16 FPS. En GPU es
  mucho más barato, y ambos se pueden apagar en Gráficos.
- El atlas se genera en CPU al arrancar y empaqueta color + mip; el detalle se
  apaga por distancia en el shader. El bloom añade tres render targets y
  reduce los FPS en software, pero se puede apagar en Gráficos.
- La profundidad del shadow map se empaqueta en RGBA8: funciona, pero es un
  parche de portabilidad; lo ideal sería un depth texture sampler o CSM.
- `src/save.rs` usa un formato binario propio con **versión 3** (cargas finitas
  y `FluidSim` locales). Acepta v1 con valores por defecto y sin fluidos. Si se
  añaden nuevos campos, hay que subir a v3 y mantener la lectura de v2.
- Los `FluidSim` se guardan con `ox/oz/depth/floor`; las alturas de suelo
  pueden ser NaN y se conservan por bits. Es un bloque de ~73 KB por sim.
- El menú de inicio y la pausa son UI 2D inmediata; no hay navegación con mando
  ni foco de teclado más allá de los atajos.
- La generación 0.7 es más cara: biomas (65k columnas), ruido de ríos, vetas
  triples, ruinas y rocas. El cache de biomas evita recalcular en el mesher.
- Los ríos cambian el terreno base: una partida antigua conserva piezas y
  ediciones, pero el terreno alrededor puede cambiar. Árboles y agua se
  emparejan/mezclan para reducir el impacto; no hay migrador de generación.
- Las ruinas/rocas son densidad, no objetos: no se pueden seleccionar ni
  guardar individualmente; sus ediciones van al log del pincel.

## Por qué sigue sin ser fotorrealista

La primera pasada visual ya está, pero el techo ahora está en otros sitios:

1. **Materiales solo de albedo**: no hay normal maps ni roughness; la luz no
   reacciona a micro-relieve.
2. **AO y sombras de baja frecuencia**: el AO es por vértice y las sombras son
   un único mapa de 2048² para 128 m, con bordes blocky.
3. **Geometría de 1 m**: la silueta no puede tener detalle fino; la hierba y las
   hojas ya son cards con alpha, pero el terreno sigue limitado por la rejilla.
4. **Agua**: ya refracta; faltan reflexión real, profundidad por color y
   cáusticas. La vegetación ya usa alpha cutout.

Meter más triángulos ya no es lo que falta: el siguiente salto es SSAO, CSM y
reflexión/profundidad del agua.

## Dos caminos honestos

### A. Seguir en macroquad

Ventaja: no se tira nada de lo hecho. Estado:

1. ~~Atlas de texturas + triplanar~~ (hecho).
2. ~~AO por vértice~~ (hecho); falta SSAO de pantalla.
3. ~~Shadow map direccional~~ (hecho); falta CSM/estabilidad.
4. ~~Refracción del agua con una render target de la escena~~ (hecho en 0.8.0).
5. ~~Alpha cutout para hojas y hierba instanciada~~ (hecho en 0.8.0).
6. ~~Bloom + gradación de color~~ (hecho en 0.8.0; también FXAA).
7. ~~Normal maps y mipmaps para el atlas~~ (hecho en 0.8.0).

Límite: GLSL 100 / OpenGL 2.1–3.x. Se puede mejorar mucho, pero no esperar
calidad de motor moderno.

### B. Reescribir el renderer en Bevy/wgpu

Ventaja: PBR real, sombras, SSAO, bloom, niebla volumétrica, LOD, instancing y
postproceso de serie. Coste: reescribir mundo, mallas, fluidos, UI y controles.
Si la prioridad absoluta es la apariencia, este es el camino que da el salto de
verdad; el A se queda a medio camino.

## Orden recomendado si se continúa

1. Partir `main.rs` en módulos antes de tocar más gráficos.
2. Guardado/carga: ya existe; mantener compatibilidad al añadir campos.
3. SSAO de pantalla y CSM para las sombras (lo que queda del bloque visual).
4. Agua con reflexión real y profundidad por color (la refracción screen-space
   ya está en 0.8.0).
5. Más contenido jugable (puertas, ventanas, muebles, audio, crafteo).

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
- `AETHERIA_SHAPE=1` coloca una fila de bloque, losa, escalera, cuña y una escalera transitable.
- `AETHERIA_STACK=1` coloca un piso y apila dos bloques encima usando el raycast de construcción.
- `AETHERIA_SAVE=ruta` cambia el archivo de partida; `AETHERIA_CONTINUE=1` carga al arrancar; `AETHERIA_SAVETEST=1` coloca marcador, edita, guarda y sale; `AETHERIA_STARTMENU_SHOT=ruta.png` captura el menú de inicio.
- `AETHERIA_RUINS=1` imprime posiciones de ruinas/rocas; `AETHERIA_STATS=1` imprime tierra/alturas/spawn.
- `AETHERIA_LAVATEST=1` vierte lava en agua natural; `AETHERIA_MIXTEST=1` junta agua y lava; `AETHERIA_NOWATER=1` oculta el agua para aislar artefactos.
- `AETHERIA_BUCKETTEST=1` vierte una carga a los pies, deja la cubeta a 0/8 y prueba la recarga conservativa desde el charco; `AETHERIA_WATERPIT=1` excava una cuenca y vierte en el borde; `AETHERIA_WATERFALL=1` crea un montículo y vierte agua encima; `AETHERIA_FLUIDDEBUG=1` imprime el volumen cargado en m³.
- `AETHERIA_NOBLOOM=1` desactiva bloom/blur (mantiene FXAA y grading); `AETHERIA_NOGRASS=1` y `AETHERIA_NOTREES=1` aíslan la vegetación para depurar el alpha; `AETHERIA_ATLASVIEW=1` dibuja el atlas empaquetado; `AETHERIA_ATLAS_PNG` y `AETHERIA_ATLAS_MIP_PNG` exportan las dos mitades.
- `AETHERIA_FLAT=1` fuerza el mundo plano para capturas de construcción.
- `AETHERIA_NOSHADOW=1` desactiva las sombras desde el arranque.
- `AETHERIA_SHADOWVIEW=1` dibuja el shadow map empaquetado en una esquina.
- `AETHERIA_SHADOWDEBUG=1` pinta el factor de sombra; `=2` la proyección;
  `=3` la profundidad desempaquetada.
- `AETHERIA_ATLAS_PNG=ruta.png` exporta el atlas generado para inspeccionarlo.
- `FLAT_WORLD` ya no existe: es `settings.flat_world` (Ajustes → Mundo).
- La build se muestra en HUD, menú e inventario para detectar binarios viejos.
