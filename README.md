# AETHERIA

Un videojuego de exploración, excavación y construcción en **Rust**, inspirado en la libertad de Minecraft pero con **terreno continuo y suave**: nada de cubos. El mundo es un campo de densidad que se modela con *marching tetrahedra*, así que las colinas, acantilados, cuevas, playas y árboles son superficies orgánicas.

Todo el aspecto visual está hecho con **shaders GLSL incluidos en el propio binario** (no hace falta descargar texturas ni assets): cielo procedural con nubes, sol, luna y estrellas; terreno con iluminación, niebla atmosférica y grano procedural; agua animada con reflexión y espuma.

El terreno sigue siendo orgánico, pero para **construir casas** hay herramientas de bloque de 1 m, tejado inclinado y paredes/pisos rectos, con madera de tablones y uniones limpias.

La build **0.5.1-construccion** añadió geometría y construcción: piezas con **bordes biselados**, **losas** de media altura, **escaleras transitables**, rampas con **colisión escalonada**, colisionadores derivados de cada pieza y **deshacer** con `Z`. Todo ello sobre el pipeline visual de la 0.4: **atlas de materiales procedural**, mapeado triplanar, **oclusión ambiental horneada**, **sombras direccionales con PCF**, hierba animada con viento, sombras de contacto y viñeta cinematográfica.

La build **0.6.0-juego** añadió la capa de juego: **menú de inicio** con Nueva partida / Continuar / Salir, **guardado y carga** en `savegame.aeth`, **pausa** con Tab/Esc y botones de guardar, cargar y salir al menú. El guardado conserva ajustes, jugador, inventario, piezas, árboles, ediciones del terreno y el estado del agua.

La build **0.7.0-mundo** añade contenido de mundo: **biomas** (llanura, bosque, desierto, nieve, montaña y playa), **ríos y canales** que se llenan con el agua del mar, **picos nevados**, **ruinas de piedra** horneadas en el terreno, **rocas y afloramientos de cristal**, y **vetas de cristal/obsidiana** bajo tierra. Todo se genera de forma determinista a partir de la semilla.

La build **0.7.1-agua** corrigió la interacción con el agua natural: la **lava vertida en mar/ríos se solidifica** al instante; el agua de cubeta vertida en el mar/río se **funde** con el agua natural; los contactos agua-lava eliminan los fluidos y partículas locales, dejan **piedra** (obsidiana solo en lava profunda) y generan **vapor**; y el terreno construido dentro del agua seca las columnas anegadas para que la lámina no quede atravesada.

La build **0.7.2-agua** introdujo la cubeta **finita** (**8 cargas de agua** y **4 de lava**) y el guardado de los charcos locales. La **0.7.3-agua** corrigió el agua invisible: los vertidos finos dejaban suelos `NaN` y la malla no se dibujaba.

La build **0.7.4-agua** arregla la **física y el aspecto** del agua. Cada vertido reparte un volumen real (1,2 m³ de agua / 0,9 m³ de lava) con las unidades correctas; el agua **cae** con un chorro visible, salpica al impactar, **fluye hacia abajo**, llena huecos y **se adapta a la forma del terreno** en vez de quedarse como una lámina flotante. La recarga de la cubeta es **conservativa**: solo se recupera agua de tus propios charcos, extrayendo 1,2 m³ del charco (el nivel baja); el mar/río **no** recarga y la lava no se recarga.

La build **0.9.0-pruebas** hace que las cubetas y el agua sean infinitas en modo de pruebas (`BUCKETS_INFINITE`), el agua se **pierde** al caer al vacío o salir del área simulada, el charco ya no forma mosaicos, hay **13 materiales** en la barra (nuevos: ladrillo, hielo y grava), y se mejoran sombras (PCF 4×4 y offset por normal) y árboles (más hojas). Las reglas completas están en `docs/REGLAS.md`.

La build **0.8.0-visual** cierra el pipeline de render que quedaba pendiente en macroquad: **hojas y hierba con alpha cutout** en cards (las hojas ya no son elipsoides opacos), **mapas de normales** derivados del atlas y **mipmaps empaquetados** para reducir el aliasing a distancia, **bloom + FXAA + gradación de color** sobre una render target de escena y **refracción screen-space del agua** usando una copia opaca de la escena. El bloom se puede apagar desde **Ajustes → Gráficos**; el save v3 guarda esa preferencia.

![Vista del mundo natural: biomas, río, nieve y ruinas](docs/mundo-dia.png)

![Ruina de piedra con puerta y pico nevado al fondo](docs/ruinas.png)

> **Mundo natural por defecto.** El modo plano sigue disponible como opción de
> pruebas en **Ajustes → Mundo → MUNDO PLANO**; al activarlo y aplicar se genera
> una llanura sin colinas ni agua, con árboles de malla.

## Características

- Mundo finito de **256 × 96 × 256** bloques de densidad, dividido en chunks de 16³ que se modelan y descargan de forma incremental.
- Terreno generado con ruido de valor determinista propio: continentes, colinas, crestas, cuevas, overhangs, playas, nieve y bosques.
- **Biomas**: llanura, bosque, desierto, nieve, montaña y playa. Cambian el material de superficie, el tinte de la hierba y la densidad de árboles. El bioma se cachea por columna (65.536 celdas) para que el mallado no recalcule ruido por vértice.
- **Ríos y canales**: una red de ruido con *domain warp* rebaja el terreno hasta un cauce por debajo del nivel del mar. El agua del mar llena el canal automáticamente, así que hay ríos transitables y navegables que atraviesan el paisaje.
- **Picos nevados**: por encima de la línea de nieve el terreno pasa a nieve y piedra; los picos más altos quedan blancos y se ven desde lejos.
- **Ruinas**: casas y torres de piedra en ruinas, con puertas, ventanas, techos agujereados y escombros, horneadas en el campo de densidad. Son excavables con el pincel y no flotan: se asientan en el terreno.
- **Rocas y afloramientos**: bloques de piedra y cristal repartidos por el paisaje. El cristal brilla y se puede minar.
- **Vetas subterráneas**: cristal y obsidiana escondidos en la piedra profunda; aparecen al excavar cuevas o túneles.
- **Edición libre**: excava y coloca materia con un pincel esférico de radio ajustable. Los cambios se hornean en el campo de densidad y se remallan por chunks.
- **Construcción precisa**: **Bloque** (`B`) coloca cubos de 1 m alineados a una rejilla de medio metro; **Losa** (`L`) coloca una pieza de media altura para techos, escalones y aleros; **Escalera** (`K`) coloca una escalera de cuatro peldaños que se orienta con `R`; **Tejado** (`T`) coloca una cuña inclinada para tejados a dos aguas y rampas. **Pared** y **Piso** siguen disponibles para piezas grandes de 4 m. Clic izquierdo retira una pieza y devuelve su materia; `Z` deshace el último cambio.
- **Bordes biselados**: cada pieza de caja tiene un chaflán de ~2 cm que separa visualmente los bloques y atrapa la luz. Ya no son cubos perfectos de plástico.
- **Apunta a lo construido**: el rayo de colocación también comprueba las piezas, no solo el terreno. Puedes poner un bloque **encima de un piso, una pared o otro bloque**; el bloque se apoya en la cara exacta y se apila sin hundirse. Clic izquierdo retira la pieza apuntada.
- **Colisión real de construcción**: las escaleras y las cuñas generan varios colisionadores AABB escalonados, así que el jugador puede **subir escaleras y rampas** con el step-up existente. Los colisionadores se derivan de las piezas (ya no hay listas paralelas frágiles).
- **Menú de inicio**: pantalla de título con **NUEVA PARTIDA**, **CONTINUAR PARTIDA** (si hay guardado) y **SALIR**. Teclas `N`, `C` y `Esc`; el botón de continuar se desactiva si no hay `savegame.aeth`.
- **Guardado y carga**: `savegame.aeth` guarda ajustes, semilla, hora, jugador, inventario, piezas, árboles talados/plantados, registro de ediciones del pincel y la máscara de agua. El mundo no se serializa entero: se regenera de forma determinista y se **reproducen las ediciones**.
- **Pausa y menú de partida**: `Tab`/`Esc` congela el tiempo y abre Ajustes. En la pestaña **JUEGO** están **GUARDAR PARTIDA**, **CARGAR PARTIDA** y **SALIR AL MENU**. Salir al menú guarda automáticamente.
- **Piezas y fluidos como items separados**: en el inventario aparecen **Pincel**, **Bloque**, **Losa**, **Escalera**, **Tejado**, **Pared**, **Piso**, **Arbol**, **Cubeta de agua** y **Cubeta de lava** en su propia sección. Usan la materia seleccionada, tienen vista previa y colisión.
- **Cubeta de agua con física**: el agua refracta la escena, cae con un chorro visible, salpica, se escurre y se extiende por el terreno, se asienta y se drena hacia huecos o zonas más bajas. Si excavas debajo, la simulación recalcula el fondo y el agua vuelve a fluir. **Carga finita**: `8/8`; cada vertido usa 1 carga y un volumen de 1,2 m³; se recarga **solo en tus propios charcos** (0,7 s por carga) y la recarga **extrae 1,2 m³ del charco**. El mar/río no recarga. El charco se guarda en la partida.
- **Cubeta de lava con física**: usa la misma simulación que el agua, pero es más viscosa: fluye más despacio, se extiende menos y queda más espesa. Tiene shader propio de vetas incandescentes. **Carga finita**: `4/4`; cada vertido usa 1 carga y 0,9 m³; no se recarga.
- **Agua + lava**: cuando ambas se tocan, la zona de contacto se convierte en **piedra** (u **obsidiana** si la lava es profunda), se retiran los fluidos y partículas locales, se secan las columnas de agua natural que la piedra atraviesa y se genera **vapor**. 
- **Lava en el mar/río**: verter lava sobre agua natural **no crea una cubeta flotante**: se solidifica inmediatamente en una plataforma de piedra. La lava que fluye desde la orilla también se solidifica al entrar en una columna mojada, aunque su superficie quede por encima del agua.
- **Agua de cubeta en el mar/río**: se **fusiona** con el agua natural en vez de crear una segunda lámina local; si se vierte en tierra, la simulación local sigue funcionando y se seca al llegar al mar.
- **Árboles realistas y talables**: troncos, ramas y racimos de hojas modelados con mallas suaves de más polígonos. Se pueden **minar con clic izquierdo** para obtener Madera/Hojas y **plantar** con la herramienta Arbol y clic derecho.
- **Más polígonos y detalle**: el terreno subdivide aproximadamente un 66% de sus triángulos para suavizar siluetas e iluminación; los árboles usan más segmentos.
- **Atlas de materiales procedural**: se genera al arrancar un atlas 4×4 con tierra, hierba, piedra, arena, nieve, arcilla, corteza, hojas, cristal, obsidiana, tablones y dos tiles de vegetación con alpha. La textura empaqueta **color + mip** (1024×512); el shader muestrea el color en **triplanar** (X/Y/Z) y usa el mip a distancia. No hay texturas externas.
- **Oclusión ambiental horneada**: cada vértice del terreno sondea el campo de densidad en cinco direcciones y oscurece cuevas, aleros y esquinas interiores.
- **Sombras direccionales**: un *shadow map* de 2048² desde el sol con filtrado PCF 3×3. Los árboles, el terreno y las piezas proyectan y reciben sombra. Se puede desactivar en Gráficos.
- **Hierba animada**: matas de hierba de doble cara alrededor del jugador, con viento en el vertex shader y altura degradada en el borde del parche. Se puede desactivar.
- **Sombras de contacto**: discos suaves bajo árboles y piezas para que nada parezca flotar cuando las sombras direccionales están apagadas.
- **Viñeta y atmósfera**: oscurecimiento cinematográfico de bordes, activable desde Gráficos.
- **Madera de tablones**: las piezas de madera usan el tile de tablones del atlas más un patrón de tablas, juntas y veta por tabla. No hay texturas externas: todo se genera en código.
- **Vegetación alpha cutout**: la hierba son cards cruzadas con una textura procedural de briznas y **alpha test**; las copas de los árboles son cards de hojas con huecos reales. La silueta ya no es un elipsoide opaco y los bordes se recortan contra el cielo.
- **Mapas de normales y mipmaps**: el atlas incluye una mitad de color y otra prefiltrada (mip). El shader deriva normales suaves del relieve del material y las mezcla con la geometría; a distancia usa el mip para evitar parpadeo. La sombra direccional también respeta el alpha de las hojas.
- **Bloom, FXAA y gradación**: la escena 3D se renderiza a una textura; luego se hace un *bright pass*, un blur gaussiano separable a 1/4 de resolución, FXAA y una gradación suave de saturación/contraste. El HUD y los menús se dibujan después, sin bloom. Se puede desactivar con **Ajustes → Gráficos → BLOOM Y POSTPROCESO** o `AETHERIA_NOBLOOM=1`.
- **Pincel restringido**: Madera y Hojas no se colocan con el pincel esférico (quedaban como bolas raras). Se construyen con Bloque/Tejado/Pared/Piso o se plantan como árbol.
- **Agua sin mosaico**: las ondulaciones usan ruido continuo, no una rejilla de hashes; las láminas grandes ya no muestran cuadros.
- **Rueda de herramientas** (`G`): menú circular de 8 sectores con Pincel, Bloque, Losa, Escalera, Tejado, Pared, Piso y Arbol. Las cubetas de agua/lava quedan solo en el inventario.
- **Materias infinitas por ahora** (modo de prueba): la hotbar y el inventario muestran `inf`; las **cubetas de agua/lava son finitas** y muestran su carga (`8/8`, `4/4`).
- **Inventario de 10 espacios**: teclas `1`…`9` y `0` (el `0` es el décimo espacio). Incluye tierra, hierba, piedra, arena, nieve, arcilla, madera, hojas, cristal y obsidiana.
- **Pantalla de inventario** (`E`): los 10 espacios de materia en grande, más la sección de herramientas **Pincel / Bloque / Losa / Escalera / Tejado / Pared / Piso / Arbol / Cubeta de agua / Cubeta de lava**, en tarjetas 5×2 con contadores.
- **Menú de ajustes** (`Tab` / `Esc`): panel con pestañas **MUNDO**, **GRAFICOS** y **JUEGO**, secciones, tarjetas y controles agrupados. En Gráficos están los interruptores de **SOMBRAS DIRECCIONALES**, **HIERBA Y MATORRALES** y **VIÑETA CINEMATICA**.
- **Jugador visible con cámara en tercera persona**: un avatar suave (cabeza, torso, brazos y piernas con animación al caminar) y cámara por encima del hombro. Por ahora el juego arranca en **primera persona**; `F5` activa la tercera persona con el avatar.
- Física de jugador con colisiones contra el campo de densidad, salto, sprint, natación y vuelo.
- **Agua con volumen real**: el agua solo se dibuja donde existe. Un agujero seco ya no muestra agua aunque baje por debajo del nivel del mar; si el hueco conecta de verdad con el mar, el agua se drena hacia él, lo rellena y salpica.
- **Efectos de agua**: olas y espuma en la superficie, salpicaduras al entrar o nadar, y cortinas de gotas mientras un hueco se está inundando.
- Interfaz en español, con hotbar, brújula de estado, mensajes y modo depuración (`F3`).

![Casa de madera construida con bloques biselados y tejado](docs/casa.png)

![Bloque biselado, losa, escalera, tejado y rampa](docs/formas.png)

![Bloques apilados sobre un piso construido](docs/apilar.png)

![Piezas rectas: paredes y pisos](docs/piezas.png)

![Árboles con copas alpha cutout](docs/arboles.png)

![Hierba con cards alpha cutout y sombras de hojas recortadas](docs/hierba.png)

![Escena con bloom, FXAA y gradación de color](docs/bloom.png)

![Agua y lava con física: cubeta finita, chorro de caída y charcos visibles](docs/fluidos.png)

![Agua cayendo por un montículo y adaptándose a la forma del terreno](docs/agua-cascada.png)

![Lava vertida en el agua natural: se solidifica en piedra](docs/agua-lava.png)

![Contacto local agua-lava: piedra y vapor, sin artefactos](docs/agua-lava-tierra.png)

![Rueda de herramientas](docs/rueda.png)

![Menú de inicio: nueva partida o continuar](docs/menu-inicio.png)

![Partida cargada desde savegame.aeth](docs/continuar.png)

![Pausa: tiempo, guardar, cargar y salir al menú](docs/menu-juego.png)

![Menú de control del mundo](docs/menu-mundo.png)

![Ajustes de gráficos: sombras, hierba, viñeta y bloom](docs/menu-graficos.png)

![Inventario de 10 espacios + herramientas y fluidos](docs/inventario.png)

![Filtración y salpicaduras](docs/agua.png)

## Requisitos

- Rust estable (probado con 1.95 y 1.100). Si usas rustup, configura primero un
  toolchain: `rustup default stable`.
- Un enlazador de C (`cc`/gcc). En NixOS, `run.sh` lo aporta automáticamente
  con `nix-shell -p gcc`.
- Linux con OpenGL 2.1+ (macroquad usa GLSL 100). En Wayland/X11 funciona a través de X11.
- En NixOS hacen falta las bibliotecas de X11/OpenGL en el entorno de ejecución (ver abajo).

## Cómo ejecutar

En **NixOS** (el entorno de este proyecto) usa el script incluido:

```bash
cd voxel-realms
./run.sh
```

El script:

1. Compila con tu `cargo`/rustup.
2. Si no encuentra `cc`, compila dentro de `nix-shell -p gcc`.
3. Añade `libX11`, `libGL`, Mesa, etc. al `LD_LIBRARY_PATH` antes de ejecutar,
   porque macroquad las carga con `dlopen`.

La primera compilación tarda un poco; después el juego arranca en unos segundos.

En otras distribuciones (o si ya tienes gcc y las librerías gráficas):

```bash
rustup default stable
cargo run --release
```

Si prefieres compilar y ejecutar el binario por separado:

```bash
cargo build --release
./target/release/voxel-realms
```

## Controles

| Acción | Tecla / botón |
| --- | --- |
| Mover | `W` `A` `S` `D` |
| Saltar / subir volando | `Espacio` |
| Bajar volando | `Ctrl` o `C` |
| Correr | `Shift` |
| Activar/desactivar vuelo | `F` |
| Cambiar cámara (tercera/primera persona) | `F5` |
| Invertir ejes del ratón (X/Y) | Menú → **INVERTIR X/Y** |
| Excavar / talar arboles / retirar una pieza construida | Clic izquierdo |
| Colocar materia / pieza / verter fluido / plantar arbol | Clic derecho |
| Herramienta Bloque (cubo de 1 m) | `B` |
| Herramienta Losa (media altura) | `L` |
| Herramienta Escalera (cuatro peldaños) | `K` |
| Herramienta Tejado (cuña inclinada) | `T` |
| Herramienta Pincel (esfera de materia) | `V` |
| Rueda de herramientas (Pincel / Bloque / Losa / Escalera / Tejado / Pared / Piso / Arbol) | `G` |
| Rotar la pieza 90° / orientar escalera o pendiente | `R` |
| Deshacer el último cambio de construcción | `Z` |
| Elegir espacio del inventario | `1`…`9` y `0` (décimo) |
| Abrir/cerrar inventario | `E` |
| Cambiar de espacio | Rueda del ratón |
| Menú de ajustes / pausa | `Tab` o `Esc` |
| Guardar rápido | `Ctrl` + `S` |
| Guardar / cargar / salir al menú | Pausa → pestaña **JUEGO** |
| Menú de inicio: nueva / continuar / salir | `N` / `C` / `Esc` |
| Depuración (coordenadas, chunks, objetivo) | `F3` |

Al arrancar, el jugador está en **primera persona**; `F5` activa la tercera persona (con avatar). Todos los items son **infinitos** por ahora. Dentro del menú, arrastra los deslizadores con el ratón. **APLICAR Y REGENERAR** reconstruye el mundo con la nueva semilla/parámetros; **VOLVER A LA SUPERFICIE** reubica al jugador en el spawn.

## Estructura del proyecto

```
voxel-realms/
├── Cargo.toml
├── run.sh                 # lanzador para NixOS
├── shaders/
│   ├── terrain.vert/.frag # terreno, iluminación, niebla y detalle procedural
│   ├── water.vert/.frag   # agua animada con Fresnel y espuma
│   ├── lava.vert/.frag    # lava incandescente procedural
│   ├── splash.vert/.frag  # partículas de salpicaduras
│   └── sky.vert/.frag     # cielo, sol, luna, estrellas y nubes
├── src/
│   ├── main.rs            # bucle principal, carga, menú, HUD, uniformes
│   ├── world.rs           # densidad, generación, ruido, raycast y edición
│   ├── mesher.rs          # marching tetrahedra, normales suaves, AO y agua
│   ├── player.rs          # controlador FPS, física y colisiones
│   ├── inventory.rs       # sustancias y hotbar de 10 espacios
│   └── ui.rs              # UI inmediata: paneles, botones, sliders
└── docs/                  # capturas de ejemplo
```

## Detalles técnicos

- **Campo de densidad escalar** con valores positivos dentro de la materia y negativos en el aire. La superficie se extrae con marching tetrahedra (6 tetraedros por celda), lo que elimina las caras cuadradas y produce mallas cerradas entre chunks.
- Las **normales se calculan por gradiente** del campo y se interpolan, de modo que la iluminación es suave. También se estima oclusión ambiental por vértice.
- El renderizado usa tres `Material` de macroquad con shaders propios; los uniformes de sol, cielo, niebla, agua y exposición se actualizan cada fotograma.
- El agua es una malla de gran extensión desplazada en el vertex shader y coloreada en el fragment shader. Las olas, la espuma y el brillo del sol también se calculan ahí.
- Las **salpicaduras y filtraciones** usan un sistema de partículas propio (billboards en diamante con material y shader dedicados). Al excavar se hace una búsqueda local en 3D: si el hueco nuevo conecta por aire con una columna inundada, esa columna pasa a ser agua, se reconstruye la malla de agua y cae una cortina de gotas hasta el fondo. Si no hay conexión real, no aparece nada.
- La malla de agua solo cubre columnas con agua (más una falda de 4 m bajo las playas, oculta por el terreno y recortada en las columnas editadas). Así la orilla se ve suave y los agujeros secos quedan completamente secos.
- El **modo plano** (opcional en Ajustes → Mundo) rellena el campo de densidad con un plano constante y asigna hierba/tierra/piedra por profundidad; el agua y el relieve natural se desactivan; los árboles se colocan como mallas sobre la llanura.
- **Biomas** (`World::biome_at`): se clasifican por altura, temperatura y humedad con `fbm2`, y se cachean en `biomes: Vec<Biome>` por columna. La superficie usa arena/arcilla en desierto/playa, nieve/piedra en altura y hierba en llanura/bosque; el mesher tiñe la hierba según el bioma.
- **Ríos**: `terrain_height` se modula con `warp + fbm2`; un `smoothstep` estrecho define el cauce, que se rebaja hasta `sea - 1.35`. La máscara de agua existente lo rellena y el agua se malla como el mar.
- **Ruinas y rocas**: `generate_ruins` y `generate_boulders` escriben densidad alta (10–12) y sustancia en el campo. Las ruinas tienen puerta, ventanas, techos con agujeros y escombros; `ruin_mask` evita que los árboles crezcan dentro. Al ser densidad, se pueden excavar con el pincel.
- **Vetas**: en la generación de sustancias, la piedra profunda puede convertirse en cristal u obsidiana según `fbm3`, visible al abrir cuevas o minar.
- **Compatibilidad de partidas**: al cargar, el agua del mar/ríos se regenera y solo se sobrescriben las columnas editadas; los árboles se emparejan por posición+semilla en vez de por índice, así que un cambio de generación no corrompe la partida.
- Las **piezas de caja** se mallan con caras interiores y un **chaflán de ~2 cm** en las 12 aristas y 8 esquinas. El bisel atrapa la luz, separa bloques apilados y evita el aspecto de cubo perfecto; el collider sigue siendo AABB.
- El **avatar** se construye con elipsoides animados y se ilumina con el mismo shader del terreno. La cámara por encima del hombro hace un *raycast* hacia atrás para acercarse cuando hay una pared y no atravesar el mundo; el punto de mira y la excavación usan el rayo de la cámara.
- El **agua de cubeta** usa una simulación local de altura en una rejilla de 96×96 celdas de 0.25 m. Cada celda guarda profundidad y altura del terreno; el agua se transfiere a los vecinos más bajos, conserva el volumen, se asienta con una profundidad mínima y vuelve a fluir si se excava debajo (se invalidan las alturas). La profundidad se mide en metros por celda y el volumen del vertido se divide por el **área real** de la huella (`cells * SIM_CELL²`), no solo por el número de celdas. Se malla como una lámina que sigue el terreno, con desvanecimiento alfa en el borde y paredes laterales que bajan hasta el suelo vecino cuando hay un desnivel.
- La **lava de cubeta** reutiliza la simulación de fluidos con parámetros de viscosidad: menos iteraciones, menor caudal, mayor profundidad mínima y borde más opaco. Se dibuja con su material procedural incandescente.
- Los **árboles** son una malla independiente por árbol (cilindros para tronco y ramas, cards con alpha para el follaje), con culling por distancia. Al no formar parte del campo de densidad, no se ven como bolas voxelizadas.
- **Contacto agua-lava**: `resolve_fluid_contacts` detecta pares locales y también lava que ha entrado en una **columna natural mojada** (mar/río). `lava_solidify` crea una esfera de densidad de piedra (u obsidiana si la lava es profunda), registra la edición, retira los fluidos y partículas locales, reconstruye sus mallas y seca las columnas de agua que la piedra atraviesa. Se emite vapor.
- **Vertido de cubetas en agua natural**: `fluid_surface` coloca el vertido en la **superficie del agua** (no en el fondo). La lava se solidifica al instante; el agua se fusiona con el mar/río. `FluidSim::merge_natural` elimina agua local que queda a/bajo el nivel del mar en una columna mojada, evitando láminas duplicadas.
- **Lava que fluye desde la orilla**: el chequeo natural usa el **fondo** de la celda, no solo la superficie; si la lava está sobre un cauce por debajo del mar, solidifica aunque su parte superior quede por encima del agua.
- **Cubeta finita**: `Game.water_charges`/`lava_charges` limitan los vertidos a 8/4. `FluidSim::add_fluid(target, total_volume)` reparte el volumen del vertido entre las celdas del radio en vez de sumar una profundidad fija a cada una. `update_bucket_refill` solo recarga desde un `FluidSim` local con al menos 1,2 m³ y `take_volume` resta ese volumen del charco; la lava no se recarga. El agua natural no se usa como fuente de recarga.
- **Persistencia de fluidos**: el save v3 guarda cargas, `ox/oz`, profundidad y alturas de suelo de cada `FluidSim`, y el toggle de bloom. Al cargar se reconstruyen, se calculan los suelos que falten y se remallan. Los saves v1/v2 siguen cargando con cargas por defecto, sin fluidos locales y con bloom activo.
- **Agua fina visible**: `FluidSim::step` calcula `ensure_floor` para toda celda con agua > 4 mm, aunque su profundidad sea menor que `min_depth` (esas celdas no fluyen, pero deben renderizarse). Sin eso los vértices usaban `NaN` y el charco era invisible; es el bug corregido en 0.7.3.
- **Física 0.7.4**: el aplanado global solo se aplica si la superficie varía menos de 8 cm; antes promediaba todo el charco y podía dejarlo bajo el terreno o flotando. `flow_drops` detecta desniveles de más de 45 cm, dibuja una cortina vertical y emite gotas; `take_volume` mantiene la conservación al recargar. El chorro del vertido se dibuja con dos cintas cruzadas y gotas, y dura ~1,1 s.
- **Vegetación 0.8.0**: `grass.rs` genera cards cruzadas con UV del tile 12 y `normal.w` codifica la altura para el viento; `build_tree_mesh` sustituye los elipsoides por cards de hojas (tile 13). El material `foliage` es double-sided y `terrain.frag` hace `discard` con el alpha del atlas. El shadow pass hace el mismo alpha test para que las sombras de las copas tengan huecos.
- **Postproceso 0.8.0**: la escena se dibuja en `scene_target`; una copia opaca va a `refract_target` antes del agua para que `water.frag` pueda refractar sin leer y escribir la misma textura; `bloom_bright.frag` extrae lo que supera 0,90, `bloom_blur.frag` hace blur separable a 1/4, y `composite.frag` mezcla bloom + FXAA + saturación/contraste. La viñeta y el lavado subacuático siguen siendo overlays 2D. `settings.bloom` se guarda en el save v3.
- Los arboles se pueden talar con un raycast contra tronco/copa y volver a plantar con la herramienta Arbol; cada arbol conserva su propia malla.
- El mallado del terreno subdivide 2 de cada 3 triángulos por su arista más larga, interpolando posición, normal y color. Eso añade ~66% de polígonos sin cambiar la forma.
- Madera y Hojas tienen `can_brush = false`: el pincel esférico no las coloca; se usan en piezas rectas o en árboles.
- `src/atlas.rs` genera el atlas procedural en CPU (ruido periódico y patrones por material). `terrain.frag` lo muestrea con proyección triplanar y un factor de contraste; a distancia se atenúa para evitar aliasing.
- `src/grass.rs` genera matas de hierba alrededor del jugador (radio 16 m) y las reconstruye al moverse más de ~3.5 m o al editar el terreno. El viento se hace en `shaders/grass.vert` usando `texcoord.x` como factor de altura.
- La sombra direccional se renderiza en `shadow_pass.vert/.frag` a un `RenderTarget` de 2048². La profundidad se empaqueta en RGBA8 para poder muestrearla como textura normal (más portable que un depth attachment); `terrain.frag` la compara con PCF 3×3.
- El AO de `mesher.rs` (`vertex_ao`) hace 5 sondeos de densidad por vértice y se hornea en el canal alfa del color.
- Los troncos usan cilindros de 14 lados y el follaje cards alpha de 4 vértices.
- La **rueda** de herramientas es un menú radial de 8 sectores (Pincel, Bloque, Losa, Escalera, Tejado, Pared, Piso, Arbol); el ratón elige la herramienta y `G`/`Esc` lo cierran.
- Los bloques se alinean a una rejilla de 0.5 m. El solape de 0.2% oculta las caras internas y el bisel añade una ranura visible entre piezas.
- La **losa** es una caja de 1×0.5×1 que se alinea a 0.25 m en vertical, pensada para techos, aleros y escalones.
- La **escalera** es un bloque de 1 m con cuatro peldaños de 0.25 m (`PieceShape::Stairs`). Su malla se genera con peldaños, contrahuellas y laterales; `R` la orienta.
- La **cuña de tejado** (`PieceShape::Wedge`) es un prisma triangular. `R` la gira en pasos de 90° para tejados a dos aguas y rampas.
- **Colisionadores derivados**: `colliders_for` convierte cajas en un AABB, y cuñas/escaleras en 4 cajas escalonadas. Así el jugador sube rampas y escaleras con el step-up existente. `rebuild_colliders` reconstruye la lista desde `structures`, sin índices paralelos.
- **Raycast de construcción**: `raycast_built_structures` recorre los colisionadores de cada pieza y devuelve punto, normal, distancia e índice. `placement_hit` elige la pieza cuando está delante del terreno; por eso se puede apuntar a pisos, paredes y bloques. En caras superiores/inferiores la Y se toma de la superficie exacta; solo X/Z se alinean a la rejilla de 0.5 m.
- **Deshacer** (`Z`): pila LIFO de acciones `Placed`/`Removed`; restaura o retira la última pieza y reconstruye malla, sombras y colisionadores.
- El inventario tiene un flag `infinite` temporal; al desactivarlo vuelven a contar las unidades de cada material.
- La generación del mundo corre en un hilo aparte y el mallado inicial se reparte en fotogramas para no congelar la ventana; el streaming posterior mantiene solo los chunks cercanos.
- La captura de pantalla para pruebas se puede activar con variables de entorno: `AETHERIA_SCREENSHOT=ruta.png`, `AETHERIA_FRAMES=N`, `AETHERIA_MENU=1`, `AETHERIA_INV=1`, `AETHERIA_WHEEL=1`, `AETHERIA_THIRD=1`, `AETHERIA_FLUIDS=1`, `AETHERIA_WATERPIT=1`, `AETHERIA_WATERFALL=1`, `AETHERIA_BUCKETTEST=1`, `AETHERIA_FLUIDDEBUG=1`, `AETHERIA_NOBLOOM=1`, `AETHERIA_NOGRASS=1`, `AETHERIA_NOTREES=1`, `AETHERIA_ATLASVIEW=1`, `AETHERIA_CAM="x,y,z,yaw,pitch"`, `AETHERIA_TIME=h`, `AETHERIA_SHAPE=1`, `AETHERIA_FLAT=1`, `AETHERIA_NOSHADOW=1`.

## Verificar la build

El HUD, el menú y el inventario muestran **`BUILD 0.9.0-pruebas`**. Si no aparece,
estás ejecutando un binario antiguo o una copia distinta. Actualiza y reconstruye:

```bash
cd voxel-realms
git pull
./run.sh
```

No uses un acceso directo a un ejecutable copiado: `run.sh` compila el código
actual antes de abrirlo.

- **Guardado** (`src/save.rs`): formato binario **v3** con cabecera `AETH`, ajustes (incluido bloom), jugador, inventario, registro de ediciones, piezas, árboles, máscara de agua, cargas/fluidos y tiempo. Lee v1/v2 con valores por defecto. No se guarda el campo de densidad completo: al cargar se regenera el mundo con la misma semilla y se **reproducen las ediciones** en orden. El archivo se escribe a `.tmp` y se renombra para evitar corrupciones.
- **Partidas**: ruta por defecto `savegame.aeth`; `AETHERIA_SAVE=ruta` la cambia. `AETHERIA_CONTINUE=1` carga directamente una partida; `AETHERIA_SAVETEST=1` coloca un marcador, edita el terreno, guarda y sale para validar el ciclo completo.
- **Menú de inicio** y **pausa**: la pantalla de título se dibuja en 2D; `N`/`C`/`Esc` y botones. La pausa reutiliza el panel de ajustes; la pestaña Juego expone guardar/cargar/salir. Salir al menú guarda automáticamente.
- **Fluidos locales**: desde el save v2 se serializan cargas, `ox/oz`, profundidad y suelo de cada `FluidSim`; los charcos de agua/lava se restauran al cargar. Las partículas (salpicaduras/vapor) son transitorias y no se guardan.

## Validación realizada

- Compilación en modo `release` sin warnings.
- Shaders validados con `glslangValidator`.
- Renderizado y capturas verificadas con Xvfb + Mesa/llvmpipe (modo software), incluyendo mundo plano, avatar en tercera persona, piezas rectas, menú, inventario y efectos de agua.
- Corregida la orientación vertical del cielo: antes el eje Y del quad de pantalla estaba invertido y las nubes aparecían abajo; ahora el cénit y las nubes quedan arriba al mirar hacia arriba o al subir la cámara.
- Inventario comprobado: 10 espacios de materia, con `0` mapeado al décimo, más las herramientas y cubetas separadas. Todos los contadores muestran `inf` en el modo de prueba.
- Primera persona por defecto; tercera persona con avatar mediante `F5`. La rueda de herramientas se abre con `G` y el inventario con `E`.
- Cubeta de agua y lava probadas: ambas caen y se extienden; la lava fluye más despacio y queda más espesa.
- Árboles de malla con tronco, ramas y follaje revisados visualmente en el mundo plano.
- Láminas grandes de agua revisadas sin el patrón de mosaico (ruido continuo y mayor profundidad mínima).
- Casa de prueba construida con 118 piezas de 1 m: suelo de piedra, muros de madera, puerta, ventanas, techo y tejado a dos aguas con cuñas. Revisada en captura (`docs/casa.png`).
- Bloques apilados comprobados sin parpadeo de caras coincidentes; la madera muestra tablones y juntas en el shader.
- Pincel bloqueado para Madera/Hojas comprobado en la lógica de colocación.
- Mallado del terreno y árboles con el aumento de polígonos compilado y validado en capturas.
- Sensibilidad por defecto: `0.1000`, con deslizador de `0.0100` a `0.3000`. El delta del ratón se usa en coordenadas normalizadas con una escala interna. El control va **natural por defecto**; marca **INVERTIR X/Y** si prefieres invertir ambos ejes.
- `cargo test --release`: 16 pruebas (mundo plano, colisión de pared, apoyo sobre piso, dirección/inversión del ratón, tres de agua, seis de construcción: escalera/cuña, rotación, subida real y raycast contra piso/lado de bloque, una de conversión volumen→profundidad del fluido finito, y dos de guardado: round-trip binario y rechazo de archivos corruptos).
- **Construcción 0.5**: bisel de cajas comprobado en captura; losa de media altura, escalera de 4 peldaños, cuña de tejado y rampa revisadas; deshacer con `Z` y retirada con clic izquierdo.
- La escalera se sube de verdad: el test `player_climbs_a_stair_block` simula 120 frames de avance y comprueba que el jugador gana altura sin teletransportarse.
- **Apilar sobre piezas**: `AETHERIA_STACK=1` coloca un piso, lanza un rayo desde arriba contra su cara superior y apila dos bloques. La captura `docs/apilar.png` lo muestra; el bloque queda apoyado en la cara exacta, sin hundirse.
- **Guardado end-to-end**: con `AETHERIA_SAVETEST=1` se colocan bloques, se excava un hueco, se guarda y se sale. Con `AETHERIA_CONTINUE=1` y el mismo `AETHERIA_SAVE` se regenera el mundo, se reproducen las ediciones y se restauran jugador, inventario y piezas; la captura `docs/continuar.png` lo muestra.
- **Menú de inicio y pausa**: capturas `docs/menu-inicio.png` y `docs/menu-juego.png`. El botón CONTINUAR solo aparece si existe `savegame.aeth`; GUARDAR/CARGAR/SALIR funcionan desde la pestaña JUEGO.
- **Guardado atómico**: el archivo se escribe como `.tmp` y se renombra; el test de corrupción rechaza cabeceras y versiones inválidas.
- **Mundo 0.7**: biomas, río/canal, pico nevado, ruinas, rocas y vetas revisados en `docs/mundo-dia.png` y `docs/ruinas.png`. Estadística del mundo por defecto: **66,6% tierra**, alturas `24,5..49,8`, mar `30`.
- **Partida natural 0.7**: se guardó una partida en el mundo natural, se continuó y se comprobó que los bloques, el jugador y la nueva generación (ríos/nieve) conviven; captura `docs/continuar.png`. Los árboles se emparejan por posición+semilla y el agua solo se sobrescribe en columnas editadas.
- `AETHERIA_RUINS=1` imprime las posiciones de ruinas y rocas durante la generación; útil para inspeccionarlas con `AETHERIA_CAM`.
- **Agua 0.7.1**: `AETHERIA_LAVATEST=1` vierte lava en una columna marina y comprueba que aparece una plataforma de piedra, no lava flotante; captura `docs/agua-lava.png`.
- **Contacto local**: `AETHERIA_MIXTEST=1` vierte agua y lava en el mismo punto; la captura `docs/agua-lava-tierra.png` muestra piedra y vapor sin el brillo cian del obsidiano superficial. Se verificó también con `AETHERIA_NOWATER=1` para descartar que las líneas fueran agua.
- La lava que fluye desde la orilla, el agua de cubeta vertida en el mar y el terreno construido dentro del agua se probaron con los helpers anteriores; el agua local se fusiona y las columnas secas se actualizan.
- **Cubeta finita 0.7.2–0.7.4**: inventario con `8/8` de agua y `4/4` de lava. `AETHERIA_BUCKETTEST=1` vierte una carga a los pies, deja la cubeta en `0/8` y comprueba la recarga conservativa: al cabo de 0,7 s el contador sube a `1/8` y el charco pierde 1,2 m³. El agua natural y la lava no recargan.
- **Persistencia de fluidos**: `AETHERIA_SAVETEST=1` vierte una cubeta y guarda; al continuar, `AETHERIA_FLUIDDEBUG=1` imprime `loaded fluids 1 volume 1.200 m3`, y el charco se reconstruye desde el save v3.
- **Charcos finitos visibles**: `AETHERIA_FLUIDS=1` en el mundo plano muestra un charco de agua, uno de lava y el chorro de caída; `AETHERIA_FLUIDDEBUG=1` confirma `volume 1.200 m3` y `0.900 m3`. La captura `docs/fluidos.png` corresponde a esta prueba.
- **Física 0.7.4**: `AETHERIA_WATERFALL=1` construye un montículo de piedra y vierte 2,4 m³; el agua corre por la ladera y forma un charco alrededor. `AETHERIA_WATERPIT=1` excava una cuenca y vierte en el borde; el agua se derrama y cae dentro. Capturas `docs/fluidos.png` y `docs/agua-cascada.png`.
- **Bug 0.7.2 corregido**: con vertidos de 1,2 m³ el agua quedaba por debajo de `min_depth`, no se calculaba el suelo y la malla era invisible. Ahora se ve desde el primer vertido.
- **Vegetación 0.8.0**: `AETHERIA_FLAT=1` muestra cards de hierba con alpha y copas de árbol con huecos; las sombras de las hojas también se recortan. `docs/hierba.png` y `docs/arboles.png` corresponden a esta prueba.
- **Postproceso 0.8.0**: `AETHERIA_NOBLOOM=1` permite comparar la escena con y sin bloom; la captura `docs/bloom.png` muestra el resultado con bloom y FXAA. El toggle **BLOOM Y POSTPROCESO** de Gráficos se guarda y se recupera al cargar.
- **Refracción 0.8.0**: el agua copia la escena opaca a `refract_target` y la muestrea con un offset por normal; `AETHERIA_NOWATER=1` sirve para comparar con y sin agua. La refracción es sutil para no teñir el agua de gris.
- **Save v3**: se guarda el toggle de bloom además de las cargas y fluidos; los saves v1/v2 siguen cargando con bloom activo por defecto.
- El raycast de construcción se prueba con un rayo vertical al piso (normal +Y) y otro horizontal al lateral de un bloque (normal +X).
- Contacto agua-lava probado visualmente: genera piedra y obsidiana y retira los fluidos del punto de contacto.
- Arboles: plantado y selección mediante raycast comprobados; se pueden talar y dan Madera/Hojas.
- **Pipeline visual 0.4** comprobado en capturas: atlas procedural visible en hierba, arena, piedra y madera; sombras de árboles y casa sobre el terreno; hierba con viento; viñeta; y los tres interruptores de Gráficos funcionando.
- El shadow map empaqueta la profundidad en RGBA8 y usa PCF 3×3; se verificó con una vista de depuración (`AETHERIA_SHADOWVIEW=1`) y un modo de sombra plana (`AETHERIA_SHADOWDEBUG=1`).
- Rendimiento de referencia en software (llvmpipe, 1280×720): ~10–16 FPS con sombras y hierba, ~22 FPS con ambas desactivadas. En GPU dedicada el coste del shadow map es mucho menor; el usuario puede apagar sombras/hierba desde Gráficos.

## Licencia

AETHERIA se distribuye bajo la [Apache License 2.0](LICENSE).

Copyright 2026 artekcl9-glitch.

## Traspaso técnico

El estado del proyecto, lo que falta y el orden recomendado para continuar
están en [`HANDOVER.md`](HANDOVER.md).
