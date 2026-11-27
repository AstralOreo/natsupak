# Azure app registration (Microsoft sign-in)

Natsupak ships with its own public client ID (`1ad5ceaf-634e-4581-ba22-90649458be74`, personal
accounts, no secret) and signs in through your browser: OAuth 2.0 authorization code
with PKCE (S256) and a one-shot listener on `http://localhost:<port>`. Tokens go to
the system keyring and refresh automatically. Nothing below is needed unless you
want your **own** app: set `azure_client_id` in `~/.config/natsupak/config.toml`.

The app registration needs: *Personal Microsoft accounts only*, platform **Mobile and
desktop applications** with redirect URI `http://localhost`, and **Allow public client
flows = Yes**. Minecraft services only accept apps Mojang has approved
(<https://aka.ms/AppRegInfo>). `natsu account add --device-code` uses the device-code flow instead.

---

## 1. Register the app

1. Open <https://entra.microsoft.com> (or the Azure portal) with any Microsoft
   account → **App registrations** → **New registration**.
2. **Name:** anything, e.g. `Natsupak`.
3. **Supported account types:** *Personal Microsoft accounts only*.
4. **Redirect URI:** leave empty. The launcher uses the device-code flow, which
   needs none.
5. Click **Register**.

## 2. Allow the device-code flow

In the new app: **Authentication** → *Advanced settings* →
**Allow public client flows** → **Yes** → **Save**.

Do **not** create a client secret; the launcher is a public client.

## 3. Give the client ID to the launcher

Copy **Application (client) ID** from the app's *Overview* page, then:

```sh
natsu client-id 01234567-89ab-cdef-0123-456789abcdef
natsu account add
```

## 4. Request Minecraft API access

Microsoft sign-in will work right away, but Minecraft services refuse new app
IDs until Mojang approves them. Until then, `natsu account add` stops with
*"Minecraft services rejected this Azure app (Invalid app registration…)"*.

Submit the app ID through the review form linked from
<https://aka.ms/AppRegInfo> (currently <https://aka.ms/mce-reviewappid>).
Approval is manual and can take a while. Nothing needs to change in the
launcher afterwards.

## Troubleshooting

| Message | Fix |
|---|---|
| `AADSTS700016` / `AADSTS700038` (app not found / invalid identifier) | Wrong client ID, or the app was deleted. |
| `AADSTS7000218` (client_assertion or client_secret required) | Step 2: enable *Allow public client flows*. |
| `unauthorized_client` mentioning account types | Step 1.3: the app must accept personal Microsoft accounts. |
| Xbox Live refused the sign-in (XErr …) | The message explains the account-side fix (no Xbox profile, child account, region). |
| Does not own Minecraft | The account has no Java Edition profile; Game Pass users must launch the official launcher once to create a profile name. |
| Saved sign-in no longer valid | Run `natsu account add` again with the same account. |
