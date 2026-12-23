# A change the server never confirmed is not repeated

Platforms: all
Bump: patch

> The engine pin moves to main, which takes allodia-eu/email-calendar-sync-engine#520. A write whose
> answer was lost is never sent a second time, and one that waits behind an older change is queued
> rather than refused. The core and every client word the difference: a draft whose save was lost
> stands in the Outbox with Save Again and Discard, and a folder or label change says it may have
> been made.

**English**

```
When the connection drops while a change is being saved, the app no longer repeats it or says it failed, and a draft that may not have been saved waits in the Outbox to be saved again or discarded.
```

**Nederlands**

```
Valt de verbinding weg terwijl een wijziging wordt opgeslagen, dan herhaalt de app die niet meer en meldt ook niet dat het mislukt is, en een concept dat mogelijk niet is opgeslagen wacht in Postvak UIT om opnieuw op te slaan of weg te gooien.
```

**Deutsch**

```
Bricht die Verbindung ab, während eine Änderung gespeichert wird, wiederholt die App sie nicht mehr und meldet auch keinen Fehlschlag, und ein möglicherweise nicht gespeicherter Entwurf wartet im Postausgang darauf, erneut gespeichert oder verworfen zu werden.
```

**Français**

```
Si la connexion est coupée pendant l'enregistrement d'une modification, l'application ne la répète plus et n'annonce plus d'échec, et un brouillon peut-être non enregistré attend dans la boîte d'envoi d'être enregistré à nouveau ou supprimé.
```

**Español**

```
Si se corta la conexión mientras se guarda un cambio, la aplicación ya no lo repite ni dice que ha fallado, y un borrador que quizá no se haya guardado espera en la bandeja de salida para guardarlo de nuevo o descartarlo.
```

**Italiano**

```
Se la connessione cade mentre viene salvata una modifica, l'app non la ripete più e non dice che è fallita, e una bozza forse non salvata attende nella posta in uscita di essere salvata di nuovo o eliminata.
```

**Português**

```
Se a ligação cair enquanto uma alteração é guardada, a aplicação já não a repete nem diz que falhou, e um rascunho que pode não ter sido guardado aguarda na caixa de saída para ser guardado de novo ou eliminado.
```
