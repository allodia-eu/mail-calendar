# A renewed sign-in the device could not save is saved later

Platforms: all
Bump: patch

> A server renews an account's token now and then, and the one before it stops working. When the
> device's secure store refused the new one, nothing tried again before the next change to the
> account. The core now offers it again after a growing wait, and once more when a background pass
> ends. A removed account's sign-in that the store refused to erase came back as an account at the
> next launch; its erase is now made again in the same way.

**English**

```
If your device cannot save a renewed sign-in or erase that of a removed account straight away, the app now tries again while it is open.
```

**Nederlands**

```
Als je apparaat een vernieuwde aanmelding niet meteen kan opslaan, of die van een verwijderd account niet meteen kan wissen, probeert de app het nu opnieuw zolang die open is.
```

**Deutsch**

```
Kann Ihr Gerät eine erneuerte Anmeldung nicht sofort speichern oder die eines entfernten Kontos nicht sofort löschen, versucht die App es jetzt erneut, solange sie geöffnet ist.
```

**Français**

```
Si votre appareil ne peut pas enregistrer tout de suite une connexion renouvelée, ou effacer celle d'un compte supprimé, l'application réessaie désormais tant qu'elle est ouverte.
```

**Español**

```
Si tu dispositivo no puede guardar enseguida un inicio de sesión renovado, o borrar el de una cuenta eliminada, la aplicación ahora lo vuelve a intentar mientras está abierta.
```

**Italiano**

```
Se il dispositivo non riesce a salvare subito un accesso rinnovato, o a cancellare quello di un account rimosso, l'app ora riprova finché è aperta.
```

**Português**

```
Se o dispositivo não conseguir guardar logo uma sessão renovada, ou apagar a de uma conta removida, a aplicação agora volta a tentar enquanto estiver aberta.
```
