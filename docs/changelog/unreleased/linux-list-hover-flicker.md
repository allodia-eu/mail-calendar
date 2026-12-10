# The message list no longer flickers under the pointer on Linux

Platforms: linux
Bump: patch

> GTK selects the row under the pointer on every hover while single-click activation is on. The
> list put the model's selection back only after a full render, so each hover showed a stray
> selection for a few frames. It is now put back inside the same signal, before the next frame.

**English**

```
Moving the pointer over the message list no longer makes its rows flicker.
```

**Nederlands**

```
De berichtenlijst flikkert niet meer wanneer je de aanwijzer over de berichten beweegt.
```

**Deutsch**

```
Die Nachrichtenliste flackert nicht mehr, wenn Sie den Mauszeiger über die Nachrichten bewegen.
```

**Français**

```
La liste des messages ne clignote plus lorsque vous déplacez le pointeur sur les messages.
```

**Español**

```
La lista de mensajes ya no parpadea al mover el puntero sobre los mensajes.
```

**Italiano**

```
L'elenco dei messaggi non sfarfalla più quando sposti il puntatore sui messaggi.
```

**Português**

```
A lista de mensagens já não pisca quando move o ponteiro sobre as mensagens.
```
