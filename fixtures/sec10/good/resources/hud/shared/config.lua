-- SEC-10 negative fixture: placeholders and a convar instead of the secret.
Config = {}
Config.Webhook = 'https://discord.com/api/webhooks/YOUR_WEBHOOK_HERE'
Config.Token = GetConvar('hud_token', '')
Config.ApiKey = 'your-own-api-key-goes-here-2024'
Config.Database = 'mysql://user:password@localhost/fivem'
Config.Backup = 'mysql://USER:PASSWORD@HOST/fivem'
