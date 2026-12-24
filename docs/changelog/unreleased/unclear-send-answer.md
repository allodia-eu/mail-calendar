# A send the mail server answers unclearly waits to be confirmed

Platforms: all
Bump: patch

> The engine pin moves to take in how a reply to the end of an SMTP message is read. A reply that
> neither accepts nor refuses the message, or whose lines contradict each other, was read as a
> refusal, so the Outbox said "Not sent" and Send Again asked nothing, although the message could be
> with its recipients. The send now awaits confirmation, as one whose answer was lost does.

**English**

```
If the mail server’s answer does not say whether it accepted a message, the Outbox now says that delivery is not confirmed, instead of saying that the message was not sent.
```

**Nederlands**

```
Blijkt uit het antwoord van de mailserver niet of een bericht is geaccepteerd, dan meldt Postvak UIT nu dat de bezorging niet is bevestigd, in plaats van dat het bericht niet is verzonden.
```

**Deutsch**

```
Geht aus der Antwort des Mailservers nicht hervor, ob er eine Nachricht angenommen hat, meldet der Postausgang jetzt, dass die Zustellung nicht bestätigt ist, statt dass die Nachricht nicht gesendet wurde.
```

**Français**

```
Si la réponse du serveur de messagerie ne dit pas s’il a accepté un message, la boîte d’envoi indique désormais que la remise n’est pas confirmée, au lieu d’indiquer que le message n’a pas été envoyé.
```

**Español**

```
Si la respuesta del servidor de correo no aclara si aceptó un mensaje, la bandeja de salida indica ahora que la entrega no está confirmada, en lugar de que el mensaje no se envió.
```

**Italiano**

```
Se la risposta del server di posta non chiarisce se ha accettato un messaggio, la posta in uscita ora indica che la consegna non è confermata, invece di indicare che il messaggio non è stato inviato.
```

**Português**

```
Se a resposta do servidor de correio não indicar se aceitou uma mensagem, a caixa de saída indica agora que a entrega não está confirmada, em vez de indicar que a mensagem não foi enviada.
```
