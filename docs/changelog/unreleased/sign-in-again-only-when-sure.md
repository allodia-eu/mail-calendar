# The app asks to sign in again only when it is sure

Platforms: all
Bump: patch

> A provider can refuse a stored sign-in for a while, or say itself that the refusal is temporary,
> and one refusal was enough to ask the person to sign in again. It now takes three, the last at
> least an hour after the first; until then the account waits, tries again by itself and keeps its
> mail and what is queued. A refusal the provider calls temporary never counts, and is tried again
> by itself too; a mail server that keeps turning down a token just renewed does. A password is still asked about at once, since nothing renews it.

**English**

```
A short problem at your mail provider no longer makes the app ask you to sign in again: it first keeps trying by itself, for at least an hour.
```

**Nederlands**

```
Bij een korte storing bij je mailprovider vraagt de app je niet meer meteen om opnieuw aan te melden: hij blijft het eerst minstens een uur zelf proberen.
```

**Deutsch**

```
Bei einer kurzen Störung Ihres E-Mail-Anbieters fordert die App Sie nicht mehr gleich zur erneuten Anmeldung auf, sondern versucht es zunächst mindestens eine Stunde lang selbst.
```

**Français**

```
Un bref problème chez votre fournisseur de messagerie ne vous oblige plus à vous reconnecter : l'app réessaie d'abord d'elle-même, pendant au moins une heure.
```

**Español**

```
Un problema breve en tu proveedor de correo ya no hace que la app te pida iniciar sesión de nuevo: primero lo sigue intentando por sí sola durante al menos una hora.
```

**Italiano**

```
Un breve problema del tuo provider di posta non porta più l'app a chiederti di accedere di nuovo: prima continua a riprovare da sola per almeno un'ora.
```

**Português**

```
Um problema breve no seu fornecedor de correio já não leva a app a pedir-lhe que inicie sessão novamente: primeiro continua a tentar sozinha durante pelo menos uma hora.
```
