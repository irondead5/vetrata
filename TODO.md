# Pendiente para publicar Vetrata

Estado al 26 de diciembre de 2026. Lo marcado ya está hecho y probado.

## Antes de publicar en cualquier sitio

- [x] Licencia, ficha de tienda, capturas, icono y traducciones
- [x] Receta de Fedora/COPR: `packaging/fedora/vetrata.spec` y `.copr/Makefile`
- [x] Receta de Snap: `snap/snapcraft.yaml`
- [ ] Usar la app unos días y anotar fallos
- [ ] Publicar la versión: `git tag v0.1.0 && git push origin v0.1.0`
- [ ] Pedir a hablantes nativos que revisen las traducciones (sobre todo chino y japonés)

## COPR: instalar con `dnf`

Lo más rápido. No hay revisión previa.

- [ ] Crear cuenta en <https://accounts.fedoraproject.org> y entrar en <https://copr.fedorainfracloud.org>
- [ ] Crear el proyecto `vetrata` con Fedora 43 y 44, en `x86_64` y `aarch64`
- [ ] *Packages → New package → SCM* con estos datos:
  - Clone URL: `https://github.com/irondead5/vetrata.git`
  - Spec file: `packaging/fedora/vetrata.spec`
  - Método SRPM: `make srpm`
- [ ] Activar el *webhook* de GitHub, para que cada cambio se compile solo
- [ ] Añadir al README: `sudo dnf copr enable irondead5/vetrata && sudo dnf install vetrata`
      (con tu usuario de Fedora, si no es el mismo)

## Snap Store

- [ ] Probar el paquete en un sistema real, con su aislamiento:
      `sudo snap install --dangerous target/packages/vetrata_0.1.0_amd64.snap`
  - [ ] Abrir archivos con el selector, con doble clic y arrastrando
  - [ ] Oír el sonido y ver videos pesados
  - [ ] Abrir desde un USB, tras `sudo snap connect vetrata:removable-media`
- [ ] Crear cuenta en <https://snapcraft.io> y registrar el nombre `vetrata`
- [ ] Conectar el repo en la pestaña *Builds*: compila `amd64` y `arm64` sin instalar nada
- [ ] Pasar la versión de `edge` a `stable`
- [ ] Si la tienda lo pide, justificar el permiso D-Bus `app-id`: sirve para tener una sola ventana

## Fedora oficial (en lugar de RPM Fusion)

RPM Fusion [normalmente no acepta programas que Fedora sí admite](https://rpmfusion.org/FAQ).
Vetrata es libre y no incluye códecs, así que le toca Fedora. La receta sirve para
ambos: si Fedora la rechazara, ese sería el argumento para llevarla a RPM Fusion.

- [ ] Tener antes la versión `v0.1.0` publicada y COPR funcionando
- [ ] Subir el `.src.rpm` a una dirección pública
- [ ] Abrir una *Review Request* en <https://bugzilla.redhat.com> y buscar un *sponsor*
- [ ] Declarar el uso de IA. Fedora lo permite, pero
      [exige decirlo](https://docs.fedoraproject.org/en-US/council/policy/ai-contribution-policy/)
      y que tú respondas por todo el contenido
- [ ] Preguntar si aceptan las dependencias de Rust incluidas en el paquete

RPM Fusion sigue haciendo falta para los usuarios: en Fedora, H.264 y HEVC necesitan
`libavcodec-freeworld`, que está ahí.

## Flathub

- [ ] Escribir tú el manifiesto y abrir tú la solicitud: no aceptan que lo haga una IA
- [ ] Declarar que hay código, icono y traducciones hechos con IA. Pueden rechazarla por eso

## Mejoras de la app

- [ ] Probar fotos RAW de cámaras reales
- [ ] Probar en `aarch64`, y con gráficas Intel y AMD
- [ ] Decodificación por GPU dentro del Snap
- [ ] Mensajes de error más cortos con archivos dañados
- [ ] Página `man`
