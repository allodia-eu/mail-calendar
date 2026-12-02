# A mail link brings the running app to the front on Linux

Platforms: linux
Bump: patch

> A mail link clicked in a browser while the app was running opened the composer, but GNOME only
> announced the window ("is ready") instead of raising it. The running app activated itself while
> answering the link, and GLib hands a local activation the app's own platform data, which replaced
> the activation token the browser had passed along with none. The window is now presented without
> activating the app, which spends the browser's token. A click on a new-mail notification lost the
> shell's token the same way and is answered the same way now. Snap, Flatpak and native builds
> were all affected.

**English**

```
Clicking an email link while the app is open now brings the app to the front with the new message, rather than leaving it in the background.
```

**Nederlands**

```
Als je op een e-maillink klikt terwijl de app open is, komt de app nu naar voren met het nieuwe bericht, in plaats van op de achtergrond te blijven.
```

**Deutsch**

```
Wenn Sie bei geöffneter App auf einen E-Mail-Link klicken, kommt die App jetzt mit der neuen Nachricht in den Vordergrund, statt im Hintergrund zu bleiben.
```

**Français**

```
Cliquer sur un lien e-mail alors que l'application est ouverte la place désormais au premier plan avec le nouveau message, au lieu de la laisser en arrière-plan.
```

**Español**

```
Al hacer clic en un enlace de correo con la aplicación abierta, ahora la aplicación pasa a primer plano con el mensaje nuevo, en lugar de quedarse en segundo plano.
```

**Italiano**

```
Facendo clic su un link email mentre l'app è aperta, ora l'app passa in primo piano con il nuovo messaggio, invece di restare in secondo piano.
```

**Português**

```
Clicar numa ligação de email com a aplicação aberta passa agora a aplicação para primeiro plano com a nova mensagem, em vez de a deixar em segundo plano.
```
