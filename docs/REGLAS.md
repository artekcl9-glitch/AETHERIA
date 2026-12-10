# AETHERIA: reglas de funcionamiento

Este documento fija cómo debe comportarse cada sistema y qué casos límite
cubre. Si el código y una regla no coinciden, la regla manda y el código se
corrige. Cuando se cambie un sistema, actualiza también su sección.

Build de referencia: `0.9.0-pruebas`.

---

## 1. Agua (fluidos locales)

Cada cubeta crea o amplía un `FluidSim`: una rejilla de 96×96 celdas de 0,25 m
(24 m × 24 m) con profundidad (m) y altura de suelo por celda.

### 1.1 Volumen
- Un vertido de agua añade **1,2 m³**; un vertido de lava, **0,9 m³**.
- La profundidad se reparte sobre la huella: `profundidad = volumen / (celdas × 0,25²)`.
- El volumen **solo** puede bajar por una causa física: drenaje hacia el vacío,
  drenaje por el borde de la simulación, o recarga de la cubeta (sección 2).
  Nunca se crea agua de la nada.

### 1.2 Flujo
- El agua pasa a los vecinos con menor altura de superficie (suelo + profundidad).
- Una lámina fina (≥ 4 mm) sigue fluyendo: no hay un umbral duro que
  congele el agua en cuadros (era el "mosaico").
- Un charco que sube de altura pierde el sobrante hacia abajo hasta nivelarse.
- Una excavación bajo el agua recalcula el suelo y el agua vuelve a fluir.

### 1.3 Pérdida de agua (la regla pedida: el agua puede perderse)
- **Vacío:** si una celda tiene suelo sólido a menos de 1,5 m de altura, o no
  tiene suelo, el agua de esa celda se drena rápido (≈ 6 /s).
- **Borde:** la celda del borde de la simulación se drena lento (≈ 0,9 /s).
  Es la única manera de que un charco muy grande salga del área simulada.
- Un agua sin salida (charco en fosa cerrada) no pierde nada: se conserva.

### 1.4 Mar y ríos naturales
- El mar, los ríos y los lagos naturales son agua de paisaje **estática** al
  nivel del mar. No fluyen ni se consumen.
- Un vertido en el mar o río **se une** al agua natural (gasta una carga y no
  crea charco local).
- Un charco local que cae por debajo del nivel del mar en una columna mojada
  se **fusiona** y desaparece (`merge_natural`), para no duplicar láminas.

### 1.5 Lava
- Lava sobre agua natural (mar, río) **se solidifica** en piedra; no crea
  charco. Obsidiana solo si la lava es profunda (> 1,2 m).
- Lava y agua en contacto local: piedra (u obsidiana), vapor, y se retiran los
  fluidos de la zona.
- La lava fluye más despacio y se extiende menos que el agua.

### 1.6 Visual del agua
- Superficie con refracción screen-space, olas y espuma.
- La orilla es un degradado de alfa según la profundidad suavizada, no un borde
  de celda.
- Un desnivel de más de 45 cm produce una cortina y gotas (`flow_drops`).
- Un vertido de agua muestra un chorro durante ~1 s.

---

## 2. Cubetas

- **Modo de prueba:** `BUCKETS_INFINITE = true` en `src/main.rs`. Las cubetas
  no gastan carga y muestran `inf`.
- **Modo real** (`BUCKETS_INFINITE = false`):
  - Agua: 8 cargas. Lava: 4 cargas.
  - Cada vertido gasta 1 carga, incluso si el vertido cae en el mar.
  - El agua se recarga **solo** desde un charco local con al menos 1,2 m³ bajo
    el jugador (0,7 s por carga). La recarga **extrae** 1,2 m³ del charco.
  - El mar y los ríos **no** recargan. La lava nunca se recarga.
  - Con cero cargas no se puede verter; se muestra un aviso.

---

## 3. Materiales y inventario

- 13 materiales en la barra: teclas `1..9`, `0`, `-`, `=`, `[`.
- Materiales de la barra (ids de guardado): Tierra 1, Hierba 2, Piedra 3,
  Arena 4, Nieve 5, Arcilla 6, Madera 7, Hojas 8, Cristal 9, Obsidiana 10,
  Ladrillo 14, Hielo 15, Grava 16.
- Ids 11, 12 y 13 están reservados (tablones y tarjetas de vegetación); no se
  usan como materia.
- Cada material tiene su celda del atlas procedural y su sombreado:
  - Hielo: brillo frío (especular).
  - Obsidiana: brillo fuerte, solo ese material.
  - Ladrillo y grava: detalle triplanar normal.
- Materias infinitas en modo de pruebas (`Inventory.infinite`).

---

## 4. Construcción

- Bloque (1 m), losa (½ m), escalera (4 peldaños), tejado (cuña), pared y piso
  (4 m). `R` rota en pasos de 90°.
- Apuntar a una pieza construida tiene prioridad sobre el terreno si la pieza
  está delante.
- Las piezas se pueden retirar con clic izquierdo y devuelven su materia.
- `Z` deshace la última acción (hasta 96 pasos).
- Madera y hojas no van con el pincel esférico; se usan piezas o árboles.

---

## 5. Árboles

- Cada árbol es una malla independiente: tronco y ramas en cilindros, copa en
  4 cards con alpha por cluster (9 clusters en ramas, 14 en la copa principal).
- Se talan con clic izquierdo (+6 madera, +2 hojas) y se plantan con la
  herramienta Árbol.
- Las cards de hojas usan el alpha del atlas: los huecos dejan pasar el cielo
  y la sombra.

---

## 6. Sombras

- Mapa de sombras de 2048² desde el sol, PCF 4×4 con kernel ligeramente
  ampliado.
- **Offset por normal:** el punto de búsqueda se desplaza sobre la normal, más
  en ángulos rasantes. Evita el acné sin sesgos grandes.
- El mapa se regenera **cada 2 frames**; entre medias se reutiliza el anterior.
- Las cards de hojas y hierba aplican alpha test también en la pasada de sombras.
- Se apagan en Ajustes → Gráficos y con `AETHERIA_NOSHADOW=1`.

---

## 7. Render y rendimiento

- La escena se dibuja en una render target; el bloom usa 1/4 de resolución.
- Con **BLOOM Y POSTPROCESO** apagado, el composite hace una sola muestra
  (sin FXAA ni bloom).
- La copia de la escena para refracción **solo** se hace si hay agua visible.
- Los quads de pantalla se crean al arrancar, no en cada frame.
- El mip del atlas se omite para fragmentos cercanos; la normal derivada del
  atlas se omite a distancia.

---

## 8. Menús

- Los menús (inicio, pausa, inventario, rueda, ajustes) son UI 2D inmediata
  dibujada encima de la escena.
- Pausa y ajustes se congelan el tiempo del mundo; el inventario y la rueda
  también (`settings.time` no avanza).
- `Tab`/`Esc` cierra el panel abierto; `E` inventario; `G` rueda de herramientas.

---

## 9. Guardado

- Formato binario **v3** (`savegame.aeth`). Lee v1 y v2 con valores por
  defecto.
- Guarda ajustes (incluido bloom), jugador, inventario (13 casillas), ediciones,
  piezas, árboles, máscara de agua, cargas y los fluidos locales.
- Escritura atómica: primero `.tmp`, luego se renombra.
