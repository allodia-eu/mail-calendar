# A draft the server never confirmed waits in the Outbox

Platforms: all
Bump: patch

> The engine pin moves to main, which takes allodia-eu/email-calendar-sync-engine#520. A write whose
> answer was lost is never sent a second time, and one that waits behind an older change is queued
> rather than refused. The core and every client word the difference: a draft whose save was lost
> stands in the Outbox with Save Again and Discard, and a folder or label change says it may have
> been made. An event that may have been saved keeps the video meeting made for it.

**English**

```
If the mail server does not confirm that a draft was saved, the draft now waits in the Outbox, where you can save it again or discard it.
```

**Nederlands**

```
Bevestigt de mailserver niet dat een concept is opgeslagen, dan staat het nu in Postvak UIT, waar je het opnieuw kunt opslaan of kunt weggooien.
```

**Deutsch**

```
Bestätigt der Mailserver nicht, dass ein Entwurf gespeichert wurde, steht dieser jetzt im Postausgang, wo Sie ihn erneut speichern oder verwerfen können.
```

**Français**

```
Si le serveur de messagerie ne confirme pas l’enregistrement d’un brouillon, celui-ci attend désormais dans la boîte d’envoi, où vous pouvez l’enregistrer à nouveau ou le supprimer.
```

**Español**

```
Si el servidor de correo no confirma que se guardó un borrador, este espera ahora en la bandeja de salida, donde puedes guardarlo de nuevo o descartarlo.
```

**Italiano**

```
Se il server di posta non conferma il salvataggio di una bozza, questa resta ora nella posta in uscita, dove puoi salvarla di nuovo o eliminarla.
```

**Português**

```
Se o servidor de correio não confirmar que um rascunho foi guardado, este fica agora na caixa de saída, onde pode guardá-lo de novo ou eliminá-lo.
```
