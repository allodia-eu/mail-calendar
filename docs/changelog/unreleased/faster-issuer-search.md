# The password field sooner when no sign-in can be offered

Platforms: all
Bump: patch

> The issuer search behind "Checking how you can sign in…" asked its candidates one after
> another, and a mail host that never completes a connection on 443 held it until its 6 s budget
> ran out. Every candidate is now asked at once, the first in order of preference still wins, and
> each has 2 s to connect and then 2 s between bytes (`STALL_BOUND` in `imap_auth.rs`); a host
> that could not be reached is not asked again at its OpenID Connect location. A provider whose
> sign-in this app cannot use now gets the password field after about 2 s of searching.

**English**

```
When you add a mail account whose provider offers no sign-in this app can use, the password field now appears sooner.
```

**Nederlands**

```
Bij het toevoegen van een e-mailaccount verschijnt het wachtwoordveld nu sneller als de provider geen aanmelding biedt die deze app kan gebruiken.
```

**Deutsch**

```
Beim Hinzufügen eines E-Mail-Kontos erscheint das Passwortfeld jetzt schneller, wenn der Anbieter keine Anmeldung bietet, die diese App nutzen kann.
```

**Français**

```
Lors de l’ajout d’un compte de messagerie, le champ du mot de passe apparaît désormais plus vite si le fournisseur ne propose aucune connexion utilisable par cette application.
```

**Español**

```
Al añadir una cuenta de correo, el campo de la contraseña aparece ahora antes si el proveedor no ofrece un inicio de sesión que esta aplicación pueda usar.
```

**Italiano**

```
Quando si aggiunge un account di posta, il campo della password ora compare prima se il provider non offre un accesso che questa app possa usare.
```

**Português**

```
Ao adicionar uma conta de correio, o campo da palavra-passe aparece agora mais cedo se o fornecedor não oferecer um início de sessão que esta aplicação possa utilizar.
```
