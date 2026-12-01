# Android opens every message at its top, without a flash

Platforms: android
Bump: patch

> The reading screen's saved state is kept per message and dropped when the reader leaves it, so the
> next message no longer inherits the last one's scroll position or remote-images choice. The
> message's WebView is clipped to its bounds, so its first frames no longer blank the header; the
> sender block keeps its height while the header loads.

**English**

```
On Android, each message you open now starts at its top with its images blocked, and the screen no longer flashes as it opens.
```

**Nederlands**

```
Op Android begint elk bericht dat je opent nu bovenaan met de afbeeldingen geblokkeerd, en het scherm knippert niet meer bij het openen.
```

**Deutsch**

```
Unter Android beginnt jede Nachricht, die Sie öffnen, jetzt oben und mit blockierten Bildern, und der Bildschirm flackert beim Öffnen nicht mehr.
```

**Français**

```
Sur Android, chaque message ouvert commence désormais en haut avec ses images bloquées, et l’écran ne clignote plus à l’ouverture.
```

**Español**

```
En Android, cada mensaje que abres empieza ahora por arriba con sus imágenes bloqueadas, y la pantalla ya no parpadea al abrirlo.
```

**Italiano**

```
Su Android, ogni messaggio che apri ora parte dall’inizio con le immagini bloccate, e lo schermo non lampeggia più all’apertura.
```

**Português**

```
No Android, cada mensagem que abre começa agora no topo com as imagens bloqueadas, e o ecrã já não pisca ao abri-la.
```
