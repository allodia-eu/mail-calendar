# Closing a new-message window at once no longer quits the app on Windows

Platforms: windows
Bump: patch

> A composer or message window closed while its web view still had a script call or a load in
> flight could end the process inside WebView2. Such a view is now closed only once nothing of it
> is in flight, and never from inside one of its own event handlers.

**English**

```
Closing a new-message window straight after it opened, such as a reply started from a message window, could make the app quit. It no longer does.
```

**Nederlands**

```
Een venster met een nieuw bericht direct na het openen sluiten, zoals een antwoord vanuit een berichtvenster, kon de app laten afsluiten. Dat gebeurt niet meer.
```

**Deutsch**

```
Wenn ein Fenster mit einer neuen Nachricht direkt nach dem Öffnen geschlossen wurde, etwa eine Antwort aus einem Nachrichtenfenster, konnte sich die App beenden. Das passiert nicht mehr.
```

**Français**

```
Fermer une fenêtre de nouveau message juste après son ouverture, par exemple une réponse lancée depuis une fenêtre de message, pouvait fermer l'application. Ce n'est plus le cas.
```

**Español**

```
Cerrar una ventana de mensaje nuevo justo después de abrirla, como una respuesta iniciada desde una ventana de mensaje, podía cerrar la aplicación. Ya no ocurre.
```

**Italiano**

```
Chiudere una finestra di nuovo messaggio subito dopo averla aperta, ad esempio una risposta avviata da una finestra di messaggio, poteva far chiudere l'app. Ora non succede più.
```

**Português**

```
Fechar uma janela de nova mensagem logo depois de a abrir, como uma resposta iniciada a partir de uma janela de mensagem, podia fazer a aplicação fechar. Isso já não acontece.
```
