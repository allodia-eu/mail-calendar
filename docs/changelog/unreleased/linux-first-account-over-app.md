# The first-account window opens over the app on Linux

Platforms: linux
Bump: patch

> At launch the add-account window was presented before the main window had drawn its first
> frame. A compositor ignores a parent that has not drawn (wlroots drops it), so on Sway and
> similar desktops the window opened as a separate one beside the app. Modals presented at launch
> now wait for that frame.

**English**

```
On Linux, the window for adding your first account now opens over the app instead of beside it on desktops such as Sway.
```

**Nederlands**

```
Op Linux opent het venster voor je eerste account nu boven de app in plaats van ernaast, op desktops zoals Sway.
```

**Deutsch**

```
Unter Linux öffnet sich das Fenster für Ihr erstes Konto jetzt über der App statt daneben, auf Desktops wie Sway.
```

**Français**

```
Sous Linux, la fenêtre d'ajout de votre premier compte s'ouvre désormais au-dessus de l'application et non à côté, sur des bureaux comme Sway.
```

**Español**

```
En Linux, la ventana para añadir tu primera cuenta ahora se abre sobre la aplicación en lugar de a su lado, en escritorios como Sway.
```

**Italiano**

```
Su Linux, la finestra per aggiungere il tuo primo account ora si apre sopra l'app invece che accanto, su desktop come Sway.
```

**Português**

```
No Linux, a janela para adicionar a sua primeira conta abre-se agora por cima da aplicação em vez de ao lado, em ambientes de trabalho como o Sway.
```
