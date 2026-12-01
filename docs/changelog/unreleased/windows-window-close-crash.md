# Closing a window no longer ends the app on Windows

Platforms: windows
Bump: patch

> Closing Settings, a reading window or a composer window while it was the active window could end
> the whole app. The window is deactivated inside its own destroy, and WinUI's TitleBar control in
> its caption answers that by destroying a window of its own from within the input layer's message
> handling, which the input layer ends the process over (reproduced under a debugger, with the
> stack). CI saw the Settings window's close end the app a few runs in a hundred with no frame of
> ours, taken to be the same fault. Each such window, the mailbox included, is now hidden before it
> is torn down, so it is no longer active when it is destroyed.

**English**

```
Closing Settings, a message window or a new-message window could occasionally close the whole app. It no longer does.
```

**Nederlands**

```
Het sluiten van Instellingen, een berichtvenster of een venster met een nieuw bericht kon af en toe de hele app sluiten. Dat gebeurt niet meer.
```

**Deutsch**

```
Das Schließen der Einstellungen, eines Nachrichtenfensters oder eines Fensters mit einer neuen Nachricht konnte gelegentlich die ganze App beenden. Das geschieht nicht mehr.
```

**Français**

```
La fermeture des Réglages, d'une fenêtre de message ou d'une fenêtre de nouveau message pouvait parfois fermer toute l'application. Ce n'est plus le cas.
```

**Español**

```
Cerrar Ajustes, una ventana de mensaje o una ventana de mensaje nuevo podía cerrar en ocasiones toda la aplicación. Ya no ocurre.
```

**Italiano**

```
La chiusura delle Impostazioni, di una finestra di messaggio o di una finestra di nuovo messaggio poteva a volte chiudere l'intera app. Ora non succede più.
```

**Português**

```
Fechar as Definições, uma janela de mensagem ou uma janela de nova mensagem podia, por vezes, fechar toda a aplicação. Isso já não acontece.
```
