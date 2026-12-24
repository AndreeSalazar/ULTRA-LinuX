# SUPER GRAFO local en ULTRA

SUPER GRAFO es un repositorio independiente; la revisión importada es
17294c8e734fbc1d7c98063d1d2913bf292dd477. Se copiaron únicamente 356 archivos
rastreados de fuentes y catálogos, sin target, venv, pesos entrenados,
bases SQLite ni archivos personales. Los archivos importados en src/apps
están excluidos de Git y tienen un manifiesto con SHA-256. El compilador
CASM y el antiguo SUPER GRAFO de ULTRA se guardan por separado en build;
su historial Git no se reescribe.

En Windows:
`python scripts/importar-super-grafo.py --origen "C:\Users\Salazar\Documents\SUPER GRAFO"`
`python scripts/importar-super-grafo.py --verificar`

El importador usa git archive de HEAD limpio, verifica cada archivo y
conserva el snapshot previo. Para build generico/pc el empaquetador exige
la copia vigente. El paquete de fuentes con esta copia es de uso local:
el publicador bloquea explícitamente imágenes marcadas local_only.
No publicar ni subir el snapshot privado.

El núcleo Rust, GUI, MCP y binarios de entrada/portapapeles están en el
snapshot actual. SUPER NEURONAL requiere adicionalmente un entorno Python
Linux y reconstruir los índices con referencias CPython locales. El
encoder y las bases Windows no se transfieren; aún no se ha acreditado
la compilación Linux ni la función neuronal en la imagen instalada.
