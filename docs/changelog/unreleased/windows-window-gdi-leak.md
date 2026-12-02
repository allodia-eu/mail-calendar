# A long session no longer runs out of windows on Windows

Platforms: windows
Bump: patch

> Each Settings, reading or composer window left about fifty GDI objects behind when it closed, and
> a process may hold 10,000: the 239th Settings window failed to open. Destroying any window
> extended into its title bar leaks them in the Windows App SDK's windowing, so these windows are
> now hidden when closed and shown again for the next open, never destroyed before the app exits.
> A few more objects a window were its icon, loaded again for every window and now loaded once.

**English**

```
After Settings, message windows or new-message windows had been opened and closed a few hundred times, the app could no longer open another window. It now can.
```

**Nederlands**

```
Nadat Instellingen, berichtvensters of vensters met een nieuw bericht een paar honderd keer waren geopend en gesloten, kon de app geen venster meer openen. Dat kan nu wel.
```

**Deutsch**

```
Nachdem die Einstellungen, Nachrichtenfenster oder Fenster mit einer neuen Nachricht einige hundert Mal geöffnet und geschlossen worden waren, konnte die App kein weiteres Fenster mehr öffnen. Das ist behoben.
```

**Français**

```
Après quelques centaines d'ouvertures et de fermetures des Réglages, de fenêtres de message ou de fenêtres de nouveau message, l'application ne pouvait plus ouvrir de fenêtre. C'est corrigé.
```

**Español**

```
Tras abrir y cerrar unos cientos de veces Ajustes, ventanas de mensaje o ventanas de mensaje nuevo, la aplicación ya no podía abrir otra ventana. Ya está corregido.
```

**Italiano**

```
Dopo alcune centinaia di aperture e chiusure delle Impostazioni, di finestre di messaggio o di finestre di nuovo messaggio, l'app non riusciva più ad aprire un'altra finestra. Ora è risolto.
```

**Português**

```
Depois de abrir e fechar as Definições, janelas de mensagem ou janelas de nova mensagem algumas centenas de vezes, a aplicação deixava de conseguir abrir outra janela. Isso foi corrigido.
```
